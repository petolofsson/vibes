//! Select yt-dlp before providing any track input.
use super::{CANCELLED, command, oneshot, output, startup, streams::Installation, trusted};
use std::{io, os::unix::fs::MetadataExt, path::PathBuf};

const VERSION: &str = "2026.12.06";
pub(super) const WRONG_VERSION: &str = "Need yt-dlp 2026.12.06";
const UNAVAILABLE: &str = "Resolver unavailable";

fn paths() -> impl Iterator<Item = PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    std::iter::once(PathBuf::from("/usr/bin/yt-dlp"))
        .chain(home.map(|h| h.join(".local/share/uv/tools/ytm-player/bin/yt-dlp")))
}

pub(crate) fn available() -> bool {
    paths().any(|path| trusted(&path))
}

fn installation(path: PathBuf) -> Option<Installation> {
    if !trusted(&path) {
        return None;
    }
    let info = path.symlink_metadata().ok()?;
    Some((
        path,
        info.dev(),
        info.ino(),
        info.ctime(),
        info.ctime_nsec(),
    ))
}

async fn choose(
    paths: Vec<PathBuf>,
    cached: Option<&Installation>,
    cancel: &mut oneshot::Receiver<()>,
    inspect: fn(PathBuf) -> Option<Installation>,
) -> Result<Installation, &'static str> {
    let inspect_path = async |path, stop: &mut oneshot::Receiver<()>| {
        tokio::select! {
            biased;
            _ = stop => Err(CANCELLED),
            result = startup(move || Ok(inspect(path))) => result.map_err(|_| UNAVAILABLE),
        }
    };
    // An unchanged second installation should not cost an extra probe per song.
    if let Some(previous) = cached
        && paths.contains(&previous.0)
        && inspect_path(previous.0.clone(), cancel).await?.as_ref() == Some(previous)
    {
        return Ok(previous.clone());
    }
    let mut error = UNAVAILABLE;
    for path in paths {
        let Some(candidate) = inspect_path(path, cancel).await? else {
            continue;
        };
        let mut cmd = command(&candidate.0);
        cmd.arg("--version");
        match output(cmd, "", cancel).await {
            Ok(reply) if reply.trim() == VERSION => {
                // A package update during the probe invalidates its answer.
                let current = inspect_path(candidate.0.clone(), cancel).await?;
                if current.as_ref() == Some(&candidate) {
                    return Ok(candidate);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(CANCELLED),
            Ok(_) => error = WRONG_VERSION,
            Err(_) => (),
        }
    }
    Err(error)
}

pub(super) async fn select(
    cached: Option<&Installation>,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<Installation, &'static str> {
    choose(paths().collect(), cached, cancel, installation).await
}

pub(in crate::youtube) async fn preflight() -> Result<(), &'static str> {
    let (_hold, mut cancel) = oneshot::channel();
    select(None, &mut cancel).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    // Test executables live under a temporary directory, outside the trusted roots.
    fn fixture(path: PathBuf) -> Option<Installation> {
        let info = path.symlink_metadata().ok()?;
        info.is_file().then(|| {
            (
                path,
                info.dev(),
                info.ino(),
                info.ctime(),
                info.ctime_nsec(),
            )
        })
    }

    fn helper(path: &Path, version: &str) {
        fs::write(
            path,
            format!(
                r#"#!/bin/sh
for last do :; done
[ "$last" = --version ] || exit 1
if read -r line; then exit 1; fi
echo probe >> "$0.calls"
echo '{version}'
"#
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[tokio::test]
    async fn skips_mismatch_and_reuses_only_an_unchanged_choice() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        helper(&first, "2026.12.12");
        helper(&second, VERSION);
        let paths = vec![first.clone(), second.clone()];
        let (_hold, mut cancel) = oneshot::channel();
        let selected = choose(paths.clone(), None, &mut cancel, fixture)
            .await
            .unwrap();
        assert_eq!(selected.0, second);
        assert_eq!(
            choose(paths.clone(), Some(&selected), &mut cancel, fixture).await,
            Ok(selected.clone())
        );
        for name in ["first.calls", "second.calls"] {
            assert_eq!(
                fs::read_to_string(dir.path().join(name)).unwrap(),
                "probe\n"
            );
        }
        let replacement = dir.path().join("replacement");
        helper(&replacement, "2026.12.06-extra");
        fs::rename(replacement, second).unwrap();
        assert_eq!(
            choose(paths, Some(&selected), &mut cancel, fixture).await,
            Err(WRONG_VERSION)
        );
    }

    #[tokio::test]
    async fn first_match_wins_and_cancellation_stops_probes() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        helper(&first, VERSION);
        helper(&second, VERSION);
        let paths = vec![first.clone(), second];
        let (stop, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(paths.clone(), None, &mut cancel, fixture)
                .await
                .unwrap()
                .0,
            first
        );
        assert!(!dir.path().join("second.calls").exists());
        drop(stop);
        assert_eq!(
            choose(paths, None, &mut cancel, fixture).await,
            Err(CANCELLED)
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("first.calls")).unwrap(),
            "probe\n"
        );
    }

    #[tokio::test]
    async fn executable_changed_during_probe_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper");
        helper(&path, VERSION);
        let script = fs::read_to_string(&path).unwrap().replace(
            "echo probe",
            "/bin/mv \"$0\" \"$0.old\" || exit 1\necho probe",
        );
        fs::write(&path, script).unwrap();
        let (_hold, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(vec![path], None, &mut cancel, fixture).await,
            Err(UNAVAILABLE)
        );
        assert!(dir.path().join("helper.old").exists());
    }

    #[tokio::test]
    async fn untrusted_executable_cannot_use_an_old_version_check() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper");
        helper(&path, VERSION);
        let cached = fixture(path.clone()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
        let (_hold, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(vec![path], Some(&cached), &mut cancel, installation).await,
            Err(UNAVAILABLE)
        );
        assert!(!dir.path().join("helper.calls").exists());
    }
}
