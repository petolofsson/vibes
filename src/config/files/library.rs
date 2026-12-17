//! One private, versioned snapshot and one writer per library directory.
use super::{state_dir, trusted, write_atomic};
use crate::library::Library;
use rustix::fs::{FlockOperation, flock};
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::PathBuf,
};
const LIMIT: u64 = 4 * 1024 * 1024;

pub struct Store {
    path: PathBuf,
    lock: File,
}
fn private(file: &File) -> io::Result<()> {
    trusted(file)?;
    if file.metadata()?.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}
impl Store {
    pub fn open() -> io::Result<(Self, Library)> {
        Self::at(
            state_dir()
                .ok_or(io::ErrorKind::NotFound)?
                .join("library/local.json"),
        )
    }
    fn at(path: PathBuf) -> io::Result<(Self, Library)> {
        let lock = crate::files::parent(&path, true)?;
        private(&lock)?;
        flock(&lock, FlockOperation::NonBlockingLockExclusive)?;
        let state = match crate::files::regular(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Library::default(),
            Err(e) => return Err(e),
            Ok((_, file)) => {
                private(&file)?;
                let mut bytes = Vec::new();
                file.take(LIMIT + 1).read_to_end(&mut bytes)?;
                if bytes.len() as u64 > LIMIT {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let (version, state): (u8, Library) = serde_json::from_slice(&bytes)?;
                if version != 1 || !state.valid() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                state
            }
        };
        Ok((Self { path, lock }, state))
    }
    pub fn save(&self, state: &Library) -> io::Result<()> {
        if !state.valid() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let bytes = serde_json::to_vec(&(1, state))?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        private(&self.lock)?;
        write_atomic(&self.path, &bytes, true)?;
        self.lock.sync_all()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    #[test]
    fn exclusive_private_validated_snapshot() {
        let root = tempfile::tempdir_in(".").unwrap();
        let path = root.path().join("library/local.json");
        let (store, mut state) = Store::at(path.clone()).unwrap();
        assert!(Store::at(path.clone()).is_err());
        state.paths.push("/music/example.ogg".into());
        state.queue = vec![1001, 1001];
        state.current = 1;
        state.seconds = 19;
        store.save(&state).unwrap();
        state.queue.push(1002);
        assert!(store.save(&state).is_err());
        drop(store);
        let player = Store::at(path.clone()).unwrap().1.restore(true);
        assert!(player.paused);
        assert_eq!(
            (player.current(), player.seconds, player.queue().len()),
            (1, 19, 2)
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Store::at(path.clone()).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, "broken").unwrap();
        assert!(Store::at(path.clone()).is_err());
        let link = path.with_file_name("link");
        symlink(path, &link).unwrap();
        assert!(Store::at(link).is_err());
    }
}
