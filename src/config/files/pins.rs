//! Only the two sidebar preferences survive a restart. No view or account data.
use super::{PathBuf, env, io, read, write_atomic};
use crate::app::{App, SidebarPins};

#[derive(Clone)]
pub struct Store(PathBuf);

impl Store {
    pub fn for_player(app: &App) -> Option<Self> {
        let root = if cfg!(target_os = "macos") {
            env::home_dir()?.join("Library/Application Support")
        } else {
            env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| env::home_dir().map(|p| p.join(".local/state")))?
        };
        let name = if app.music_page().is_some() {
            "youtube.sidebars"
        } else if app.is_local() {
            "local.sidebars"
        } else {
            "demo.sidebars"
        };
        root.is_absolute()
            .then(|| Self(root.join("vibes").join(name)))
    }

    pub fn load(&self) -> io::Result<Option<SidebarPins>> {
        match read(&self.0, true) {
            Ok(data) => match data.as_bytes() {
                [
                    b'1',
                    b' ',
                    left @ (b'0' | b'1'),
                    right @ (b'0' | b'1'),
                    b'\n',
                ] => Ok(Some(SidebarPins {
                    browse: *left == b'1',
                    info: *right == b'1',
                })),
                _ => Err(io::ErrorKind::InvalidData.into()),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, pins: SidebarPins) -> io::Result<()> {
        // Preserve unrecognized files and refuse links or unsafe ownership.
        let replace = self.load()?.is_some();
        let data = format!("1 {}{}\n", u8::from(pins.browse), u8::from(pins.info));
        write_atomic(&self.0, data.as_bytes(), replace)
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
    fn only_valid_pin_state_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store(dir.path().join("vibes/demo.sidebars"));
        assert_eq!(store.load().unwrap(), None);
        for browse in [false, true] {
            for info in [true, false] {
                let pins = SidebarPins { browse, info };
                store.save(pins).unwrap();
                assert_eq!(store.load().unwrap(), Some(pins));
                let meta = fs::metadata(&store.0).unwrap();
                assert_eq!(meta.len(), 5);
                assert_eq!(meta.mode() & 0o077, 0);
            }
        }
        let pins = App::default().pins;
        fs::write(&store.0, "unknown").unwrap();
        assert!(store.save(pins).is_err());
        let link = Store(dir.path().join("vibes/link"));
        symlink(&store.0, &link.0).unwrap();
        assert!(link.load().is_err() && link.save(pins).is_err());
        assert_eq!(fs::read_to_string(&store.0).unwrap(), "unknown");
    }
}
