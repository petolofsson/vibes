//! Keep one cancellable radio lookup near the end of the actual playing queue.
//! A lookup never selects a song. Only a natural end can resume late results.
use super::loading::Loading;
use crate::youtube::{api::Row, catalog::Query, external::TrackId, library::Library};
use futures_util::future::LocalBoxFuture;
use std::collections::HashSet;
use vibes::{
    app::App,
    playback::{MAX_QUEUE, Repeat, Status},
};

type ResultRows = Result<Vec<Row>, &'static str>;

#[derive(Default)]
pub(super) struct Radio {
    work: Option<LocalBoxFuture<'static, ResultRows>>,
    revision: Option<u64>,
    attempted: Option<u64>,
    waiting: Option<(u64, u64)>,
    // Removing a suggestion from the queue should not suggest it again.
    offered: HashSet<TrackId>,
    failed: bool,
}

impl Radio {
    pub fn ended(&mut self, app: &App, finished_generation: u64) {
        let p = &app.player;
        let intent = p.intent();
        // A short track can finish before Playing arrives or while more rows
        // are loading. Never retry a completed lookup for that same track.
        if intent.stopped && (self.work.is_some() || self.attempted != Some(finished_generation)) {
            self.waiting = Some((p.revision(), intent.generation));
        }
    }

    pub fn sync(&mut self, app: &App, library: &Library, allowed: bool, loading: &Loading) {
        let p = &app.player;
        let intent = p.intent();
        if self.revision != Some(p.revision()) {
            self.work = None;
            self.failed = false;
            self.revision = Some(p.revision());
        }
        let enabled = allowed
            && app.config.ui.album_radio
            && p.repeat == Repeat::Off
            && !p.status.failed()
            && !self.failed
            && p.queue().len() < MAX_QUEUE
            && p.queue().len().saturating_sub(p.current() + 1) <= 3;
        let waiting = intent.stopped && self.waiting == Some((p.revision(), intent.generation));
        if !enabled || (intent.stopped && !waiting) || (self.waiting.is_some() && !waiting) {
            self.work = None;
            self.waiting = None;
            return;
        }
        // The playlist owns the next slot until its final page arrives.
        if loading.extending_queue(app) {
            self.work = None;
            return;
        }
        if self.work.is_some()
            || (!waiting && (p.status != Status::Playing || intent.paused))
            || self.attempted == Some(intent.generation)
        {
            return;
        }
        let Some(recent) = p.queue().get(..=p.current()) else {
            return;
        };
        let seeds: Vec<_> = recent
            .iter()
            .rev()
            .take(5)
            .filter_map(|entry| {
                library
                    .track(entry.track.get())?
                    .track
                    .as_ref()
                    .map(TrackId::as_str)
            })
            .collect();
        if seeds.is_empty() {
            return;
        }
        let query = Query::refill(&seeds);
        self.attempted = Some(intent.generation);
        let account = library.browse_session.clone();
        self.work = Some(Box::pin(async move { query.fetch(account.as_ref()).await }));
    }

    pub async fn next(&mut self) -> ResultRows {
        match &mut self.work {
            Some(work) => work.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, library: &mut Library, result: ResultRows) {
        self.work = None;
        let waiting = self.waiting.take();
        let p = &app.player;
        let intent = p.intent();
        if self.revision != Some(p.revision())
            || p.repeat != Repeat::Off
            || p.status.failed()
            || !app.config.ui.album_radio
            || (intent.stopped && waiting != Some((p.revision(), intent.generation)))
        {
            return;
        }
        let mut rows = match result {
            Ok(rows) => rows,
            Err(e) => {
                crate::diagnostics::log::warn("radio", "lookup_failed");
                self.failed = true;
                app.notice = format!("Radio paused. {e}");
                return;
            }
        };
        let mut skip: HashSet<_> = p
            .queue()
            .iter()
            .filter_map(|entry| library.track(entry.track.get())?.track.clone())
            .collect();
        rows.retain(|row| {
            row.track
                .as_ref()
                .is_some_and(|id| !self.offered.contains(id) && skip.insert(id.clone()))
        });
        let index = p.queue().len();
        rows.truncate(25.min(MAX_QUEUE.saturating_sub(index)));
        if rows.is_empty() {
            app.notice = "No new radio songs".into();
            return;
        }
        self.offered
            .extend(rows.iter().filter_map(|r| r.track.clone()));
        let Some(page) = library.radio(rows) else {
            self.failed = true;
            app.notice = "Radio reached the session limit".into();
            return;
        };
        if !app.append_radio(&page) {
            app.notice = "Radio reached the queue limit".into();
            return;
        }
        if intent.stopped {
            app.player.play(index);
            app.queue_cursor = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::{
        api::{Page, Read, Source},
        session::loading::ResultPage,
    };
    use vibes::{actions::Action, app::music::CatalogQuery, playback::Update};

    fn playlists() -> Page {
        Read::default()
            .parse(br#"{"items":[{"id":"P","snippet":{"title":"First"}}]}"#)
            .unwrap()
    }

    fn songs() -> Vec<Row> {
        let mut row = playlists().rows.remove(0);
        row.playlist = None;
        ["aZ03x-_9876", "bZ03x-_9876", "cZ03x-_9876", "cZ03x-_9876"]
            .iter()
            .map(|id| {
                let mut r = row.clone();
                r.track = TrackId::parse(id.to_string());
                r.title = id.to_string();
                r
            })
            .collect()
    }

    fn playing() -> (App, Library, Radio) {
        let mut library = Library::default();
        let mut app = App::music(Default::default(), true);
        app.show_music(
            library
                .store_catalog(
                    CatalogQuery::Discovery,
                    songs()[..2]
                        .iter()
                        .cloned()
                        .map(crate::youtube::catalog::browse::Card::Song)
                        .collect(),
                    Action::Discovery,
                    "Test".into(),
                )
                .unwrap(),
        );
        app.play_music(2);
        app.player.status = Status::Playing;
        let mut radio = Radio::default();
        radio.sync(&app, &library, true, &Loading::default());
        assert!(radio.work.is_some());
        // The helper future stays unpolled. Tests supply synthetic replies.
        (app, library, radio)
    }

    fn end(app: &mut App, radio: &mut Radio) {
        let intent = app.player.intent();
        app.player.apply(Update {
            levels: None,
            status: Status::Ended,
            generation: intent.generation,
            seek: intent.seek,
            seconds: 10,
            duration: 10,
        });
        radio.ended(app, intent.generation);
    }

    #[test]
    fn preloaded_and_late_radio_continue_once_without_replaying_or_navigating() {
        for late in [false, true] {
            let (mut app, mut library, mut radio) = playing();
            let original = app.player.intent();
            if late {
                end(&mut app, &mut radio);
                radio.sync(&app, &library, true, &Loading::default());
                assert!(app.player.intent().stopped);
            }
            radio.complete(&mut app, &mut library, Ok(songs()));
            assert_eq!(app.player.queue().len(), 3);
            if !late {
                assert!(original == app.player.intent());
                end(&mut app, &mut radio);
            }
            assert_eq!(app.player.current(), 2);
            assert!(!app.player.intent().paused && !app.player.intent().stopped);
            assert_eq!(app.music_page().unwrap().title, "Test");
            assert_eq!(
                library
                    .track(app.player.playing().track.get())
                    .unwrap()
                    .title,
                "cZ03x-_9876"
            );
        }
    }

    #[test]
    fn radio_waits_for_the_last_playlist_page_and_follows_its_playable_songs() {
        for extra in [false, true] {
            let mut app = App::music(Default::default(), true);
            let mut library = Library::default();
            let mut loading = Loading::default();
            let mut radio = Radio::default();
            let root = playlists();
            let source = Source::Entries(root.rows[0].playlist.clone().unwrap());
            let root = library.store(root, None).unwrap();
            let collection = root.key.unwrap();
            app.show_music(root);
            let first = Page {
                source: source.clone(),
                rows: songs()[..1].to_vec(),
                next: Some("last".into()),
            };
            loading
                .complete(
                    ResultPage::First(collection, 0, Ok(first)),
                    &mut app,
                    &mut library,
                )
                .unwrap();
            let key = app.music_page().unwrap().key.unwrap();
            app.play_music(1);
            app.player.status = Status::Playing;
            radio.sync(&app, &library, true, &loading);
            assert!(radio.work.is_none());
            end(&mut app, &mut radio);
            loading.ended(&app);
            radio.sync(&app, &library, true, &loading);
            assert!(radio.work.is_none());

            let last = Page {
                source,
                rows: if extra {
                    vec![songs()[1].clone()]
                } else {
                    vec![]
                },
                next: None,
            };
            loading
                .complete(ResultPage::More(key, Ok(last)), &mut app, &mut library)
                .unwrap();
            if extra {
                assert_eq!(app.player.current(), 1);
                assert!(!app.player.intent().stopped);
                radio.sync(&app, &library, true, &loading);
                // This track finishes before the first Playing update.
                end(&mut app, &mut radio);
            }
            assert!(app.player.intent().stopped);
            radio.sync(&app, &library, true, &loading);
            assert!(radio.work.is_some());
            let length = app.player.queue().len();
            radio.complete(&mut app, &mut library, Ok(songs()[2..].to_vec()));
            assert_eq!(app.player.current(), length);
            assert_eq!(app.queue_cursor, length);
            assert!(!app.player.intent().stopped && !app.player.intent().paused);
            assert_eq!(app.music_page().unwrap().key, Some(key));
            assert_eq!(app.music_page().unwrap().rows.len(), length);
        }
    }

    #[test]
    fn an_empty_mix_does_not_trigger_another_lookup_at_the_end() {
        for late in [false, true] {
            let (mut app, mut library, mut radio) = playing();
            if late {
                end(&mut app, &mut radio);
            }
            radio.complete(&mut app, &mut library, Ok(songs()[..2].to_vec()));
            if !late {
                end(&mut app, &mut radio);
            }
            radio.sync(&app, &library, true, &Loading::default());
            assert!(app.player.intent().stopped && radio.work.is_none());
        }
    }

    #[test]
    fn lookup_failure_does_not_disable_radio_on_the_next_list() {
        let (mut app, mut library, mut radio) = playing();
        radio.complete(&mut app, &mut library, Err("Unavailable"));
        end(&mut app, &mut radio);
        radio.sync(&app, &library, true, &Loading::default());
        assert!(app.player.intent().stopped && radio.work.is_none());

        app.show_music(
            library
                .listening_page("Another", songs()[2..3].to_vec())
                .unwrap(),
        );
        app.play_music(3);
        app.player.status = Status::Playing;
        radio.sync(&app, &library, true, &Loading::default());
        assert!(radio.work.is_some());
    }

    #[test]
    fn sleep_timer_cancels_radio_while_waiting_for_a_late_mix() {
        let (mut app, mut library, mut radio) = playing();
        let deadline = std::time::Instant::now();
        app.sleep = Some(deadline);
        end(&mut app, &mut radio);
        app.expire_sleep(deadline);
        radio.complete(&mut app, &mut library, Ok(songs()));
        radio.sync(&app, &library, true, &Loading::default());
        assert!(app.player.intent().stopped && radio.work.is_none());
        assert_eq!(app.player.queue().len(), 2);
    }

    #[test]
    fn stop_queue_edits_repeat_failure_or_opt_out_cancel_the_pending_mix() {
        for change in 0..8 {
            let (mut app, library, mut radio) = playing();
            match change {
                0 => app.player.stop(),
                1 => {
                    let _ = app.player.move_entry(0, 1);
                }
                2 => app.player.cycle_repeat(),
                3 => app.player.status = Status::Failed("Unavailable"),
                4 => app.config.ui.album_radio = false,
                5 => {
                    end(&mut app, &mut radio);
                    app.player.stop();
                }
                6 => app.player.skip(1),
                _ => {
                    end(&mut app, &mut radio);
                    let _ = app.player.move_entry(0, 1);
                }
            }
            radio.sync(&app, &library, true, &Loading::default());
            assert!(radio.work.is_none());
            assert_eq!(app.player.queue().len(), 2);
        }
    }
}
