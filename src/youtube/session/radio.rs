//! Keep one cancellable radio lookup near the end of the actual playing queue.
//! A lookup never selects a song. Only a natural end can resume late results.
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
    waiting: Option<u64>,
    // Removing a suggestion from the queue should not suggest it again.
    offered: HashSet<TrackId>,
    failed: bool,
}

impl Radio {
    pub fn ended(&mut self, app: &App) {
        if self.work.is_some() && app.player.intent().stopped {
            self.waiting = Some(app.player.intent().generation);
        }
    }

    pub fn sync(&mut self, app: &App, library: &Library, allowed: bool) {
        let p = &app.player;
        let intent = p.intent();
        let enabled = allowed
            && app.config.ui.album_radio
            && p.repeat == Repeat::Off
            && !p.status.failed()
            && !self.failed
            && p.queue().len() < MAX_QUEUE
            && p.queue().len().saturating_sub(p.current() + 1) <= 3;
        let waiting = intent.stopped && self.waiting == Some(intent.generation);
        if !enabled
            || self.revision != Some(p.revision())
            || (intent.stopped && !waiting)
            || (self.waiting.is_some() && !waiting)
        {
            self.work = None;
            self.waiting = None;
            self.revision = Some(p.revision());
        }
        if !enabled
            || self.work.is_some()
            || p.status != Status::Playing
            || intent.stopped
            || intent.paused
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
        self.work = Some(Box::pin(async move { query.fetch(None).await }));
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
            || (intent.stopped && waiting != Some(intent.generation))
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
        if intent.stopped && waiting == Some(intent.generation) {
            app.player.play(index);
            app.queue_cursor = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::api::Read;
    use vibes::{actions::Action, app::music::CatalogQuery, playback::Update};

    fn songs() -> Vec<Row> {
        let mut row = Read::default()
            .parse(br#"{"items":[{"id":"P","snippet":{"title":"First"}}]}"#)
            .unwrap()
            .rows
            .remove(0);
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
        radio.sync(&app, &library, true);
        assert!(radio.work.is_some());
        // The helper future stays unpolled. Tests supply synthetic replies.
        (app, library, radio)
    }

    fn end(app: &mut App, radio: &mut Radio) {
        let intent = app.player.intent();
        app.player.apply(Update {
            status: Status::Ended,
            generation: intent.generation,
            seek: intent.seek,
            seconds: 10,
            duration: 10,
        });
        radio.ended(app);
    }

    #[test]
    fn preloaded_and_late_radio_continue_once_without_replaying_or_navigating() {
        for late in [false, true] {
            let (mut app, mut library, mut radio) = playing();
            let original = app.player.intent();
            if late {
                end(&mut app, &mut radio);
                radio.sync(&app, &library, true);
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
    fn stop_queue_edits_repeat_failure_or_opt_out_cancel_the_pending_mix() {
        for change in 0..6 {
            let (mut app, library, mut radio) = playing();
            match change {
                0 => app.player.stop(),
                1 => {
                    let _ = app.player.move_entry(0, 1);
                }
                2 => app.player.cycle_repeat(),
                3 => app.player.status = Status::Failed("Unavailable"),
                4 => app.config.ui.album_radio = false,
                _ => {
                    end(&mut app, &mut radio);
                    app.player.stop();
                }
            }
            radio.sync(&app, &library, true);
            assert!(radio.work.is_none());
            assert_eq!(app.player.queue().len(), 2);
        }
    }
}
