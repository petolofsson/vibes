//! Optional device-only playback state. Never serialize full API or Browse rows.
use super::{Cache, MAX_QUEUE, Row};
use crate::youtube::{external::TrackId, library::Library};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use vibes::{
    app::{
        App,
        music::{ListeningOptions, MusicRequest},
    },
    playback::Status,
};

const HISTORY: usize = 200;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Song {
    track: TrackId,
    title: String,
    artist: Option<String>,
    duration: Option<u32>,
}

impl Song {
    fn new(library: &Library, id: u16) -> Option<Self> {
        let row = library.track(id)?;
        Some(Self {
            track: row.track.clone()?,
            title: row.title.clone(),
            artist: row.artist.as_ref().or(row.channel.as_ref()).cloned(),
            duration: row.duration,
        })
    }

    fn valid(&self) -> bool {
        let label = |s: &str| s.len() <= 4096 && vibes::clean(s) == s;
        label(&self.title)
            && self.artist.as_deref().is_none_or(label)
            && self.duration.is_none_or(|n| (1..86400).contains(&n))
    }

    fn row(&self) -> Row {
        Row {
            track: Some(self.track.clone()),
            title: self.title.clone(),
            artist: self.artist.clone(),
            duration: self.duration,
            ..Row::default()
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Queue {
    songs: Arc<Vec<Song>>,
    current: usize,
    seconds: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Listening {
    queue: Option<Queue>,
    record: bool,
    history: Arc<Vec<Song>>,
}

impl Listening {
    pub(super) fn empty(&self) -> bool {
        self.queue.is_none() && !self.record && self.history.is_empty()
    }

    pub(super) fn valid(&self) -> bool {
        self.history.len() <= HISTORY
            && self.history.iter().all(Song::valid)
            && self.queue.as_ref().is_none_or(|q| {
                q.songs.len() <= MAX_QUEUE
                    && q.current < q.songs.len().max(1)
                    && q.seconds < 86400
                    && q.songs.iter().all(Song::valid)
            })
    }
}

impl Cache {
    fn options(&self) -> Option<ListeningOptions> {
        let state = &self.data.listening;
        self.data.playlists.as_ref().map(|_| ListeningOptions {
            queue: state.queue.is_some(),
            record: state.record,
            history: !state.history.is_empty(),
        })
    }
}

#[derive(Default)]
pub(in crate::youtube) struct Recorder {
    revision: Option<u64>,
    generation: Option<u64>,
}

impl Recorder {
    pub fn restore(&mut self, app: &mut App, library: &mut Library) {
        let Some(queue) = library
            .cache
            .as_ref()
            .and_then(|c| c.data.listening.queue.clone())
        else {
            return;
        };
        if queue.songs.is_empty() {
            return;
        }
        let rows = queue.songs.iter().map(Song::row).collect();
        if let Some(page) = library.listening_page("Saved queue", rows) {
            app.restore_music_queue(&page, queue.current, queue.seconds);
            self.revision = Some(app.player.revision());
            app.notice = "Queue restored   /   Paused".into();
        } else {
            app.notice = "Could not restore saved queue".into();
        }
    }

    pub fn configure(&mut self, app: &mut App, library: &mut Library, request: MusicRequest) {
        let Some(cache) = &mut library.cache else {
            return;
        };
        if cache.options().is_none() {
            return;
        }
        let state = &mut cache.data.listening;
        match request {
            MusicRequest::SaveQueue(enabled) => {
                self.revision = None;
                state.queue = enabled.then(Queue::default);
                app.notice = if enabled {
                    "Queue saved on device for up to 7 days"
                } else {
                    "Saved queue removed"
                }
                .into();
            }
            MusicRequest::RecordHistory(enabled) => {
                state.record = enabled;
                self.generation = Some(app.player.intent().generation);
                app.notice = if enabled {
                    "History on from next song   /   Up to 7 days"
                } else {
                    "History recording off"
                }
                .into();
            }
            MusicRequest::ClearHistory => {
                state.history = Arc::default();
                app.notice = "Saved listening history cleared".into();
            }
            MusicRequest::ListeningHistory => {
                if state.history.is_empty() {
                    app.notice = if state.record {
                        "No plays recorded yet"
                    } else {
                        "History is off   /   Enable in Settings"
                    }
                    .into();
                    return;
                }
                let rows = state.history.iter().rev().map(Song::row).collect();
                if let Some(page) =
                    library.listening_page("Listening history  /  This device", rows)
                {
                    app.show_music(page);
                } else {
                    app.notice = "Session library full".into();
                }
                return;
            }
            _ => return,
        }
        cache.dirty = true;
    }

    pub fn update(&mut self, app: &mut App, library: &mut Library, closing: bool) {
        let options = library.cache.as_ref().and_then(Cache::options);
        let likes = library.browse_session.is_some();
        let Some(options) = options else {
            app.streaming_library(likes, None);
            return;
        };
        let p = &app.player;
        let generation = p.intent().generation;
        let played = options.record
            && p.status == Status::Playing
            && !p.paused
            && self.generation != Some(generation);
        let song = played
            .then(|| Song::new(library, p.playing().track.get()))
            .flatten();
        let changed = options.queue && self.revision != Some(p.revision());
        let songs = if changed {
            p.queue()
                .iter()
                .map(|entry| Song::new(library, entry.track.get()))
                .collect::<Option<Vec<_>>>()
        } else {
            None
        };

        let Some(cache) = &mut library.cache else {
            return;
        };
        let state = &mut cache.data.listening;
        if let Some(song) = song {
            self.generation = Some(generation);
            let history = Arc::make_mut(&mut state.history);
            if history.len() >= HISTORY {
                history.remove(0);
            }
            history.push(song);
            cache.dirty = true;
        }
        if let Some(q) = &mut state.queue {
            if changed {
                self.revision = Some(p.revision());
                let Some(songs) = songs else {
                    state.queue = None;
                    app.streaming_library(likes, cache.options());
                    cache.dirty = true;
                    app.notice = "Queue contains unavailable songs. Saving disabled".into();
                    return;
                };
                q.songs = Arc::new(songs);
            }
            let seconds = p.seconds.min(86399);
            if changed
                || q.current != p.current()
                || q.seconds.abs_diff(seconds) >= 60
                || (closing && q.seconds != seconds)
            {
                q.current = p.current();
                q.seconds = seconds;
                cache.dirty = true;
            }
        }
        app.streaming_library(likes, cache.options());
    }
}
