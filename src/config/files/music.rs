//! One launch preference. Never persist login options, paths or account data here.
use super::{Path, io, read, state_dir, write_atomic};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicSource {
    YouTube,
    Local,
    Demo,
}

impl MusicSource {
    pub fn last() -> io::Result<Option<Self>> {
        let root = state_dir().ok_or(io::ErrorKind::NotFound)?;
        Self::read_from(&root.join("last-source"))
    }

    pub fn remember(self) -> io::Result<()> {
        let root = state_dir().ok_or(io::ErrorKind::NotFound)?;
        self.save_to(&root.join("last-source"))
    }

    fn read_from(path: &Path) -> io::Result<Option<Self>> {
        match read(path, true) {
            Ok(data) => match data.as_str() {
                "youtube\n" => Ok(Some(Self::YouTube)),
                "local\n" => Ok(Some(Self::Local)),
                "demo\n" => Ok(Some(Self::Demo)),
                _ => Err(io::ErrorKind::InvalidData.into()),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save_to(self, path: &Path) -> io::Result<()> {
        let previous = Self::read_from(path)?;
        if previous == Some(self) {
            return Ok(());
        }
        let value = match self {
            Self::YouTube => "youtube\n",
            Self::Local => "local\n",
            Self::Demo => "demo\n",
        };
        write_atomic(path, value.as_bytes(), previous.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };

    #[test]
    fn only_known_sources_replace_a_trusted_preference() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().canonicalize().unwrap().join("vibes/last-source");
        assert_eq!(MusicSource::read_from(&path).unwrap(), None);
        for source in [MusicSource::Demo, MusicSource::Local, MusicSource::YouTube] {
            source.save_to(&path).unwrap();
            let file = fs::metadata(&path).unwrap();
            assert_eq!(file.mode() & 0o077, 0);
            assert_eq!(MusicSource::read_from(&path).unwrap(), Some(source));
            source.save_to(&path).unwrap();
            assert_eq!(fs::metadata(&path).unwrap().ino(), file.ino());
        }
        let link = path.with_file_name("link");
        symlink(&path, &link).unwrap();
        assert!(MusicSource::read_from(&link).is_err());
        assert!(MusicSource::Demo.save_to(&link).is_err());
        fs::write(&path, "youtube --remember").unwrap();
        assert!(MusicSource::read_from(&path).is_err());
        assert!(MusicSource::Local.save_to(&path).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "youtube --remember");
    }
}
