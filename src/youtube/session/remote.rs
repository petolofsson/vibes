//! Commands are applied by the same foreground loop as keyboard input.
//! Hold at most one search, without blocking transport or another caller.
use crate::{
    control::{Caller, Reply, Request, Song},
    youtube::{
        catalog::{Query, browse::Card},
        library::Library,
    },
};
use futures_util::future::LocalBoxFuture;
use std::sync::Arc;
use vibes::{
    app::{
        App,
        music::{CatalogQuery, MusicPage},
    },
    playback::{Entry, Status},
    provider::Item,
};

fn song(library: &Library, entry: Entry) -> Option<Song> {
    let row = library.track(entry.track.get())?;
    Some(Song {
        title: row.title.clone(),
        artist: row
            .artist
            .as_ref()
            .or(row.channel.as_ref())
            .cloned()
            .unwrap_or_default(),
    })
}

fn playing(app: &App, library: &Library) -> Reply {
    if app.player.intent().stopped {
        return Reply::Ended;
    }
    song(library, app.player.playing()).map_or(Reply::Empty, Reply::Playing)
}

fn transport(req: Request, app: &mut App, library: &Library, busy: bool) -> Reply {
    let p = &mut app.player;
    match req {
        Request::Now => {
            let Some(song) = song(library, p.playing()) else {
                return Reply::Empty;
            };
            let state = match p.status {
                Status::Failed(_) | Status::Ended => p.status.label(),
                _ if p.paused => "Paused",
                Status::Paused => "Loading",
                _ => p.status.label(),
            };
            let duration = if p.duration() > 0 {
                p.duration()
            } else {
                library
                    .track(p.playing().track.get())
                    .and_then(|row| row.duration)
                    .unwrap_or_default()
            };
            Reply::Now {
                song,
                state: state.into(),
                seconds: p.seconds,
                duration,
            }
        }
        Request::Queue => Reply::Queue(
            p.queue()
                .iter()
                .skip(p.current() + 1)
                .filter_map(|&e| song(library, e))
                .collect(),
        ),
        Request::Add => {
            if !busy && app.open_playing_playlist() {
                Reply::Opened
            } else {
                Reply::Unavailable
            }
        }
        Request::Volume(n) => {
            p.set_volume(n);
            p.muted = false;
            Reply::Volume(p.volume())
        }
        _ if p.queue().is_empty() => Reply::Empty,
        Request::Pause => {
            if !p.paused && !p.status.failed() {
                p.toggle();
            }
            if p.intent().stopped || p.status.failed() {
                Reply::Ended
            } else {
                Reply::Paused
            }
        }
        Request::Play => {
            if p.paused || p.status.failed() || p.intent().stopped {
                p.toggle();
            }
            playing(app, library)
        }
        Request::Next | Request::Prev => {
            p.skip(if req == Request::Next { 1 } else { -1 });
            app.lyric = None;
            app.queue_cursor = p.current();
            playing(app, library)
        }
        Request::Search(_) => unreachable!("search uses a cancellable catalog task"),
    }
}

// Use provider song order, ignoring folder results. Insert only the requested
// song, so the existing queue resumes after it and the browsing view stays put.
fn select(app: &mut App, library: &Library, page: Arc<MusicPage>) -> Reply {
    let Some(id) = page.rows.iter().find_map(|r| match r.item {
        Item::Track(id) if r.available => Some(id),
        _ => None,
    }) else {
        return Reply::NoMatch;
    };
    let at = if app.player.queue().is_empty() {
        0
    } else {
        app.player.current() + 1
    };
    if !app.player.insert(&[id], true) {
        return Reply::Full;
    }
    app.refresh_music(&page, &[]);
    app.player.play(at);
    app.queue_cursor = at;
    app.lyric = None;
    playing(app, library)
}

struct Search {
    key: CatalogQuery,
    query: Query,
    cards: Vec<Card>,
    generation: u64,
    revision: u64,
    paused: bool,
    seek: u64,
}

impl Search {
    fn finish(self, app: &mut App, library: &mut Library) -> Reply {
        let intent = app.player.intent();
        if self.generation != intent.generation
            || self.revision != app.player.revision()
            || self.paused != intent.paused
            || self.seek != intent.seek
            || app.layer.is_some()
        {
            return Reply::Busy;
        }
        if self.cards.is_empty() {
            return Reply::NoMatch;
        }
        match library.store_catalog(self.key, self.cards, self.query.action, self.query.title) {
            Some(page) => select(app, library, page),
            None => Reply::Full,
        }
    }
}

type Pending = LocalBoxFuture<'static, (Caller, Result<Search, Reply>)>;

#[derive(Default)]
pub(super) struct Controls {
    pending: Option<Pending>,
}

impl Controls {
    pub fn request(
        &mut self,
        (caller, req): (Caller, Request),
        app: &mut App,
        library: &Library,
        busy: bool,
        allowed: bool,
    ) -> Option<(Caller, Reply)> {
        let Request::Search(text) = req else {
            return Some((caller, transport(req, app, library, busy)));
        };
        if !allowed {
            return Some((caller, Reply::Permission));
        }
        if busy || app.layer.is_some() || self.pending.is_some() {
            return Some((caller, Reply::Busy));
        }
        let key = CatalogQuery::Search(text);
        if let Some(page) = library.cached_catalog(&key) {
            return Some((caller, select(app, library, page)));
        }
        let Some(query) = Query::new(&key, library) else {
            return Some((caller, Reply::SearchFailed));
        };
        let account = library.browse_session.clone();
        let intent = app.player.intent();
        let revision = app.player.revision();
        self.pending = Some(Box::pin(async move {
            let result = query
                .catalog(account.as_ref())
                .await
                .map(|cards| Search {
                    key,
                    query,
                    cards,
                    generation: intent.generation,
                    revision,
                    paused: intent.paused,
                    seek: intent.seek,
                })
                .map_err(|_| Reply::SearchFailed);
            (caller, result)
        }));
        None
    }

    pub async fn complete(&mut self, app: &mut App, library: &mut Library) -> (Caller, Reply) {
        let Some(work) = self.pending.as_mut() else {
            return std::future::pending().await;
        };
        let (caller, result) = work.await;
        self.pending = None;
        let reply = if caller.connected() {
            result.map_or_else(|reply| reply, |search| search.finish(app, library))
        } else {
            Reply::Busy
        };
        (caller, reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::catalog::browse;
    use vibes::config::Config;

    fn search(app: &App, library: &Library) -> Search {
        let intent = app.player.intent();
        let key = CatalogQuery::Search("Test".into());
        let cards = browse::search(
            br#"[
            {"folder":"artist","key":"artist","title":"Ignore"},
            {"id":"aZ03x-_9876","title":"First","artist":"Band","album":"Album","duration":195},
            {"id":"bZ03x-_9876","title":"Second","artist":"Band","album":"Album","duration":180}
        ]"#,
            false,
        )
        .unwrap();
        Search {
            query: Query::new(&key, library).unwrap(),
            key,
            cards,
            generation: intent.generation,
            revision: app.player.revision(),
            paused: intent.paused,
            seek: intent.seek,
        }
    }

    #[test]
    fn search_plays_one_song_and_preserves_upcoming_entries() {
        let mut library = Library::default();
        let mut app = App::music(Config::default(), true);
        let first = search(&app, &library);
        let page = library
            .store_catalog(
                first.key,
                first.cards,
                first.query.action,
                first.query.title,
            )
            .unwrap();
        let Some(Item::Track(first)) = page
            .rows
            .iter()
            .find(|r| r.available && matches!(r.item, Item::Track(_)))
            .map(|r| r.item)
        else {
            panic!()
        };
        app.show_music(page);
        app.play_music(first);
        let upcoming = app.player.queue()[1];
        assert!(
            matches!(search(&app,&library).finish(&mut app,&mut library),Reply::Playing(song) if song.title=="First")
        );
        assert_eq!(app.player.queue().len(), 3);
        assert_eq!(app.player.current(), 1);
        assert_eq!(app.player.queue()[2], upcoming);
        assert_eq!(
            transport(Request::Queue, &mut app, &library, false),
            Reply::Queue(vec![Song {
                title: "Second".into(),
                artist: "Band".into()
            }])
        );
        let stale = search(&app, &library);
        assert!(
            matches!(transport(Request::Next,&mut app,&library,false),Reply::Playing(s) if s.title=="Second")
        );
        assert_eq!(stale.finish(&mut app, &mut library), Reply::Busy);
        assert!(
            matches!(transport(Request::Prev,&mut app,&library,false),Reply::Playing(s) if s.title=="First")
        );
    }

    #[test]
    fn idempotent_transport_volume_and_progress() {
        let mut library = Library::default();
        let mut app = App::music(Config::default(), true);
        assert_eq!(
            transport(Request::Play, &mut app, &library, false),
            Reply::Empty
        );
        assert_eq!(
            transport(Request::Add, &mut app, &library, false),
            Reply::Unavailable
        );
        assert!(matches!(
            search(&app, &library).finish(&mut app, &mut library),
            Reply::Playing(_)
        ));
        app.player.status = Status::Playing;
        app.player.seconds = 32;
        let generation = app.player.intent().generation;
        for _ in 0..2 {
            assert_eq!(
                transport(Request::Pause, &mut app, &library, false),
                Reply::Paused
            );
            assert!(app.player.paused);
        }
        assert!(
            matches!(transport(Request::Now,&mut app,&library,false),Reply::Now {state,seconds:32,duration:195,song} if state=="Paused" && song.artist=="Band")
        );
        for _ in 0..2 {
            assert!(matches!(
                transport(Request::Play, &mut app, &library, false),
                Reply::Playing(_)
            ));
            assert!(!app.player.paused);
        }
        assert_eq!(app.player.intent().generation, generation);
        assert_eq!(app.player.seconds, 32);
        for percent in [70, 10, 5, 2, 1, 0, 100] {
            app.player.muted = true;
            assert_eq!(
                transport(Request::Volume(percent), &mut app, &library, false),
                Reply::Volume(percent)
            );
            assert_eq!(app.player.intent().volume.percent(), percent);
            assert_eq!(app.player.intent().muted, percent == 0);
            assert!(!app.player.muted);
        }
    }
}
