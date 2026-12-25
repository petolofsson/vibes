//! One replaceable metadata snapshot. A fresh channel lookup precedes every
//! open. A private directory lock prevents competing writers or a partial clear.
pub(super) mod audio;
pub(super) mod listening;
use super::{
    api::{PlaylistId, Row, Source, valid_entry},
    catalog::browse,
    library::{MAX_LISTS, MAX_TEXT, MAX_TRACKS, text_bytes},
    printable,
};
use listening::Listening;
use rustix::{
    fs::{self, AtFlags, Mode, OFlags},
    io::Errno,
    process::geteuid,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use vibes::playback::MAX_QUEUE;

const FILE: &str = "playlists-v1.json";
const TEMP: &str = "playlists-v1.tmp";
const MAX_BYTES: u64 = 24 * 1024 * 1024;
const TTL: u64 = 7 * 86400;
const MENU_TTL: u64 = 86400;
// Older snapshots can contain headings selected by the browser's locale.
const MENU_PREFIX: &str = "en:";
const COOLDOWN: u64 = 300;
// A matching count and etag can still hide a reorder. Audit IDs on open
// at most once a day, not on every trip through a large playlist.
pub(super) const AUDIT_INTERVAL: u64 = 86400;

pub(crate) fn path() -> Option<PathBuf> {
    let root = if cfg!(target_os = "macos") {
        env::home_dir()?.join("Library/Caches")
    } else {
        env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|h| h.join(".cache")))?
    };
    root.is_absolute()
        .then(|| root.join("vibes/youtube").join(FILE))
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs())
}

pub(super) fn owner(client: &str, channel: &str) -> [u8; 32] {
    use ring::digest::{Context, SHA256};
    let mut digest = Context::new(&SHA256);
    digest.update(client.as_bytes());
    digest.update(&[0]);
    digest.update(channel.as_bytes());
    let mut result = [0; 32];
    result.copy_from_slice(digest.finish().as_ref());
    result
}

struct LockedDirectory(File);

impl Drop for LockedDirectory {
    fn drop(&mut self) {
        // A concurrent helper launch can briefly inherit the same open file
        // description before exec. Release at the last writer, even in that
        // window. Closing the descriptor remains the fallback on error.
        let _ = fs::flock(&self.0, fs::FlockOperation::Unlock);
    }
}

fn directory(path: &Path, create: bool) -> io::Result<LockedDirectory> {
    let dir = vibes::files::parent(path, create)?;
    let meta = dir.metadata()?;
    if meta.uid() != geteuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    fs::flock(&dir, fs::FlockOperation::NonBlockingLockExclusive)?;
    Ok(LockedDirectory(dir))
}

fn remove(dir: &File, name: &str) -> io::Result<()> {
    match fs::unlinkat(dir, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn clear(path: &Path) -> io::Result<()> {
    let dir = match directory(path, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    remove(&dir.0, TEMP)?;
    audio::clear(&dir.0)?;
    remove(&dir.0, FILE)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    pub checked: u64,
    pub etag: Option<String>,
    pub rows: Arc<Vec<Row>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedMenu {
    checked: u64,
    body: Arc<str>,
}

impl SavedMenu {
    fn fresh(&self, time: u64) -> bool {
        self.body.len() <= 256 * 1024
            && time
                .checked_sub(self.checked)
                .is_some_and(|age| age < MENU_TTL)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    owner: [u8; 32],
    created: u64,
    checked: u64,
    playlists: Option<Arc<Vec<Row>>>,
    songs: HashMap<PlaylistId, Saved>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    menus: HashMap<String, SavedMenu>,
    #[serde(default, skip_serializing_if = "Listening::empty")]
    listening: Listening,
}

fn valid_rows(rows: &[Row], songs: bool) -> bool {
    let mut entries = HashSet::new();
    let mut playlists = HashSet::new();
    rows.len() <= MAX_QUEUE
        && rows.iter().all(|row| {
            let valid = if songs {
                row.playlist.is_none()
                    && row.count.is_none()
                    && row.etag.is_none()
                    && row
                        .entry
                        .as_deref()
                        .is_some_and(|id| valid_entry(id) && entries.insert(id))
            } else {
                row.entry.is_none()
                    && row.track.is_none()
                    && row.channel.is_none()
                    && row.description.is_empty()
                    && row.etag.as_ref().is_none_or(|e| printable(e, 256))
                    && row.playlist.as_ref().is_some_and(|id| playlists.insert(id))
            };
            valid
                && vibes::clean(&row.title) == row.title
                && row.channel.as_ref().is_none_or(|s| vibes::clean(s) == *s)
                && row.description.len() <= 160
                && row.description.iter().all(|s| vibes::clean(s) == *s)
        })
}

impl Snapshot {
    fn valid(&self, owner: [u8; 32], now: u64) -> bool {
        let Some(root) = &self.playlists else {
            return false;
        };
        if self.owner != owner
            || self.created == 0
            || self.created > now
            || now - self.created >= TTL
            || !(self.created..=now).contains(&self.checked)
            || self.songs.len() >= MAX_LISTS
            || !self.listening.valid()
            || !valid_rows(root, false)
            || self.songs.values().map(|s| s.rows.len()).sum::<usize>() > MAX_TRACKS
        {
            return false;
        }
        let ids: HashSet<_> = root
            .iter()
            .filter_map(|row| row.playlist.as_ref())
            .collect();
        let mut bytes = text_bytes(root);
        for (id, saved) in &self.songs {
            bytes += text_bytes(&saved.rows);
            if !ids.contains(id)
                || !(self.created..=now).contains(&saved.checked)
                || saved.etag.as_ref().is_some_and(|s| !printable(s, 256))
                || !valid_rows(&saved.rows, true)
            {
                return false;
            }
        }
        bytes <= MAX_TEXT
    }

    fn read(dir: &File) -> io::Result<Option<Self>> {
        let file = match fs::openat(
            dir,
            FILE,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY,
            Mode::empty(),
        ) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.uid() != geteuid().as_raw()
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
            || meta.len() > MAX_BYTES
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(serde_json::from_slice(&bytes).ok())
    }

    fn write(&self, dir: &File) -> io::Result<()> {
        if !self.valid(self.owner, now()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut file = File::from(fs::openat(
            dir,
            TEMP,
            OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::CREATE | OFlags::EXCL,
            Mode::RUSR | Mode::WUSR,
        )?);
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::renameat(dir, TEMP, dir, FILE)?;
        dir.sync_all()
    }
}

pub(super) struct Cache {
    dir: Arc<LockedDirectory>,
    data: Snapshot,
    dirty: bool,
    writing: Option<tokio::task::JoinHandle<io::Result<()>>>,
}

impl Cache {
    pub fn open(path: &Path, owner: [u8; 32]) -> io::Result<Self> {
        let dir = directory(path, true)?;
        remove(&dir.0, TEMP)?;
        let created = now();
        let mut data = match Snapshot::read(&dir.0)? {
            Some(data) if data.valid(owner, created) => data,
            _ => {
                audio::clear(&dir.0)?;
                remove(&dir.0, FILE)?;
                Snapshot {
                    owner,
                    created,
                    checked: 0,
                    playlists: None,
                    songs: HashMap::new(),
                    menus: HashMap::new(),
                    listening: Listening::default(),
                }
            }
        };
        let stored = data.menus.len();
        data.menus.retain(|key, menu| {
            let name = key.strip_prefix(MENU_PREFIX).unwrap_or(key);
            browse::GROUPS.contains(&name) && menu.fresh(created)
        });
        Ok(Self {
            dir: Arc::new(dir),
            dirty: stored != data.menus.len(),
            data,
            writing: None,
        })
    }

    pub fn menu(&self, group: usize) -> Option<&str> {
        let name = browse::GROUPS.get(group)?;
        let saved = self.data.menus.get(&format!("{MENU_PREFIX}{name}"))?;
        saved.fresh(now()).then_some(&saved.body)
    }

    pub fn record_menu(&mut self, group: usize, body: Arc<str>) {
        if let Some(name) = browse::GROUPS.get(group)
            && self.data.playlists.is_some()
            && body.len() <= 256 * 1024
        {
            self.data.menus.insert(
                format!("{MENU_PREFIX}{name}"),
                SavedMenu {
                    checked: now(),
                    body,
                },
            );
            self.dirty = true;
        }
    }

    pub fn get(&self, source: &Source) -> Option<Arc<Vec<Row>>> {
        match source {
            Source::Playlists => self.data.playlists.clone(),
            Source::Entries(id) => self.data.songs.get(id).map(|s| s.rows.clone()),
        }
    }

    pub fn delay(&self) -> std::time::Duration {
        std::time::Duration::from_secs(
            COOLDOWN.saturating_sub(now().saturating_sub(self.data.checked)),
        )
    }

    pub fn saved(&self, id: &PlaylistId) -> Option<&Saved> {
        self.data.songs.get(id)
    }

    pub fn record(&mut self, source: &Source, rows: Arc<Vec<Row>>) {
        let checked = now();
        match source {
            Source::Playlists => {
                let ids: HashSet<_> = rows
                    .iter()
                    .filter_map(|row| row.playlist.as_ref())
                    .collect();
                self.data.songs.retain(|id, _| ids.contains(id));
                self.data.playlists = Some(rows);
                self.data.checked = checked;
            }
            Source::Entries(id) => {
                let Some(root) = self.data.playlists.as_ref() else {
                    return;
                };
                let Some(list) = root.iter().find(|row| row.playlist.as_ref() == Some(id)) else {
                    return;
                };
                let etag = list.etag.clone();
                self.data.songs.insert(
                    id.clone(),
                    Saved {
                        checked,
                        etag,
                        rows,
                    },
                );
                // Evict old unopened lists before a large new list can crowd out the collection.
                let mut count = 0;
                let mut text = text_bytes(root);
                for saved in self.data.songs.values() {
                    count += saved.rows.len();
                    text += text_bytes(&saved.rows);
                }
                while count > MAX_TRACKS || text > MAX_TEXT || self.data.songs.len() >= MAX_LISTS {
                    let Some(key) = self
                        .data
                        .songs
                        .iter()
                        .min_by_key(|(key, saved)| (*key == id, saved.checked))
                        .map(|(key, _)| key.clone())
                    else {
                        break;
                    };
                    if let Some(old) = self.data.songs.remove(&key) {
                        count -= old.rows.len();
                        text -= text_bytes(&old.rows);
                    }
                }
            }
        }
        self.dirty = true;
    }

    // Only copy Arc handles here. Serialization, validation and fsync run away
    // from input and playback. Coalesce changes while a previous write finishes.
    pub async fn checkpoint(&mut self, closing: bool) -> io::Result<()> {
        if let Some(task) = &mut self.writing {
            if !closing && !task.is_finished() {
                return Ok(());
            }
            task.await??;
            self.writing = None;
        }
        if self.dirty {
            self.dirty = false;
            let data = self.data.clone();
            let dir = self.dir.clone();
            let task = tokio::task::spawn_blocking(move || data.write(&dir.0));
            if closing {
                task.await??;
            } else {
                self.writing = Some(task);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::{
        api::{Page, Read as Query},
        library::Library,
    };
    use std::{
        fs as stdfs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    use vibes::{app::App, provider::Item};
    const ROOT:&[u8]=br#"{"items":[{"id":"PL1","snippet":{"title":"First"}},{"id":"PL2","snippet":{"title":"Second"}}]}"#;
    const LIST:&[u8]=br#"{"items":[
        {"id":"A","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}},
        {"id":"B","snippet":{"title":"Last","resourceId":{"kind":"youtube#video","videoId":"bZ03x-_9876"}}}
    ]}"#;

    pub(super) fn fixture() -> (tempfile::TempDir, PathBuf, Cache) {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube")
            .join(FILE);
        let mut cache = Cache::open(&path, owner("client", "one")).unwrap();
        let page = Query::default().parse(ROOT).unwrap();
        let source = Source::Entries(page.rows[0].playlist.clone().unwrap());
        cache.record(&page.source, Arc::new(page.rows));
        let list = Query { source, page: None }.parse(LIST).unwrap();
        cache.record(&list.source, Arc::new(list.rows));
        (home, path, cache)
    }

    #[tokio::test]
    async fn untagged_browse_headings_are_skipped_without_losing_playlists() {
        let (_home, path, mut cache) = fixture();
        cache.data.menus.insert(
            "Home".into(),
            SavedMenu {
                checked: now(),
                body: "Lyssna igen".into(),
            },
        );
        cache.checkpoint(true).await.unwrap();
        drop(cache);
        let mut cache = Cache::open(&path, owner("client", "one")).unwrap();
        assert!(cache.get(&Source::Playlists).is_some());
        assert!(cache.menu(0).is_none());
        cache.record_menu(0, "Listen again".into());
        assert_eq!(cache.menu(0), Some("Listen again"));
    }

    #[tokio::test]
    async fn browse_survives_restart_and_expires_independently_of_playlists() {
        let (_home, path, mut cache) = fixture();
        cache.record_menu(0, "home".into());
        cache.record_menu(1, "explore".into());
        cache.checkpoint(true).await.unwrap();
        drop(cache);
        let mut cache = Cache::open(&path, owner("client", "one")).unwrap();
        assert_eq!(cache.menu(0), Some("home"));
        assert_eq!(cache.menu(1), Some("explore"));
        assert_eq!(cache.menu(2), None);
        cache.data.menus.get_mut("en:Home").unwrap().checked = now() - MENU_TTL;
        assert!(cache.menu(0).is_none());
        cache.record_menu(2, "charts".into());
        cache.checkpoint(true).await.unwrap();
        drop(cache);
        let cache = Cache::open(&path, owner("client", "one")).unwrap();
        assert!(!cache.data.menus.contains_key("en:Home"));
        assert_eq!(cache.menu(2), Some("charts"));
        assert!(cache.get(&Source::Playlists).is_some());
        drop(cache);
        let cache = Cache::open(&path, owner("client", "two")).unwrap();
        assert!(cache.menu(2).is_none());
    }

    #[test]
    fn only_a_live_cache_or_writer_holds_the_lock() {
        let (_home, path, cache) = fixture();
        let inherited = cache.dir.0.try_clone().unwrap();
        let writer = cache.dir.clone();
        drop(cache);
        assert!(matches!(clear(&path), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
        drop(writer);
        clear(&path).unwrap();
        drop(inherited);
    }

    #[tokio::test]
    async fn private_snapshot_survives_restart_but_never_switches_accounts() {
        let (_home, path, mut cache) = fixture();
        assert!(!cache.delay().is_zero());
        cache.checkpoint(true).await.unwrap();
        assert_eq!(
            stdfs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(clear(&path).is_err());
        assert!(!stdfs::read_to_string(&path).unwrap().contains("client"));
        drop(cache);
        let temp = path.with_file_name(TEMP);
        stdfs::write(&temp, b"interrupted").unwrap();
        let cache = Cache::open(&path, owner("client", "one")).unwrap();
        assert!(!temp.exists());
        assert_eq!(cache.get(&Source::Playlists).unwrap().len(), 2);
        assert_eq!(cache.data.songs.len(), 1);
        assert!(!cache.data.valid(owner("other", "one"), now()));
        drop(cache);
        let other = Cache::open(&path, owner("client", "two")).unwrap();
        assert!(other.get(&Source::Playlists).is_none());
        assert!(!path.exists());
        drop(other);
        clear(&path).unwrap();
    }

    #[tokio::test]
    async fn reject_stale_unsafe_or_corrupt_data_and_remove_local_files() {
        let (_home, path, mut cache) = fixture();
        let start = cache.data.created;
        assert!(!cache.data.valid(cache.data.owner, start + TTL));
        assert!(!cache.data.valid(cache.data.owner, start - 1));
        cache.checkpoint(true).await.unwrap();
        drop(cache);
        let raw = stdfs::read_to_string(&path).unwrap();
        for bad in [
            raw.replace("First", r#"\u001b[2J"#),
            raw.replace("aZ03x-_9876", "bad"),
            raw.replace("PL1", "../path"),
            "{".into(),
        ] {
            stdfs::write(&path, bad).unwrap();
            stdfs::set_permissions(&path, stdfs::Permissions::from_mode(0o600)).unwrap();
            let cache = Cache::open(&path, owner("client", "one")).unwrap();
            assert!(cache.get(&Source::Playlists).is_none());
        }
        let other = path.with_file_name("other");
        stdfs::write(&other, "unrelated").unwrap();
        symlink(&other, &path).unwrap();
        assert!(Cache::open(&path, owner("client", "one")).is_err());
        clear(&path).unwrap();
        assert_eq!(stdfs::read_to_string(&other).unwrap(), "unrelated");
        assert!(!path.exists());
        stdfs::set_permissions(path.parent().unwrap(), stdfs::Permissions::from_mode(0o755))
            .unwrap();
        assert!(Cache::open(&path, owner("client", "one")).is_err());
    }

    #[tokio::test]
    async fn playback_choices_are_separate_restore_paused_and_never_cross_channels() {
        use listening::Recorder;
        use vibes::{app::music::MusicRequest::*, playback::Status};
        let (_home, path, cache) = fixture();
        let mut library = Library::default();
        library.cache = Some(cache);
        let mut app = App::music(Default::default(), true);
        app.show_music(library.restore(&Source::Playlists, None).unwrap());
        let source = library.entries(0, 0).unwrap().source;
        app.show_music(library.restore(&source, Some(0)).unwrap());
        let mut recorder = Recorder::default();
        app.play_music(1);
        app.player.status = Status::Playing;
        recorder.update(&mut app, &mut library, false);
        assert!(library.cache.as_ref().unwrap().data.listening.empty());

        recorder.configure(&mut app, &mut library, SaveQueue(true));
        recorder.configure(&mut app, &mut library, RecordHistory(true));
        assert!(app.player.append(&[1]));
        app.player.play(2);
        app.player.seconds = 37;
        recorder.update(&mut app, &mut library, false);
        recorder.configure(&mut app, &mut library, ListeningHistory);
        assert!(app.notice.contains("No plays"));
        app.player.status = Status::Playing;
        for _ in 0..3 {
            recorder.update(&mut app, &mut library, false);
        }
        recorder.update(&mut app, &mut library, true);
        library
            .cache
            .as_mut()
            .unwrap()
            .checkpoint(true)
            .await
            .unwrap();
        drop(library);
        let bytes = stdfs::read_to_string(&path).unwrap();
        let data: serde_json::Value = serde_json::from_str(&bytes).unwrap();
        assert_eq!(data["listening"]["history"].as_array().unwrap().len(), 1);
        assert!(!data["listening"].to_string().contains("description"));

        let mut app = App::music(Default::default(), true);
        let mut library = Library::default();
        library.cache = Some(Cache::open(&path, owner("client", "one")).unwrap());
        app.show_music(library.restore(&Source::Playlists, None).unwrap());
        let mut recorder = Recorder::default();
        recorder.restore(&mut app, &mut library);
        assert!(app.player.paused && !app.player.intent().stopped);
        assert_eq!((app.player.current(), app.player.seconds), (2, 37));
        assert_eq!(app.queue_cursor, 2);
        assert_eq!(app.music_page().unwrap().title, "Your playlists");
        assert!(app.lyrics_target().is_none());
        app.player.toggle();
        recorder.update(&mut app, &mut library, false);
        assert!(!app.player.paused);
        assert_eq!(app.player.intent().seconds, 37);
        let titles: Vec<_> = app
            .player
            .queue()
            .iter()
            .map(|e| library.track(e.track.get()).unwrap().title.as_str())
            .collect();
        assert_eq!(titles, ["First", "Last", "First"]);
        recorder.configure(&mut app, &mut library, ListeningHistory);
        assert_eq!(app.music_page().unwrap().rows[0].title, "First");
        recorder.configure(&mut app, &mut library, ClearHistory);
        recorder.configure(&mut app, &mut library, RecordHistory(false));
        recorder.configure(&mut app, &mut library, SaveQueue(false));
        recorder.update(&mut app, &mut library, true);
        library
            .cache
            .as_mut()
            .unwrap()
            .checkpoint(true)
            .await
            .unwrap();
        drop(library);
        assert!(!stdfs::read_to_string(&path).unwrap().contains("listening"));

        for (field, invalid) in [
            ("current", serde_json::json!(4)),
            ("seconds", serde_json::json!(86400)),
        ] {
            let mut bad = data.clone();
            bad["listening"]["queue"][field] = invalid;
            let snapshot: Snapshot = serde_json::from_value(bad).unwrap();
            assert!(!snapshot.valid(owner("client", "one"), now()));
        }
        stdfs::write(&path, bytes).unwrap();
        let other = Cache::open(&path, owner("client", "two")).unwrap();
        assert!(other.data.listening.empty());
        assert!(!path.exists());
    }

    #[test]
    fn refresh_preserves_selected_and_playing_occurrences_and_excludes_local_edits() {
        let (_home, _path, cache) = fixture();
        let mut lib = Library::default();
        lib.cache = Some(cache);
        let mut app = App::music(Default::default(), true);
        app.show_music(lib.restore(&Source::Playlists, None).unwrap());
        let mut root = Query::default().parse(ROOT).unwrap();
        root.rows.reverse();
        lib.reconcile(&mut app, root).unwrap();
        assert_eq!(app.view().selected(), Some(Item::Playlist(1)));
        let query = lib.entries(0, 1).unwrap();
        let source = query.source.clone();
        let page = lib.restore(&source, Some(0)).unwrap();
        app.show_music(page);
        app.play_music(1);
        let intent = app.player.intent();
        let mut updated = query.clone().parse(LIST).unwrap();
        updated.rows.reverse();
        let mut added = updated.rows[1].clone();
        added.entry = Some("C".into());
        added.title = "New".into();
        updated.rows.insert(0, added);
        lib.reconcile(&mut app, updated).unwrap();
        assert_eq!(app.view().selected(), Some(Item::Track(1)));
        assert_eq!(app.view().cursor, 2);
        assert_eq!(app.player.intent(), intent);
        assert_eq!(app.player.queue().len(), 2);
        assert_eq!(
            app.music_page().unwrap().row(Item::Track(3)).unwrap().title,
            "New"
        );
        lib.reconcile(
            &mut app,
            Page {
                source: source.clone(),
                rows: vec![],
                next: None,
            },
        )
        .unwrap();
        assert!(app.view().rows.is_empty());
        assert_eq!(lib.track(1).unwrap().title, "First");
        assert_eq!(app.player.intent(), intent);
        assert!(lib.cache.take().unwrap().get(&source).unwrap().is_empty());
        // Refresh also works without a disk snapshot.
        for _ in 0..2 {
            lib.reconcile(&mut app, query.clone().parse(LIST).unwrap())
                .unwrap();
            assert_eq!(app.music_page().unwrap().rows.len(), 2);
            assert_eq!(app.player.intent(), intent);
        }
    }
}
