mod edges;
pub(crate) mod frame;

use crate::{
    desktop::{self, Desktop},
    local::{Selection, apply_update},
};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyCode, KeyEventKind,
    },
    execute,
    style::Print,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use futures_util::StreamExt;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    io::{self, Write, stdout},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::{
    signal::unix::{SignalKind, signal},
    time::{Instant, sleep_until},
};
use vibes::{
    app::{App, mouse::HitMap},
    config::{
        Config, InputOptions,
        files::{Source, music::MusicSource},
    },
    ui,
};

/// Use the same shortcuts and two-key sequences in setup and sign-in.
pub(crate) fn prompt_action(
    keys: &vibes::actions::Keys,
    key: crossterm::event::KeyEvent,
    prefix: &mut Option<(String, Instant)>,
) -> Option<vibes::actions::Action> {
    use vibes::actions::{Action::*, chord};
    let seq = chord(key)?;
    let single = keys.find(&seq);
    if single == Some(Quit) {
        *prefix = None;
    }
    if let Some((first, _)) = prefix
        .take()
        .filter(|(_, t)| t.elapsed() < Duration::from_millis(1500))
    {
        if single == Some(Cancel) {
            return None;
        }
        return keys.find(&format!("{first} {seq}"));
    }
    if !keys.continuations(&seq).is_empty() {
        *prefix = Some((seq, Instant::now()));
        return None;
    }
    single
}

// A panic hook runs before destructors. Only the first cleanup owns the terminal.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static GRAPHICS_DIRTY: AtomicBool = AtomicBool::new(false);
static MOUSE: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
pub(crate) static PANICKED: tokio::sync::Notify = tokio::sync::Notify::const_new();

pub(crate) fn install_panic_hook(message: &'static str) {
    std::panic::set_hook(Box::new(move |info| {
        FAILED.store(true, Ordering::SeqCst);
        restore();
        let _ = writeln!(io::stderr().lock(), "vibes: {message}");
        crate::diagnostics::log::crash(info.location());
        // A worker can unwind without stopping the UI task.
        PANICKED.notify_one();
    }));
}

// A worker can panic while an input or redraw is also ready. Serialize cleanup
// with each synchronous frame. Stdout's lock is reentrant for a UI panic.
pub(crate) fn begin_frame() -> io::Result<io::StdoutLock<'static>> {
    let output = stdout().lock();
    if FAILED.load(Ordering::SeqCst) {
        return Err(io::Error::other("worker panicked"));
    }
    Ok(output)
}

// SGR coordinates and all-motion reporting while mouse input is enabled.
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l";

fn restore() {
    let mut output = stdout().lock();
    if ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = terminal::disable_raw_mode();
        if GRAPHICS_DIRTY.swap(false, Ordering::SeqCst) {
            let _ = edges::clear_owned(&mut output);
        }
        if MOUSE.swap(false, Ordering::SeqCst) {
            let _ = execute!(stdout(), Print(MOUSE_OFF));
        }
        let _ = execute!(stdout(), DisableBracketedPaste, Show, LeaveAlternateScreen);
    }
}

pub(crate) struct Guard {
    edges: Option<edges::Edges>,
}

impl Guard {
    pub(crate) fn enter() -> io::Result<Self> {
        let _output = begin_frame()?;
        terminal::enable_raw_mode()?;
        ACTIVE.store(true, Ordering::SeqCst);
        let guard = Self {
            edges: edges::supported().then(edges::Edges::default),
        };
        execute!(stdout(), EnterAlternateScreen, Hide, EnableBracketedPaste)?;
        Ok(guard)
    }

    pub(crate) fn graphics_enabled(&self) -> bool {
        self.edges.is_some()
    }

    pub(crate) fn invalidate_edges(&mut self) {
        if let Some(edges) = &mut self.edges {
            edges.invalidate();
        }
    }

    pub(crate) fn surfaces(&mut self, surfaces: ui::Surfaces) -> io::Result<()> {
        if let Some(edges) = &mut self.edges {
            GRAPHICS_DIRTY.store(true, Ordering::SeqCst);
            edges.update(&mut stdout().lock(), surfaces)?;
            GRAPHICS_DIRTY.store(surfaces != ui::Surfaces::default(), Ordering::SeqCst);
        }
        Ok(())
    }

    pub(crate) fn capture(&mut self, enable: bool) -> io::Result<()> {
        if MOUSE.load(Ordering::SeqCst) != enable {
            let _output = begin_frame()?;
            if enable {
                MOUSE.store(true, Ordering::SeqCst);
                execute!(stdout(), Print(MOUSE_ON))?;
            } else {
                execute!(stdout(), Print(MOUSE_OFF))?;
                MOUSE.store(false, Ordering::SeqCst);
            }
        }
        Ok(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(_output) = begin_frame() {
            let _ = self.surfaces(ui::Surfaces::default());
        }
        restore();
    }
}

// Classify failures where the operation is known. Never carry the underlying
// I/O error (which can include private data) into the diagnostic writer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Failure {
    Runtime,
    Signals,
    Setup,
    Capture,
    Input,
    Draw,
    Graphics,
    MouseDraw,
    Worker,
    Library,
    PlaybackTask,
    PlaybackCommand,
    Desktop,
    Background,
}

impl Failure {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Library => "library_save",
            Self::Runtime => "runtime_setup",
            Self::Signals => "signal_setup",
            Self::Setup => "terminal_setup",
            Self::Capture => "mouse_capture",
            Self::Input => "input_read",
            Self::Draw => "frame_draw",
            Self::Graphics => "graphics_write",
            Self::MouseDraw => "mouse_draw",
            Self::Worker => "worker_panic",
            Self::PlaybackTask => "playback_task",
            Self::PlaybackCommand => "playback_command",
            Self::Desktop => "disconnected",
            Self::Background => "background_exit",
        }
    }
}

/// A shell background job with no terminal state, input thread, config watcher or UI clock.
pub async fn background(config: Config, files: Selection, mpris: bool) -> io::Result<u8> {
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hup = signal(SignalKind::hangup())?;
    let mut desktop = Desktop::open(mpris).await;
    if mpris && !desktop.connected() {
        return Err(io::ErrorKind::NotConnected.into());
    }
    let (mut app, mut session) = files.start();
    app.config = config;
    let result = async {
        loop {
            if app.player.status.failed() {
                return Err(io::Error::other("playback failed"));
            }
            if app.player.intent().stopped {
                return Ok(0);
            }
            desktop.publish(&app.player);
            let before = app.player.intent();
            tokio::select! {
                _ = PANICKED.notified() => return Err(io::Error::other("worker panicked")),
                _=interrupt.recv()=>return Ok(130),
                _=term.recv()=>return Ok(143),
                _=hup.recv()=>continue,
                update=session.changed()=>apply_update(&mut app,&session,update?)?,
                event=desktop.dispatch(&mut app.player)=>match event {
                    desktop::Event::Quit=>return Ok(0),
                    desktop::Event::Disconnected=>return Err(io::ErrorKind::NotConnected.into()),
                    desktop::Event::Handled=>{
                        if before!=app.player.intent(){session.submit(app.player.intent())?}
                    }
                },
            }
        }
    }
    .await;
    session.shutdown().await?;
    result
}

pub async fn run(
    config: Config,
    source: Source,
    input: InputOptions,
    files: Option<Selection>,
    mpris: bool,
) -> Result<u8, Failure> {
    let mut term = signal(SignalKind::terminate()).map_err(|_| Failure::Signals)?;
    let mut hup = signal(SignalKind::hangup()).map_err(|_| Failure::Signals)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| Failure::Signals)?;
    let mut desktop = Desktop::open(mpris).await;
    let (mut settings, unavailable) = crate::settings::Settings::new(source, input);
    let mut timings = crate::diagnostics::Timings::new();
    #[cfg(debug_assertions)]
    let mut trace = if files.is_none() {
        crate::diagnostics::trace::Trace::demo()
    } else {
        None
    };
    let mut guard = Guard::enter().map_err(|_| Failure::Setup)?;
    let mut hits = HitMap::default();
    let mut screen = Terminal::new(CrosstermBackend::new(stdout())).map_err(|_| Failure::Setup)?;
    let mut events = EventStream::new();
    let store = files
        .as_ref()
        .and_then(|f| f.library.as_ref())
        .map(|(s, _)| s.clone());
    let mut remember = match (&files, &store) {
        (None, _) => Some(MusicSource::Demo),
        (_, Some(_)) => Some(MusicSource::Local),
        _ => None,
    };
    let mut tags = files.as_ref().and_then(crate::local::index);
    let mut saved = None;
    let mut checkpoint = Instant::now() + Duration::from_secs(10);
    let (mut app, mut audio) = match files {
        None => (App::default(), None),
        Some(files) => {
            let (app, session) = files.start();
            (app, Some(session))
        }
    };
    app.config = config;
    settings.restore_preferences(&mut app).await;
    if let Some(session) = &audio
        && app.player.intent().analyze
    {
        session
            .submit(app.player.intent())
            .map_err(|_| Failure::PlaybackCommand)?;
    }
    let mono = std::env::var_os("NO_COLOR").is_some();
    let start = Instant::now();
    let mut next_tick = start + Duration::from_secs(1);
    let mut dirty = true;
    if mpris && !desktop.connected() {
        app.notice = "Desktop controls unavailable. Use the keyboard".into();
    } else if unavailable {
        app.notice = "Auto-reload unavailable. Restart to apply settings".into();
    }
    let result = async {
        loop {
            if dirty {
                desktop.publish(&app.player);
                app.refresh_side();
                let _frame = begin_frame().map_err(|_| Failure::Worker)?;
                guard.capture(app.config.ui.mouse).map_err(|_| Failure::Capture)?;
                let _draw = timings.draw.start();
                let _surfaces = frame::present(&mut screen,Some(&mut guard),&mut app,mono,&mut hits,|_|{})?;
                #[cfg(debug_assertions)]
                if let Some(trace) = &mut trace { trace.record(&app,_surfaces); }
                drop(_draw);
                drop(_frame);
                if let Some(source) = remember.take() && settings.player_opened(source, &mut app).await {
                    continue;
                }
                dirty = false;
            }
            let hint = app
                .prefix
                .wake()
                .map(|ms| start + Duration::from_millis(ms));
            let paused = app.player.paused;
            let before=app.player.intent();
            tokio::select! {
                _ = PANICKED.notified() => return Err(Failure::Worker),
                _ = sleep_until(app.sleep.map(Instant::from_std).unwrap_or(start)), if app.sleep.is_some()=>{
                    app.expire_sleep(std::time::Instant::now());
                    if let Some(session)=&audio && before!=app.player.intent(){session.submit(app.player.intent()).map_err(|_|Failure::PlaybackCommand)?;}
                    dirty=true;
                }
                result=async{tags.as_mut().expect("local index active").await},if tags.is_some()=>{
                    tags=None;
                    if let Ok(entries)=result{
                        for view in app.nav.parents.iter_mut().chain([&mut app.nav.view]){
                            view.set_tags(entries.clone());
                        }
                        dirty=true;
                    }
                }
                _ = sleep_until(checkpoint), if store.is_some()=>{
                    checkpoint=Instant::now()+Duration::from_secs(10);
                    if let Some((store,lib))=store.as_ref().zip(app.library.as_ref()){
                        let state=lib.snapshot(&app.player);
                        if saved.as_ref()!=Some(&state){
                            let store=store.clone();
                            match tokio::task::spawn_blocking(move ||store.save(&state).map(|_|state)).await{
                                Ok(Ok(state))=>saved=Some(state),
                                _=>{app.notice="Library save failed. Check free space and permissions".into();dirty=true;}
                            }
                        }
                    }
                }
                _ = interrupt.recv() => return Ok(130),
                _ = term.recv() => return Ok(143),
                _ = hup.recv() => return Ok(129),
                update = async {
                    let session = audio.as_mut().expect("select branch enabled only for local playback");
                    let update = session.changed().await?;
                    Ok::<_, io::Error>((session, update))
                }, if audio.is_some() => {
                    let (session, update) = update.map_err(|_| Failure::PlaybackTask)?;
                    if frame::levels(&mut screen, Some(&mut guard), &mut app, mono, &mut hits, update)? {
                        if before.analyze != app.player.intent().analyze {
                            session.submit(app.player.intent()).map_err(|_| Failure::PlaybackCommand)?;
                        }
                        continue;
                    }
                    apply_update(&mut app, session, update).map_err(|_| Failure::PlaybackCommand)?;
                    dirty = true;
                }
                event=desktop.dispatch(&mut app.player)=> {
                    match event {
                        desktop::Event::Quit=>return Ok(0),
                        desktop::Event::Disconnected=>{
                            crate::diagnostics::log::warn("desktop", "disconnected");
                            app.notice="Desktop controls disconnected. Use the keyboard".into();
                            dirty=true;
                        }
                        desktop::Event::Handled=>{
                            let current=app.player.intent();
                            if let Some(session)=audio.as_ref() && before!=current {
                                session.submit(current).map_err(|_| Failure::PlaybackCommand)?;
                                dirty=true;
                            }
                        }
                    }
                }
                _ = sleep_until(next_tick), if audio.is_none() && !paused => {
                    let seconds = 1 + next_tick.elapsed().as_secs();
                    next_tick += Duration::from_secs(seconds);
                    app.player.advance(seconds.min(u32::MAX as u64) as u32);
                    app.after_end();
                    dirty = true;
                }
                _ = sleep_until(hint.unwrap_or(start)), if hint.is_some() => {
                    dirty = app.on_time(start.elapsed().as_millis() as u64);
                }
                (result, manual) = settings.next() => {
                    let show_notice = manual || result.is_err();
                    app.reconfigure(result);
                    if let Some(session)=&audio && before!=app.player.intent() {
                        session.submit(app.player.intent()).map_err(|_| Failure::PlaybackCommand)?;
                    }
                    if !show_notice {
                        app.notice.clear();
                    }
                    dirty = true;
                }
                event = events.next() => {
                    let _event = timings.event.start();
                    let ms = start.elapsed().as_millis() as u64;
                    match event.transpose().map_err(|_| Failure::Input)? {
                        None => {
                            crate::diagnostics::log::warn("terminal", "input_closed");
                            return Ok(0);
                        },
                        Some(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                            if let KeyCode::Media(media)=key.code {
                                if key.kind != KeyEventKind::Press { continue; }
                                desktop::media(&mut app.player,media);
                                if before == app.player.intent() { continue; }
                            } else {
                                let previous = app.player.effects.meter;
                                app.input(key, ms);
                                if previous != app.player.effects.meter {
                                    settings.save_meter(&mut app).await;
                                }
                            }
                        }
                        Some(Event::Mouse(mouse)) if crate::terminal::frame::mouse(
                            &mut screen, Some(&mut guard), &mut app, mono, &mut hits, mouse, ms,
                        )? => settings.save_pins(&mut app).await,
                        Some(Event::Paste(text)) => {
                            app.paste(&text);
                            dirty = true;
                            continue;
                        }
                        Some(Event::Resize(w, h)) => {
                            dirty = (w, h) != (app.width, app.height);
                            continue;
                        }
                        _ => continue,
                    }
                    if app.quit {
                        return Ok(0);
                    }
                    if std::mem::take(&mut app.reload) {
                        app.notice = "Reloading settings".into();
                        settings.request();
                    }
                    // A bounded in-memory page needs no task or I/O.
                    app.resolve_pending();
                    if let Some(session) = audio.as_ref() && before != app.player.intent() {
                        session.submit(app.player.intent()).map_err(|_| Failure::PlaybackCommand)?;
                    }
                    if paused && !app.player.paused {
                        next_tick = Instant::now() + Duration::from_secs(1);
                    }
                    dirty = true;
                }
            }
        }
    }.await;
    drop(screen);
    drop(guard);
    let save = store
        .zip(app.library.as_ref())
        .map(|(s, lib)| s.save(&lib.snapshot(&app.player)));
    if let Some(session) = audio {
        session
            .shutdown()
            .await
            .map_err(|_| Failure::PlaybackTask)?;
    }
    #[cfg(debug_assertions)]
    if matches!(result, Ok(0))
        && !FAILED.load(Ordering::SeqCst)
        && let Some(trace) = trace
        && trace.finish().is_err()
    {
        let _ = writeln!(io::stderr().lock(), "vibes: cannot save demo trace");
    }
    timings.finish();
    save.transpose().map_err(|_| Failure::Library)?;
    result
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::process::Command;

    // Run the failing case in a disposable process. The application has no
    // panic trigger, and the test runner never owns the child's terminal.
    #[test]
    fn panic_restores_terminal() {
        if let Some(mode) = std::env::var_os("VIBES_TEST_CHILD") {
            crate::diagnostics::log::configure(Default::default());
            crate::diagnostics::log::frame(120, 35);
            install_panic_hook("unexpected failure");
            let mut guard = Guard::enter().unwrap();
            guard.capture(true).unwrap();
            let mut app = App::default();
            app.config.ui.theme = vibes::config::Theme::Rose;
            let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(
                0, 0, app.width, app.height,
            ));
            guard
                .surfaces(ui::render_into(
                    &mut buf,
                    &app,
                    false,
                    &mut HitMap::default(),
                ))
                .unwrap();
            if mode == "worker" {
                let worker = std::thread::spawn(|| panic!("private canary"));
                assert!(worker.join().is_err());
                assert!(begin_frame().is_err());
                assert!(guard.capture(true).is_err());
                return;
            }
            let _frame = begin_frame().unwrap();
            panic!("private canary");
        }
        let status = Command::new("python3")
            .args(["-B", "tools/check_panic.py"])
            .arg(std::env::current_exe().unwrap())
            .status()
            .unwrap();
        assert!(status.success());
    }
}
