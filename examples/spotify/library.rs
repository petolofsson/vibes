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
    copies: BTreeMap<String, Arc<MusicPage>>,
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
            Query::Playlist(id) => self.copies.get(id).cloned(),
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
        if self.tracks.len() + records.len() > 10_000 || self.next_page >= 500 {
            app.notice = "Session limit reached. Restart to browse more.".into();
            return;
        }
        self.next_page += 1;
        let key = self.next_page;
        let mut page = MusicPage {
            key: Some(key),
            title: load.title.clone(),
            ..Default::default()
        };
        match &load.query {
            Query::Playlists => (),
            Query::Search(_) => page.mix = Some(Action::MusicSearch),
            Query::Playlist(_) => page.collection = self.playlists.as_ref().and_then(|p| p.key),
            _ => page.mix = Some(Action::Browse),
        }
        if matches!(load.query, Query::Playlist(_)) && page.collection.is_none() {
            page.mix = Some(Action::Browse);
        }
        for record in records {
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
                row.item = Item::Track(self.tracks.len() as u16 + 1);
                self.tracks.push((record.id, row.clone()));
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
        let page = Arc::new(page);
        match &load.query {
            Query::Playlists => self.playlists = Some(page.clone()),
            Query::Playlist(id) => {
                self.copies.insert(id.clone(), page.clone());
            }
            _ => (),
        }
        self.display(app, load, page);
    }

    fn display(&mut self, app: &mut App, load: Load, mut page: Arc<MusicPage>) {
        match load.request {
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
                self.copies.insert(id, page.clone());
                app.playlist_added(page, &tracks, count, from_playback);
            }
            _ => app.show_music(page),
        }
    }
}
