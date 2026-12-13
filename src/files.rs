//! Descriptor-relative access for user-selected configuration and local audio.
use rustix::{
    fs::{self, Mode, OFlags},
    io::Errno,
};
use std::{
    fs::File,
    io,
    path::{Component, Path},
};

// Keep directory descriptors through traversal and open the final component relative
// to the last one. A component replaced with a symlink can never redirect this read.
pub fn parent(path: &Path, create: bool) -> io::Result<File> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let flags = OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::RDONLY;
    let mut fd = fs::open(
        if dir.is_absolute() { "/" } else { "." },
        flags,
        Mode::empty(),
    )?;
    for part in dir.components() {
        let name = match part {
            Component::RootDir | Component::CurDir => continue,
            Component::Normal(name) => name,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        fd = match fs::openat(&fd, name, flags, Mode::empty()) {
            Err(Errno::NOENT) if create => {
                match fs::mkdirat(&fd, name, Mode::RWXU) {
                    Ok(()) | Err(Errno::EXIST) => (),
                    Err(e) => return Err(e.into()),
                }
                fs::openat(&fd, name, flags, Mode::empty())?
            }
            result => result?,
        };
    }
    Ok(fd.into())
}

pub fn regular(path: &Path) -> io::Result<(File, File)> {
    let dir = parent(path, false)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let file = File::from(fs::openat(
        &dir,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
    )?);
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok((dir, file))
}

/// Create a new, owner-only file without following links or overwriting anything.
pub fn create_private(path: &Path) -> io::Result<File> {
    let dir = parent(path, false)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(fs::openat(
        &dir,
        name,
        OFlags::WRONLY | OFlags::CLOEXEC | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )?
    .into())
}
