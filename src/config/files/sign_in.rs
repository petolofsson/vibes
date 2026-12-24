//! A local opt-in to check the OS keyring. No account or grant data.
use super::{Path, io, read, state_dir, write_atomic};

pub fn choice() -> io::Result<Option<bool>> {
    let root = state_dir().ok_or(io::ErrorKind::NotFound)?;
    read_choice(&root.join("remember-youtube"))
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let root = state_dir().ok_or(io::ErrorKind::NotFound)?;
    save(&root.join("remember-youtube"), enabled)
}

fn read_choice(path: &Path) -> io::Result<Option<bool>> {
    match read(path, true) {
        Ok(value) => match value.as_str() {
            "enabled\n" => Ok(Some(true)),
            "disabled\n" => Ok(Some(false)),
            _ => Err(io::ErrorKind::InvalidData.into()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn save(path: &Path, enabled: bool) -> io::Result<()> {
    let previous = read_choice(path)?;
    if previous == Some(enabled) {
        return Ok(());
    }
    let value = if enabled { "enabled\n" } else { "disabled\n" };
    write_atomic(path, value.as_bytes(), previous.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };

    #[test]
    fn only_a_trusted_opt_in_enables_automatic_sign_in() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp
            .path()
            .canonicalize()
            .unwrap()
            .join("vibes/remember-youtube");
        assert_eq!(read_choice(&path).unwrap(), None);
        save(&path, false).unwrap();
        assert_eq!(read_choice(&path).unwrap(), Some(false));
        save(&path, true).unwrap();
        assert_eq!(read_choice(&path).unwrap(), Some(true));
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o077, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), "enabled\n");
        save(&path, false).unwrap();
        assert_eq!(read_choice(&path).unwrap(), Some(false));
        fs::write(&path, "unknown").unwrap();
        assert!(save(&path, true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "unknown");
        let link = path.with_file_name("link");
        symlink(&path, &link).unwrap();
        assert!(read_choice(&link).is_err());
        assert!(save(&link, true).is_err());
    }
}
