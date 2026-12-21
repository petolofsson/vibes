//! Optional encoded audio for a verified channel. Fixed slots bound both
//! disk use and startup work. No URLs, account names or track IDs on disk.
use super::*;
use crate::youtube::external::TrackId;
use ring::digest::{Context, SHA256};
use std::sync::Mutex;
use tokio::sync::{Semaphore, watch};

const SLOTS: usize = 31; // Reserve one 32 MiB slot for atomic replacement.
const MAX: u64 = 32 * 1024 * 1024;
const TEMP_AUDIO: &str = "audio-v1.tmp";
const HEADER: usize = 45; // key, insertion time, duration and container
const MAX_PAYLOAD: usize = MAX as usize - HEADER - 32;
type Key = [u8; 32];

fn name(slot: usize) -> String {
    format!("audio-v1-{slot:02}")
}

pub(super) fn clear(dir: &File) -> io::Result<()> {
    remove(dir, TEMP_AUDIO)?;
    for slot in 0..SLOTS {
        remove(dir, &name(slot))?;
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct Slot {
    key: Key,
    created: u64,
}

impl Slot {
    fn fresh(self) -> bool {
        self.created != 0 && now().checked_sub(self.created).is_some_and(|age| age < TTL)
    }
}

fn open(dir: &File, index: usize) -> io::Result<(File, Slot, [u8; HEADER])> {
    let mut file = File::from(fs::openat(
        dir,
        name(index),
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
    )?);
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.uid() != geteuid().as_raw()
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
        || !(HEADER as u64 + 33..=MAX).contains(&meta.len())
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut header = [0; HEADER];
    file.read_exact(&mut header)?;
    let slot = Slot {
        key: header[..32].try_into().expect("32-byte key"),
        created: u64::from_le_bytes(header[32..40].try_into().expect("8-byte timestamp")),
    };
    Ok((file, slot, header))
}

pub(in crate::youtube) struct Store {
    dir: Arc<LockedDirectory>,
    owner: Key,
    index: Mutex<[Slot; SLOTS]>,
    writer: Arc<Semaphore>,
    reader: Semaphore,
}

impl Cache {
    pub(in crate::youtube) async fn audio(&self) -> Option<Arc<Store>> {
        let dir = self.dir.clone();
        let owner = self.data.owner;
        tokio::task::spawn_blocking(move || {
            remove(&dir.0, TEMP_AUDIO).ok()?;
            let mut index = [Slot::default(); SLOTS];
            for (i, entry) in index.iter_mut().enumerate() {
                match open(&dir.0, i) {
                    Ok((_, slot, _)) if slot.fresh() => *entry = slot,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    _ => remove(&dir.0, &name(i)).ok()?,
                }
            }
            Some(Arc::new(Store {
                dir,
                owner,
                index: Mutex::new(index),
                writer: Arc::new(Semaphore::new(1)),
                reader: Semaphore::new(1),
            }))
        })
        .await
        .ok()?
    }
}

#[derive(Clone)]
pub(in crate::youtube) struct Entry {
    store: Arc<Store>,
    key: Key,
}

pub(in crate::youtube) struct Recording {
    pub format: &'static str,
    pub duration: u32,
    pub bytes: Vec<u8>,
}

impl Store {
    pub(in crate::youtube) fn entry(self: &Arc<Self>, id: &TrackId, saver: bool) -> Entry {
        let mut key = Context::new(&SHA256);
        key.update(&self.owner);
        key.update(&[u8::from(saver)]);
        key.update(id.as_str().as_bytes());
        Entry {
            store: self.clone(),
            key: key
                .finish()
                .as_ref()
                .try_into()
                .expect("SHA-256 is 32 bytes"),
        }
    }
}

fn checksum(header: &[u8], bytes: &[u8]) -> ring::digest::Digest {
    let mut hash = Context::new(&SHA256);
    hash.update(header);
    hash.update(bytes);
    hash.finish()
}

impl Entry {
    pub(in crate::youtube) fn position(&self) -> Option<usize> {
        self.store
            .index
            .lock()
            .ok()?
            .iter()
            .position(|s| s.key == self.key && s.fresh())
    }

    fn load(&self, index: usize) -> Option<Recording> {
        let (mut file, slot, header) = open(&self.store.dir.0, index).ok()?;
        if slot.key != self.key || !slot.fresh() {
            return None;
        }
        let format = match header[44] {
            1 => "matroska",
            2 => "mov",
            _ => return None,
        };
        let duration = u32::from_le_bytes(header[40..44].try_into().expect("4-byte duration"));
        let mut digest = [0; 32];
        file.read_exact(&mut digest).ok()?;
        let size = file
            .metadata()
            .ok()?
            .len()
            .checked_sub((HEADER + 32) as u64)?;
        if size == 0 || size > MAX || duration > 86400 {
            return None;
        }
        let mut bytes = vec![0; size as usize];
        file.read_exact(&mut bytes).ok()?;
        if checksum(&header, &bytes).as_ref() != digest {
            return None;
        }
        Some(Recording {
            format,
            duration,
            bytes,
        })
    }

    pub(in crate::youtube) async fn read(&self) -> Option<Recording> {
        let index = self.position()?;
        let entry = self.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = entry.store.reader.try_acquire().ok()?;
            let result = entry.load(index);
            if result.is_none() {
                entry.forget();
            }
            result
        })
        .await
        .ok()?
    }

    pub(in crate::youtube) fn forget(&self) {
        if let Ok(mut slots) = self.store.index.lock() {
            for slot in slots.iter_mut().filter(|s| s.key == self.key) {
                *slot = Slot::default();
            }
        }
    }

    fn save(&self, format: &str, duration: u32, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() || bytes.len() > MAX_PAYLOAD {
            return Ok(());
        }
        let dir = &self.store.dir.0;
        let index = {
            let slots = self.store.index.lock().map_err(|_| io::ErrorKind::Other)?;
            slots
                .iter()
                .position(|s| s.key == self.key)
                .unwrap_or_else(|| {
                    (0..SLOTS)
                        .min_by_key(|&i| slots[i].created)
                        .expect("at least one audio slot")
                })
        };
        let mut header = [0; HEADER];
        let created = now();
        header[..32].copy_from_slice(&self.key);
        header[32..40].copy_from_slice(&created.to_le_bytes());
        header[40..44].copy_from_slice(&duration.to_le_bytes());
        header[44] = match format {
            "matroska" => 1,
            "mov" => 2,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let mut file = File::from(fs::openat(
            dir,
            TEMP_AUDIO,
            OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::CREATE | OFlags::EXCL,
            Mode::RUSR | Mode::WUSR,
        )?);
        file.write_all(&header)?;
        file.write_all(checksum(&header, bytes).as_ref())?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::renameat(dir, TEMP_AUDIO, dir, name(index))?;
        self.store.index.lock().map_err(|_| io::ErrorKind::Other)?[index] = Slot {
            key: self.key,
            created,
        };
        Ok(())
    }

    pub(in crate::youtube) fn store(
        self,
        format: &'static str,
        duration: u32,
        bytes: watch::Receiver<Vec<u8>>,
    ) {
        // At most one completed buffer can outlive playback for a disk write.
        if bytes.borrow().len() > MAX_PAYLOAD {
            return;
        }
        let Ok(permit) = self.store.writer.clone().try_acquire_owned() else {
            return;
        };
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if self.save(format, duration, &bytes.borrow()).is_err() {
                let _ = remove(&self.store.dir.0, TEMP_AUDIO);
                crate::diagnostics::log::warn("cache", "audio_write_failed");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn private_audio_survives_restart_and_rejects_bad_entries() {
        let (_home, path, mut cache) = super::super::tests::fixture();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let user = owner("client", "one");

        cache.checkpoint(true).await.unwrap();
        let store = cache.audio().await.unwrap();
        let item = store.entry(&id, false);
        item.save("mov", 180, b"example").unwrap();
        assert!(store.entry(&id, true).read().await.is_none());
        let slot = path.with_file_name(name(item.position().unwrap()));
        assert_eq!(slot.metadata().unwrap().mode() & 0o777, 0o600);
        drop((item, store, cache));
        let cache = Cache::open(&path, user).unwrap();
        let item = cache.audio().await.unwrap().entry(&id, false);
        let hit = item.read().await.unwrap();
        assert_eq!((hit.format, hit.duration), ("mov", 180));
        assert_eq!(hit.bytes, b"example");
        let mut bad = std::fs::read(&slot).unwrap();
        *bad.last_mut().unwrap() ^= 1;
        std::fs::write(&slot, bad).unwrap();
        assert!(item.read().await.is_none());
        item.save("mov", 180, b"example").unwrap();
        std::fs::set_permissions(&slot, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(item.read().await.is_none());
        item.save("mov", 180, b"example").unwrap();
        let mut expired = std::fs::read(&slot).unwrap();
        expired[32..40].copy_from_slice(&(now() - TTL).to_le_bytes());
        std::fs::write(&slot, expired).unwrap();
        assert!(item.read().await.is_none());
        item.save("matroska", 50, b"data").unwrap();
        drop((item, cache));
        let cache = Cache::open(&path, owner("client", "two")).unwrap();
        assert!(!slot.exists());
        let item = cache.audio().await.unwrap().entry(&id, false);
        assert!(item.read().await.is_none());
        item.save("mov", 90, b"saved").unwrap();
        drop((item, cache));
        super::super::clear(&path).unwrap();
        assert!(!slot.exists());
    }

    #[tokio::test]
    async fn bounded_audio_cache_ignores_symlinks() {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube")
            .join(FILE);
        let cache = Cache::open(&path, owner("client", "one")).unwrap();
        let store = cache.audio().await.unwrap();
        for n in 0..SLOTS + 1 {
            store
                .entry(&TrackId::parse(format!("{n:011}")).unwrap(), false)
                .save("mov", 1, b"x")
                .unwrap();
        }
        let item = store.entry(&TrackId::parse(format!("{SLOTS:011}")).unwrap(), false);
        let slot = path.with_file_name(name(item.position().unwrap()));
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            SLOTS
        );
        std::fs::remove_file(&slot).unwrap();
        std::os::unix::fs::symlink(&path, &slot).unwrap();
        assert!(item.read().await.is_none());
    }
}
