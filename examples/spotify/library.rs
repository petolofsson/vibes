//! Map the short-lived Spotify catalog into the same opaque pages used by the main player.
use std::{collections::BTreeMap, sync::Arc};
use vibes::{
    actions::Action,
    app::{
        App,
        music::{CatalogQuery, MusicPage, MusicRequest, MusicRow},
    },
    clean,
    navigation::SearchTab,
    provider::Item,
};
use vibes_spotify::{Kind, Query, Record};

#[derive(Default)]
pub(super) struct Library {
    next_page: usize,
    tracks: Vec<(String, MusicRow)>,
    songs: BTreeMap<String, u64>,
    folders: BTreeMap<(usize, u16), (Query, String)>,
    playlists: Option<Arc<MusicPage>>,
    copies: BTreeMap<String, PlaylistCopy>,
}

struct PlaylistCopy {
    page: Arc<MusicPage>,
    remote_len: usize,
}

pub(super) struct Load {
    pub query: Query,
    pub request: MusicRequest,
    title: String,
}
impl Library {
    pub fn track(&self, id: u16) -> Option<&str> {
        self.tracks
            .get(usize::from(id.checked_sub(1)?))
            .map(|(id, _)| id.as_str())
    }

    pub fn prepare(&mut self, app: &mut App, request: MusicRequest) -> Option<Load> {
        use MusicRequest::*;
        let (query, title) = match &request {
            RefreshPlaylist { page } => {
                if !app.browse_request_current(&request) {
                    return None;
                }
                let (id, copy) = self
                    .copies
                    .iter()
                    .find(|(_, copy)| copy.page.key == Some(*page))?;
                return Some(Load {
                    query: Query::Playlist(id.clone()),
                    title: copy.page.title.clone(),
                    request,
                });
            }
            LoadPlaylists | LoadDestinations => (Query::Playlists, "Your playlists".into()),
            Catalog(CatalogQuery::Search(text)) => (Query::Search(text.clone()), clean(text)),
            Entries {
                collection: page,
                index,
            }
            | Add {
                collection: page,
                index,
                ..
            }
            | Folder { page, index } => self.folders.get(&(*page, *index))?.clone(),
            Details(id) => {
                if let Some((_, row)) = self.tracks.get(usize::from(*id).checked_sub(1)?) {
                    app.notice = format!(
                        "{}  /  {}",
                        row.title,
                        row.channel.as_deref().unwrap_or("Spotify")
                    );
                }
                return None;
            }
            _ => {
                app.notice = "Unavailable for Spotify".into();
                return None;
            }
        };
        let cached = match &query {
            Query::Playlists => self.playlists.clone(),
            Query::Playlist(id) => self.copies.get(id).map(|copy| copy.page.clone()),
            _ => None,
        };
        let load = Load {
            query,
            request,
            title,
        };
        if let Some(page) = cached {
            self.display(app, load, page);
            return None;
        }
        Some(load)
    }

    pub fn finish(&mut self, app: &mut App, load: Load, records: Vec<Record>) {
        // Preserve occurrence IDs across reordering, including duplicate songs.
        // Old IDs stay playable even when the provider removes a song.
        let mut previous = BTreeMap::<String, Vec<u16>>::new();
        let mut local = vec![];
        let key = if let MusicRequest::RefreshPlaylist { page } = load.request {
            let Query::Playlist(id) = &load.query else {
                return;
            };
            let Some(copy) = self.copies.get(id) else {
                return;
            };
            if copy.page.key != Some(page) || !app.browse_request_current(&load.request) {
                return;
            }
            let (remote, additions) = copy.page.rows.split_at(copy.remote_len);
            for row in remote.iter().rev() {
                if let Item::Track(track) = row.item
                    && let Some(id) = self.track(track)
                {
                    previous.entry(id.to_owned()).or_default().push(track);
                }
            }
            local.extend_from_slice(additions);
            page
        } else {
            if self.next_page >= 500 {
                app.notice = "Session limit reached. Restart to browse more.".into();
                return;
            }
            self.next_page + 1
        };
        let reuse: Vec<_> = records
            .iter()
            .map(|r| previous.get_mut(&r.id).and_then(Vec::pop))
            .collect();
        if self.tracks.len() + reuse.iter().filter(|id| id.is_none()).count() > 10_000 {
            app.notice = "Session limit reached. Restart to browse more.".into();
            return;
        }
        self.next_page = self.next_page.max(key);
        let mut page = MusicPage {
            key: Some(key),
            title: load.title.clone(),
            ..Default::default()
        };
        match &load.query {
            Query::Playlists => (),
            Query::Search(_) => page.mix = Some(Action::MusicSearch),
            Query::Playlist(id) => {
                page.collection = match load.request {
                    MusicRequest::Folder { page, .. } => Some(page),
                    MusicRequest::Entries { collection, .. }
                    | MusicRequest::Add { collection, .. } => Some(collection),
                    MusicRequest::RefreshPlaylist { .. } => {
                        self.copies.get(id).and_then(|copy| copy.page.collection)
                    }
                    _ => None,
                };
            }
            _ => page.mix = Some(Action::Browse),
        }
        for (record, reused) in records.into_iter().zip(reuse) {
            let index = page.rows.len() as u16;
            let title = clean(&record.name);
            let mut row = MusicRow {
                item: Item::Folder(index),
                song_key: None,
                title: title.clone(),
                channel: record
                    .artist
                    .as_deref()
                    .map(clean)
                    .filter(|s| !s.is_empty()),
                available: record.available,
                duration: record.duration,
            };
            if record.kind == Kind::Track {
                let next = self.songs.len() as u64 + 1;
                row.song_key = Some(*self.songs.entry(record.id.clone()).or_insert(next));
                if let Some(id) = reused {
                    row.item = Item::Track(id);
                    self.tracks[usize::from(id) - 1].1 = row.clone();
                } else {
                    row.item = Item::Track(self.tracks.len() as u16 + 1);
                    self.tracks.push((record.id, row.clone()));
                }
            } else {
                let (query, tab) = match record.kind {
                    Kind::Artist => (Query::Artist(record.id), SearchTab::Artists),
                    Kind::Album => (Query::Album(record.id), SearchTab::Albums),
                    Kind::Playlist => (Query::Playlist(record.id), SearchTab::Playlists),
                    Kind::Track => unreachable!(),
                };
                if load.query == Query::Playlists {
                    row.item = Item::Playlist(index);
                } else {
                    page.search_folders.insert(index, tab);
                }
                self.folders.insert((key, index), (query, title));
            }
            page.positions.insert(row.item, page.rows.len());
            page.rows.push(row);
        }
        let remote_len = page.rows.len();
        if !local.is_empty() {
            let present: std::collections::BTreeSet<_> =
                page.rows.iter().filter_map(|row| row.song_key).collect();
            for row in local {
                if !row.song_key.is_some_and(|id| present.contains(&id)) {
                    page.positions.insert(row.item, page.rows.len());
                    page.rows.push(row);
                }
            }
        }
        let page = Arc::new(page);
        match &load.query {
            Query::Playlists => self.playlists = Some(page.clone()),
            Query::Playlist(id) => {
                self.copies.insert(
                    id.clone(),
                    PlaylistCopy {
                        page: page.clone(),
                        remote_len,
                    },
                );
            }
            _ => (),
        }
        self.display(app, load, page);
    }

    fn display(&mut self, app: &mut App, load: Load, mut page: Arc<MusicPage>) {
        match load.request {
            MusicRequest::RefreshPlaylist { .. } => {
                app.refresh_music(&page, &[]);
                app.notice = "Playlist refreshed".into();
            }
            MusicRequest::LoadDestinations => app.show_destinations(page),
            MusicRequest::Add {
                tracks,
                from_playback,
                ..
            } => {
                let Query::Playlist(id) = load.query else {
                    return;
                };
                let copy = Arc::make_mut(&mut page);
                let before = copy.rows.len();
                for &track in &tracks {
                    let Some((_, row)) = self.tracks.get(usize::from(track).wrapping_sub(1)) else {
                        continue;
                    };
                    if !copy.rows.iter().any(|r| r.song_key == row.song_key) {
                        copy.positions.insert(row.item, copy.rows.len());
                        copy.rows.push(row.clone());
                    }
                }
                let count = copy.rows.len() - before;
                if let Some(copy) = self.copies.get_mut(&id) {
                    copy.page = page.clone();
                }
                app.playlist_added(page, &tracks, count, from_playback);
            }
            _ => app.show_music(page),
        }
    }
}
