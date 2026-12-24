use super::{
    Result, Stop,
    library::{Library, Load},
    terminal::Ui,
};
use crossterm::{
    event::{EnableMouseCapture, Event, KeyEventKind},
    execute,
};
use futures_util::StreamExt;
use std::{io::stdout, pin::Pin, time::Duration};
use tokio::time::{Instant, sleep_until};
use vibes::{
    app::{
        App,
        mouse::{HitMap, MouseEffect},
        music::MusicRequest,
    },
    playback::{Intent, Status, Update},
};
use vibes_spotify::{Catalog, Command, Record, Remote, Report, State, StreamTest};

pub enum Output {
    Device(Remote),
    Browser(StreamTest),
}

impl Output {
    fn expires(&self) -> Instant {
        match self {
            Self::Device(device) => device.expires(),
            Self::Browser(tab) => tab.expires(),
        }
    }
    async fn receive(&mut self) -> std::result::Result<Report, vibes_spotify::Error> {
        match self {
            Self::Device(device) => device.receive().await,
            Self::Browser(tab) => tab.receive().await,
        }
    }
}

type Fetch<'a> =
    Pin<Box<dyn Future<Output = std::result::Result<Vec<Record>, vibes_spotify::Error>> + 'a>>;
struct Pending<'a> {
    load: Load,
    generation: u64,
    fetch: Fetch<'a>,
}

fn command<'a>(library: &'a Library, before: Intent, now: Intent, seq: u64) -> Option<Command<'a>> {
    if before.generation == now.generation
        && before.seek == now.seek
        && before.muted == now.muted
        && before.volume == now.volume
        && before.paused == now.paused
        && before.stopped == now.stopped
    {
        return None;
    }
    let track = if now.stopped {
        None
    } else {
        library.track(now.entry.track.get())
    };
    Some(Command {
        seq,
        generation: now.generation,
        track,
        seek: now.seek,
        seconds: now.seconds,
        paused: now.paused,
        volume: if now.muted { 0 } else { now.volume.percent() },
    })
}

fn feedback(app: &mut App, report: Report, seq: u64) {
    if seq != report.seq || seq == 0 {
        return;
    }
    let status = match report.state {
        State::Ready => return,
        State::Playing => Status::Playing,
        State::Paused => Status::Paused,
        State::Ended => Status::Ended,
        State::Failed => {
            app.notice = "Playback failed. Check your Spotify player.".into();
            Status::Failed("Spotify playback failed")
        }
    };
    let intent = app.player.intent();
    let current = app.player.current();
    app.player.apply(Update {
        levels: None,
        status,
        generation: intent.generation,
        seek: intent.seek,
        seconds: report.seconds,
        duration: report.duration,
    });
    if app.queue_cursor == current {
        app.queue_cursor = app.player.current();
    }
}

pub async fn run(ui: &mut Ui, catalog: Catalog, mut stream: Output) -> Result<()> {
    let mut library = Library::default();
    let mut app = App::spotify(ui.config.clone());
    if let Output::Device(device) = &stream
        && let Some(level) = device.volume()
    {
        app.player.set_volume(level);
    }
    if app.config.ui.mouse {
        execute!(stdout(), EnableMouseCapture)?;
    }
    let mut hits = HitMap::default();
    let mut pending: Option<Pending<'_>> = None;
    let mut request = Some(MusicRequest::LoadPlaylists);
    let start = Instant::now();
    let mut seq = 0;
    while !app.quit {
        if let Some(next) = request.take() {
            pending = None;
            app.set_music_loading(None);
            if let Some(load) = library.prepare(&mut app, next) {
                app.set_music_loading(Some("Loading Spotify…"));
                let fetch = Box::pin(catalog.read(load.query.clone()));
                pending = Some(Pending {
                    generation: app.nav.generation,
                    load,
                    fetch,
                });
            }
        }
        app.refresh_side();
        ui.screen.draw(|frame| {
            let area = frame.area();
            app.resize(area.width, area.height);
            vibes::ui::render_into(frame.buffer_mut(), &app, ui.mono, &mut hits);
        })?;
        let mut before = app.player.intent();
        let wake = app
            .prefix
            .wake()
            .map_or(stream.expires(), |ms| start + Duration::from_millis(ms));
        let ms = || start.elapsed().as_millis() as u64;
        tokio::select! {
            result = stream.receive() => {
                let report = result?;
                if matches!(stream, Output::Device(_)) && seq != 0 && report.seq == seq
                    && matches!(report.state, State::Paused | State::Playing) {
                    // Reflect changes made on the device without echoing them.
                    app.player.paused = report.state == State::Paused;
                    before.paused = app.player.paused;
                }
                feedback(&mut app, report, seq);
            }
            _ = sleep_until(app.sleep.map(Instant::from_std).unwrap_or(start)),if app.sleep.is_some()=>app.expire_sleep(std::time::Instant::now()),
            _ = sleep_until(wake) => { let _ = app.on_time(ms()); }
            rows = async {
                match &mut pending {
                    Some(task) => task.fetch.as_mut().await,
                    None => std::future::pending().await,
                }
            } => {
                let Some(task) = pending.take() else { continue };
                app.set_music_loading(None);
                match rows {
                    Ok(records) => library.finish(&mut app, task.load, records),
                    Err(error) => app.notice = error.message().into(),
                }
            }
            event = ui.events.next() => {
                let event = event.ok_or(Stop::Terminal)??;
                if crossterm::terminal::size()? != (app.width, app.height) { continue; }
                match event {
                    Event::Key(key) if key.kind != KeyEventKind::Release => app.input(key, ms()),
                    Event::Paste(text) => app.paste(&text),
                    Event::Mouse(mouse) => {
                        if app.mouse(&hits, mouse, ms()) == MouseEffect::None { continue; }
                    }
                    Event::Resize(..) => (),
                    _ => continue,
                }
            }
        }
        request = app.take_music_request();
        if pending.as_ref().is_some_and(|p| {
            app.music_loading().is_none()
                || app.layer.is_some()
                || p.generation != app.nav.generation
                || !app.browse_request_current(&p.load.request)
        }) {
            pending = None;
            app.set_music_loading(None);
        }
        let after = app.player.intent();
        let volume_changed = before.volume != after.volume || before.muted != after.muted;
        if volume_changed
            && let Output::Device(device) = &stream
            && !device.adjustable()
        {
            app.player.set_volume(before.volume.percent());
            app.player.muted = before.muted;
            app.notice = "Change the volume on your Spotify device.".into();
        }
        if let Some(cmd) = command(&library, before, app.player.intent(), seq + 1) {
            seq += 1;
            match &mut stream {
                Output::Device(device) => device.send(cmd, volume_changed)?,
                Output::Browser(tab) => tab.send(cmd).await?,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{buffer::Buffer, layout::Rect};
    use vibes::{
        app::Layer,
        navigation::{Pane, SearchTab},
    };
    use vibes_spotify::{Kind, Query};
    fn record(kind: Kind, name: &str, id: char) -> Record {
        Record {
            kind,
            name: name.into(),
            id: id.to_string().repeat(22),
            artist: Some("Test artist".into()),
            available: true,
            duration: Some(180),
        }
    }
    fn draw(app: &mut App, w: u16, h: u16) -> String {
        app.resize(w, h);
        let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
        vibes::ui::render_into(&mut buf, app, false, &mut HitMap::default());
        buf.content.iter().map(|cell| cell.symbol()).collect()
    }
    fn key(app: &mut App, code: KeyCode, mods: KeyModifiers) {
        app.input(KeyEvent::new(code, mods), 1);
        app.refresh_side();
    }
    #[test]
    fn spotify_search_playlist_can_refresh_without_loading_the_playlist_index() {
        use vibes::app::music::CatalogQuery;
        let mut app = App::spotify(Default::default());
        let mut lib = Library::default();
        let search = MusicRequest::Catalog(CatalogQuery::Search("Test".into()));
        let load = lib.prepare(&mut app, search).unwrap();
        lib.finish(&mut app, load, vec![record(Kind::Playlist, "Test", 'p')]);
        let page = app.music_page().unwrap().key.unwrap();
        let load = lib
            .prepare(&mut app, MusicRequest::Folder { page, index: 0 })
            .unwrap();
        lib.finish(&mut app, load, vec![]);
        let page = app.music_page().unwrap().key.unwrap();
        assert!(draw(&mut app, 120, 35).contains('↻'));
        let load = lib
            .prepare(&mut app, MusicRequest::RefreshPlaylist { page })
            .unwrap();
        assert_eq!(load.query, Query::Playlist("p".repeat(22)));
        lib.finish(&mut app, load, vec![record(Kind::Track, "New", 'a')]);
        assert!(draw(&mut app, 120, 35).contains('↻'));
        assert_eq!(app.music_page().unwrap().rows[0].title, "New");
    }

    #[test]
    fn refresh_reads_only_the_open_spotify_playlist_and_preserves_playback() {
        let mut app = App::spotify(Default::default());
        let mut lib = Library::default();
        let load = lib.prepare(&mut app, MusicRequest::LoadPlaylists).unwrap();
        lib.finish(
            &mut app,
            load,
            vec![
                record(Kind::Playlist, "One", 'p'),
                record(Kind::Playlist, "Two", 'q'),
            ],
        );
        let collection = app.music_page().unwrap().key.unwrap();
        let entries = MusicRequest::Entries {
            collection,
            index: 1,
        };
        let load = lib.prepare(&mut app, entries.clone()).unwrap();
        lib.finish(
            &mut app,
            load,
            vec![
                record(Kind::Track, "Old", 'a'),
                record(Kind::Track, "Remaining", 'b'),
            ],
        );
        let page = app.music_page().unwrap().key.unwrap();
        app.play_music(1);
        let queue = app.player.queue().to_vec();
        let depth = app.nav.parents.len();
        for _ in 0..2 {
            let load = lib
                .prepare(&mut app, MusicRequest::RefreshPlaylist { page })
                .unwrap();
            assert_eq!(load.query, Query::Playlist("q".repeat(22)));
            lib.finish(
                &mut app,
                load,
                vec![
                    record(Kind::Track, "Remaining", 'b'),
                    record(Kind::Track, "New", 'c'),
                ],
            );
            assert_eq!(app.music_page().unwrap().key, Some(page));
            assert_eq!(app.nav.parents.len(), depth);
            assert_eq!(app.player.queue(), queue);
            assert_eq!(lib.track(1), Some("aaaaaaaaaaaaaaaaaaaaaa"));
            assert_eq!(
                app.view().rows,
                [
                    vibes::provider::Item::Track(2),
                    vibes::provider::Item::Track(3)
                ]
            );
        }
        assert!(lib.prepare(&mut app, entries).is_none());
        assert_eq!(app.music_page().unwrap().rows[1].title, "New");
    }

    #[test]
    fn shared_player_search_album_queue_playback_and_quit() {
        use KeyCode::*;
        let plain = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;
        let mut app = App::spotify(Default::default());
        let mut lib = Library::default();
        let load = lib.prepare(&mut app, MusicRequest::LoadPlaylists).unwrap();
        lib.finish(&mut app, load, vec![record(Kind::Playlist, "My list", 'p')]);
        let frame = draw(&mut app, 150, 40);
        assert!(
            frame.contains("SPOTIFY") && frame.contains("My list") && !frame.contains("YouTube")
        );
        key(&mut app, Char(' '), ctrl);
        assert!(draw(&mut app, 150, 40).contains("SEARCH   /   Spotify"));
        app.paste("Test artist");
        key(&mut app, Enter, plain);
        let request = app.take_music_request().unwrap();
        let load = lib.prepare(&mut app, request).unwrap();
        assert_eq!(load.query, Query::Search("Test artist".into()));
        lib.finish(
            &mut app,
            load,
            vec![
                record(Kind::Track, "Song", 'a'),
                record(Kind::Album, "Album X", 'b'),
                record(Kind::Artist, "Artist X", 'c'),
                record(Kind::Playlist, "Other list", 'd'),
            ],
        );
        assert!(draw(&mut app, 150, 40).contains("Album X"));
        assert!(app.player.queue().is_empty());
        key(&mut app, Right, plain);
        key(&mut app, Right, plain);
        assert_eq!(app.view().search_tab, SearchTab::Albums);
        key(&mut app, Enter, plain);
        let request = app.take_music_request().unwrap();
        let load = lib.prepare(&mut app, request).unwrap();
        assert_eq!(load.query, Query::Album("b".repeat(22)));
        lib.finish(
            &mut app,
            load,
            vec![
                record(Kind::Track, "Track one", 'a'),
                record(Kind::Track, "Track two", 'e'),
            ],
        );
        let before = app.player.intent();
        key(&mut app, Enter, plain);
        assert_eq!(app.player.queue().len(), 2);
        let playing = app.player.intent();
        let cmd = command(&lib, before, playing, 1).unwrap();
        assert_eq!(cmd.track, Some("aaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!cmd.paused);
        let report = Report {
            seq: 1,
            state: State::Playing,
            seconds: 12,
            duration: 180,
        };
        feedback(&mut app, report, 1);
        assert_eq!(app.player.seconds, 12);
        key(&mut app, Char(' '), plain);
        assert!(
            command(&lib, playing, app.player.intent(), 2)
                .unwrap()
                .paused
        );
        feedback(
            &mut app,
            Report {
                state: State::Ended,
                ..report
            },
            2,
        );
        assert_eq!(app.player.current(), 0);
        key(&mut app, Char(' '), plain);
        feedback(
            &mut app,
            Report {
                seq: 3,
                state: State::Ended,
                ..report
            },
            3,
        );
        assert_eq!(app.player.current(), 1);
        assert_eq!(app.queue_cursor, 1);
        key(&mut app, Char('a'), ctrl);
        assert!(matches!(app.layer, Some(Layer::Playlists(_))));
        key(&mut app, Enter, plain);
        let request = app.take_music_request().unwrap();
        let load = lib.prepare(&mut app, request).unwrap();
        assert_eq!(load.query, Query::Playlist("p".repeat(22)));
        lib.finish(&mut app, load, vec![]);
        assert!(app.notice.contains("Added 1"));
        key(&mut app, Char('z'), plain);
        assert_eq!(app.focus, Pane::Queue);
        assert!(draw(&mut app, 55, 36).contains("Track two"));
        feedback(
            &mut app,
            Report {
                seq: 4,
                state: State::Failed,
                ..report
            },
            4,
        );
        assert!(app.player.paused);
        assert!(app.player.status.failed());
        assert_eq!(app.player.queue().len(), 2);
        assert_eq!(app.player.current(), 1);
        assert!(draw(&mut app, 55, 36).contains("Track two"));
        draw(&mut app, 120, 18);
        draw(&mut app, 150, 40);
        key(&mut app, Char('c'), ctrl);
        key(&mut app, Enter, plain);
        assert!(app.quit);
    }
}
