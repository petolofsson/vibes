//! One bounded Music query per child. Only opt-in Browse and recommendations receive
//! an account-bound ytmusicapi input. Desktop tokens stay in Rust.
pub(super) mod browse;
use super::{api::Row, direct, external::TrackId, library::Library};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use vibes::{actions::Action, app::music::CatalogQuery, clean, lyrics::Sheet};

const LIMIT: u64 = 256 * 1024;
const MISSING: &str = "Install ytmusicapi 1.12.4 in the Vibes catalog environment";
const FAILED: &str = "YouTube Music unavailable. Check connection or try again";
const SESSION_FORMAT: &str = "Signed-in Browse needs a ytmusicapi browser session JSON";

pub(super) struct Query {
    pub action: Action,
    pub title: String,
    body: Value,
}

impl Query {
    pub fn refill(seeds: &[&str]) -> Self {
        Self {
            action: Action::Radio,
            title: "Radio".into(),
            body: json!({"kind":"refill","seeds":seeds}),
        }
    }

    pub fn new(query: &CatalogQuery, library: &Library) -> Option<Self> {
        let seed = |id: &u16| {
            let row = library.track(*id)?;
            Some((row.track.as_ref()?.as_str(), row.title.as_str()))
        };
        let (action, title, body) = match query {
            CatalogQuery::Search(text) => (
                Action::MusicSearch,
                format!("{}  /  {text}", Action::MusicSearch.label()),
                json!({"kind":"search","query":text}),
            ),
            CatalogQuery::Picks(Some(id)) => {
                let (id, name) = seed(id)?;
                (
                    Action::Recommendations,
                    format!("Top Picks  /  {name}"),
                    json!({"kind":"picks","seed":id}),
                )
            }
            CatalogQuery::Picks(None) => (
                Action::Recommendations,
                "Top Picks  /  YouTube Music".into(),
                json!({"kind":"picks"}),
            ),
            CatalogQuery::Radio(None) => return None,
            CatalogQuery::Radio(Some(id)) => {
                let (id, name) = seed(id)?;
                (
                    Action::Radio,
                    format!("Radio  /  {name}"),
                    json!({"kind":"radio","seed":id}),
                )
            }
            CatalogQuery::Discovery => (
                Action::Discovery,
                "Discovery  /  YouTube Music".into(),
                json!({"kind":"discovery"}),
            ),
        };
        Some(Self {
            action,
            title,
            body,
        })
    }

    pub async fn catalog(
        &self,
        account: Option<&browse::BrowseSession>,
    ) -> Result<Vec<browse::Card>, &'static str> {
        if self.action == Action::MusicSearch {
            browse::search(&fetch(&self.body, account).await?, account.is_some())
        } else {
            Ok(self
                .fetch(account)
                .await?
                .into_iter()
                .map(browse::Card::Song)
                .collect())
        }
    }

    pub async fn fetch(
        &self,
        account: Option<&browse::BrowseSession>,
    ) -> Result<Vec<Row>, &'static str> {
        parse(&fetch(&self.body, account).await?)
    }
}

pub(super) async fn liked(account: &browse::BrowseSession) -> Result<Vec<Row>, &'static str> {
    parse(&fetch(&json!({"kind":"liked"}), Some(account)).await?)
}

pub(super) async fn lyrics(track: &TrackId) -> Result<Option<Sheet>, &'static str> {
    let body = json!({"kind":"lyrics","seed":track.as_str()});
    let data = fetch(&body, None).await.map_err(|reason| match reason {
        MISSING => "Install ytmusicapi 1.12.4",
        _ => "Reopen Lyrics to retry",
    })?;
    parse_lyrics(&data)
}

fn parse_lyrics(data: &[u8]) -> Result<Option<Sheet>, &'static str> {
    const INVALID: &str = "Invalid lyric sheet";
    if data.len() > 65536 {
        return Err(INVALID);
    }
    let rows: Vec<(Option<u32>, String)> = serde_json::from_slice(data).map_err(|_| INVALID)?;
    if rows.len() > 512 {
        return Err(INVALID);
    }
    let mut lines = Vec::new();
    let mut previous: Option<Option<u32>> = None;
    for (time, text) in rows {
        if text.len() > 1024
            || time.is_some_and(|t| t >= 60000)
            || previous.is_some_and(|p| p.is_some() != time.is_some() || p > time)
        {
            return Err(INVALID);
        }
        previous = Some(time);
        let text = clean(text.trim());
        if !text.is_empty() {
            lines.push((time, text));
        }
    }
    Ok((!lines.is_empty()).then_some(Sheet {
        lines,
        alternate: None,
    }))
}

fn music_session(file: &std::path::Path) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
    let data = super::private_input(file).map_err(|error| match error {
        super::Error::Missing => "Music session file missing. Check the --music-home path",
        super::Error::Private => {
            "Cannot open Music session safely. Check access, ownership and links"
        }
        super::Error::Invalid => "Music session file exceeds 16 KiB",
        _ => "Cannot read Music session file",
    })?;
    // Catch a misplaced Google client file before sending anything to Python.
    // Inspect only the field names. The pinned helper validates the session.
    let fields =
        serde_json::from_slice::<std::collections::HashMap<String, serde::de::IgnoredAny>>(&data)
            .map_err(|_| SESSION_FORMAT)?;
    if fields.contains_key("installed") || fields.contains_key("web") {
        return Err("Google client JSON supplied. use a ytmusicapi browser session");
    }
    if !fields.keys().any(|key| key.eq_ignore_ascii_case("cookie")) {
        return Err(SESSION_FORMAT);
    }
    Ok(data)
}

pub(super) async fn read_session(
    file: PathBuf,
) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
    tokio::task::spawn_blocking(move || music_session(&file))
        .await
        .map_err(|_| FAILED)?
}

async fn fetch(
    body: &Value,
    account: Option<&browse::BrowseSession>,
) -> Result<Vec<u8>, &'static str> {
    let path = tokio::task::spawn_blocking(interpreter)
        .await
        .map_err(|_| MISSING)?
        .ok_or(MISSING)?;
    let session = if let Some(account) = account {
        Some(read_session(account.file.clone()).await?)
    } else {
        None
    };
    let mut child = Command::new(path)
        .env_clear()
        .env("HOME", "/nonexistent")
        .env("PATH", "/usr/bin")
        .current_dir("/")
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args(["-I", "-B", "-c", include_str!("catalog.py")])
        .spawn()
        .map_err(|_| MISSING)?;
    let work = async {
        let mut input = child.stdin.take().ok_or(FAILED)?;
        let header = json!({"request":body,"channel":account.map(|a| &a.channel)});
        input
            .write_all(format!("{header}\n").as_bytes())
            .await
            .map_err(|_| FAILED)?;
        if let Some(data) = session {
            input.write_all(&data).await.map_err(|_| FAILED)?;
        }
        drop(input);
        let mut data = Vec::new();
        child
            .stdout
            .take()
            .ok_or(FAILED)?
            .take(LIMIT + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| FAILED)?;
        if data.len() as u64 > LIMIT {
            return Err(FAILED);
        }
        match child.wait().await.map_err(|_| FAILED)?.code() {
            Some(0) => Ok(data),
            Some(2) => Err(MISSING),
            Some(4) => Err("Music channel mismatch or expired session. Check both sign-ins"),
            Some(5) => Err(SESSION_FORMAT),
            _ if account.is_some() => {
                Err("Signed-in Browse unavailable. Check your Music session and retry")
            }
            _ => Err(FAILED),
        }
    };
    match timeout(Duration::from_secs(20), work).await {
        Ok(result) => result,
        Err(_) => {
            let _ = child.kill().await;
            Err("YouTube Music timed out. Try again")
        }
    }
}

fn interpreter() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?).join(".local/share");
    ["vibes/catalog", "uv/tools/ytm-player"]
        .into_iter()
        .find_map(|dir| {
            let bin = home.join(dir).join("bin");
            let python = bin.join("python");
            // Preserve the venv path for Python, but check the actual interpreter too.
            (direct::trusted_path(&bin, true) && direct::trusted(&python.canonicalize().ok()?))
                .then_some(python)
        })
}

#[derive(Deserialize)]
struct Song {
    id: String,
    title: String,
    artist: String,
    album: String,
    duration: Option<u32>,
}
impl Song {
    fn into_row(self) -> Result<Row, &'static str> {
        let song = self;
        let track = TrackId::parse(song.id).ok_or(FAILED)?;
        let title = clean(&song.title);
        let artist = clean(&song.artist);
        let album = clean(&song.album);
        Ok(Row {
            entry: None,
            count: None,
            etag: None,
            duration: song.duration.filter(|s| (1..86400).contains(s)),
            track: Some(track),
            playlist: None,
            title,
            channel: None,
            artist: (!artist.trim().is_empty()).then_some(artist),
            album: (!album.trim().is_empty()).then_some(album),
            description: vec![],
        })
    }
}

fn parse(data: &[u8]) -> Result<Vec<Row>, &'static str> {
    let songs: Vec<Song> = serde_json::from_slice(data).map_err(|_| FAILED)?;
    if songs.len() > 100 {
        return Err(FAILED);
    }
    let mut seen = HashSet::new();
    let mut rows = vec![];
    for song in songs {
        let row = song.into_row()?;
        if !row.title.trim().is_empty() && seen.insert(row.track.clone()) {
            rows.push(row);
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn music_session_errors_distinguish_path_access_size_and_format_without_secrets() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("CANARY.json");
        let message = || {
            let Err(message) = music_session(&path) else {
                panic!("unexpected Music input")
            };
            assert!(!message.contains("CANARY"));
            message
        };
        assert!(message().contains("missing"));
        fs::write(&path, br#"{"installed":{"client_secret":"CANARY"}}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(message().contains("ownership"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(message().contains("Google client"));
        fs::write(&path, [0; 16385]).unwrap();
        assert!(message().contains("16 KiB"));
        for invalid in ["", "CANARY", r#"{"access_token":"CANARY"}"#] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(message(), SESSION_FORMAT);
        }
        let fixture = br#"{"Cookie":"CANARY"}"#;
        fs::write(&path, fixture).unwrap();
        assert_eq!(music_session(&path).unwrap().as_slice(), fixture);
        assert_eq!(fs::read(&path).unwrap(), fixture);
    }

    #[test]
    fn lyrics_are_bounded_clean_and_consistently_timed() {
        let sheet = parse_lyrics(br#"[[0,"hello\u001b[0m"], [1,"  "], [1,"world"]]"#)
            .unwrap()
            .unwrap();
        assert_eq!(
            sheet.lines,
            [(Some(0), "hello".into()), (Some(1), "world".into())]
        );
        assert!(parse_lyrics(b"[]").unwrap().is_none());
        assert!(
            !parse_lyrics(br#"[[null,"plain"]]"#)
                .unwrap()
                .unwrap()
                .timed()
        );
        for invalid in [
            r#"[[2,"a"],[1,"b"]]"#,
            r#"[[null,"a"],[0,"b"]]"#,
            r#"[[60000,"a"]]"#,
        ] {
            assert!(parse_lyrics(invalid.as_bytes()).is_err());
        }
        assert!(parse_lyrics(&serde_json::to_vec(&vec![(0, "a"); 513]).unwrap()).is_err());
        assert!(parse_lyrics(&serde_json::to_vec(&[(0, "a".repeat(1025))]).unwrap()).is_err());
        assert!(parse_lyrics(&vec![b' '; 65537]).is_err());
    }

    #[test]
    fn catalog_rows_are_bounded_playable_and_separate_from_owned_lists() {
        let song = json!({"id":"aZ03x-_9876","title":"海 (Live)\u{1b}[0m","artist":"Band","album":"Tour","duration":195});
        let data = serde_json::to_vec(&[&song, &song]).unwrap();
        let rows = parse(&data).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "海 (Live)");
        assert_eq!(rows[0].album.as_deref(), Some("Tour"));
        assert_eq!(rows[0].artist.as_deref(), Some("Band"));
        assert!(rows[0].channel.is_none());
        let mut library = Library::default();
        let page = library
            .store_catalog(
                CatalogQuery::Search("live".into()),
                rows.into_iter().map(browse::Card::Song).collect(),
                Action::MusicSearch,
                "Results".into(),
            )
            .unwrap();
        assert!(page.songs());
        assert_eq!(page.rows[0].duration, Some(195));
        assert!(
            library
                .cached(&super::super::api::Source::Playlists)
                .is_none()
        );
        assert!(
            library
                .cached_catalog(&CatalogQuery::Search("live".into()))
                .is_some()
        );
        assert!(
            library
                .cached_catalog(&CatalogQuery::Search("other".into()))
                .is_none()
        );
        let radio = Query::new(&CatalogQuery::Radio(Some(1)), &library).unwrap();
        assert_eq!(radio.body, json!({"kind":"radio","seed":"aZ03x-_9876"}));
        assert!(Query::new(&CatalogQuery::Radio(Some(0)), &library).is_none());
        assert!(Query::new(&CatalogQuery::Radio(None), &library).is_none());
        assert!(parse(&serde_json::to_vec(&vec![&song; 101]).unwrap()).is_err());
        assert!(parse(br#"[{"id":"https://bad","title":"x","artist":"","album":""}]"#).is_err());
    }
}
