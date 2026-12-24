//! Install only on explicit setup. Never replace a command or edit shell startup files.
use rustix::{fs::symlinkat, io::Errno, process::geteuid};
use serde::Serialize;
use std::{
    env, fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Installed,
    Current,
    Missing,
    Preserved,
}

#[derive(Serialize)]
pub(super) struct Report {
    status: Status,
    on_path: bool,
}

impl Report {
    pub(super) fn message(&self) -> String {
        let status = match self.status {
            Status::Installed => "Installed ~/.local/bin/vibes",
            Status::Current => "vibes command already current",
            Status::Missing => "Run setup without --check to install ~/.local/bin/vibes",
            Status::Preserved => "Preserved a different entry at ~/.local/bin/vibes",
        };
        if !self.on_path && matches!(self.status, Status::Installed | Status::Current) {
            format!("{status}. Put ~/.local/bin first on PATH to use this build.")
        } else {
            status.to_owned()
        }
    }
}

fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

fn on_path(exe: &fs::Metadata) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    // Relative PATH entries stop working when the user leaves the build directory.
    env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .filter_map(|dir| fs::metadata(dir.join("vibes")).ok())
        .find(|meta| meta.is_file() && meta.mode() & 0o111 != 0)
        .is_some_and(|meta| same_file(&meta, exe))
}

fn install(target: &Path, exe: &fs::Metadata, check: bool) -> io::Result<Status> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let link = home.join(".local/bin/vibes");
    let dir = match vibes::files::parent(&link, !check) {
        Err(err) if check && err.kind() == io::ErrorKind::NotFound => return Ok(Status::Missing),
        result => result?,
    };
    let meta = dir.metadata()?;
    if meta.uid() != geteuid().as_raw() || meta.mode() & 0o022 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if !check {
        match symlinkat(target, &dir, "vibes") {
            Ok(()) => return Ok(Status::Installed),
            Err(Errno::EXIST) => {}
            Err(err) => return Err(err.into()),
        }
    }
    // A dangling symlink is still an existing entry and belongs to the user.
    match link.symlink_metadata() {
        Ok(_) if link.metadata().is_ok_and(|m| same_file(&m, exe)) => Ok(Status::Current),
        Ok(_) => Ok(Status::Preserved),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Status::Missing),
        Err(err) => Err(err),
    }
}

pub(super) fn report(check: bool) -> io::Result<Report> {
    let target = env::current_exe()?;
    let exe = target.metadata()?;
    if on_path(&exe) {
        return Ok(Report {
            status: Status::Current,
            on_path: true,
        });
    }
    let status = install(&target, &exe, check)?;
    Ok(Report {
        status,
        on_path: on_path(&exe),
    })
}
