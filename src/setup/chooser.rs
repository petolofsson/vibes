use crate::{audio, local, terminal, youtube};
use crossterm::event::{Event, EventStream, KeyEventKind, MouseButton, MouseEventKind};
use futures_util::StreamExt;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::io::{self, stdout};
use tokio::signal::unix::{SignalKind, signal};
use vibes::{
    actions::Action::*,
    app::mouse::Feedback,
    config::{Config, files::music::MusicSource},
    ui::welcome::{SOURCES, Welcome},
};

pub enum Start {
    YouTube,
    Local(Box<local::Selection>),
    Demo,
    Exit(u8),
}

fn prepare(source: MusicSource) -> Result<Start, [&'static str; 2]> {
    match source {
        MusicSource::Demo => Ok(Start::Demo),
        MusicSource::YouTube if !youtube::registered() => Err([
            "YouTube needs a client file.",
            "Run vibes login --check for help.",
        ]),
        MusicSource::YouTube if !youtube::audio_available() => Err([
            "In-app audio needs mpv and yt-dlp.",
            "vibes --youtube --browser-player",
        ]),
        MusicSource::YouTube => Ok(Start::YouTube),
        MusicSource::Local if !audio::available() => Err([
            "Local music needs mpv on Linux.",
            "Run vibes setup --check for help.",
        ]),
        MusicSource::Local => {
            let (store, state) = local::open_library(&[]).map_err(|error| {
                if error.kind() == io::ErrorKind::InvalidInput {
                    ["Add your first song with", "vibes play --library <file>"]
                } else {
                    [
                        "Cannot open the local library.",
                        "Check permissions and open players.",
                    ]
                }
            })?;
            Ok(Start::Local(Box::new(local::Selection {
                files: audio::Files {
                    paths: state.paths.clone(),
                    fixture: false,
                    silent: false,
                },
                library: Some((store, state)),
                album: false,
                lyrics: None,
            })))
        }
    }
}

pub fn choose(config: &Config, setup: bool, remember: bool) -> io::Result<Start> {
    let saved = if remember {
        MusicSource::last()
    } else {
        Ok(None)
    };
    let mut welcome = Welcome {
        selected: 0,
        pointer: Feedback::Idle,
        message: None,
        remember,
    };
    match saved {
        Ok(Some(source)) => {
            welcome.selected = SOURCES
                .iter()
                .position(|&s| s == source)
                .unwrap_or_default();
            if !setup {
                match prepare(source) {
                    Ok(start) => return Ok(start),
                    Err(message) => welcome.message = Some(message),
                }
            }
        }
        Err(_) => {
            welcome.message = Some([
                "Cannot read the saved source.",
                "Check last-source permissions.",
            ])
        }
        Ok(None) => (),
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(pick(config, welcome))
}

async fn pick(config: &Config, mut welcome: Welcome) -> io::Result<Start> {
    let mut term = signal(SignalKind::terminate())?;
    let mut hup = signal(SignalKind::hangup())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut guard = terminal::Guard::enter()?;
    guard.capture(config.ui.mouse)?;
    let mut screen = Terminal::new(CrosstermBackend::new(stdout()))?;
    let mut events = EventStream::new();
    let mono = std::env::var_os("NO_COLOR").is_some();
    let mut rows = None;
    let mut dirty = true;
    let mut prefix = None;
    loop {
        if dirty {
            let _frame = terminal::begin_frame()?;
            screen.draw(|frame| rows = welcome.draw(frame.buffer_mut(), config, mono))?;
            dirty = false;
        }
        let event = tokio::select! {
            _ = term.recv() => return Ok(Start::Exit(143)),
            _ = hup.recv() => return Ok(Start::Exit(129)),
            _ = interrupt.recv() => return Ok(Start::Exit(130)),
            event = events.next() => event.transpose()?,
        };
        let action = match event {
            None => return Ok(Start::Exit(0)),
            Some(Event::Resize(..)) => {
                dirty = true;
                prefix = None;
                welcome.pointer = Feedback::Idle;
                continue;
            }
            Some(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                dirty = welcome.pointer != Feedback::Idle;
                welcome.pointer = Feedback::Idle;
                terminal::prompt_action(&config.keys, key, &mut prefix)
            }
            Some(Event::Mouse(mouse)) if config.ui.mouse => {
                let hit = rows.as_ref().and_then(|rows| {
                    rows.iter()
                        .position(|r| r.contains((mouse.column, mouse.row).into()))
                });
                let previous = welcome.pointer;
                dirty = welcome.pointer.update(mouse.kind, hit);
                match mouse.kind {
                    MouseEventKind::Up(MouseButton::Left)
                        if let Some(i) = hit
                            && previous == Feedback::Pressed(i) =>
                    {
                        welcome.selected = i;
                        Some(Open)
                    }
                    MouseEventKind::ScrollDown => Some(Down),
                    MouseEventKind::ScrollUp => Some(Up),
                    _ => None,
                }
            }
            _ => continue,
        };
        match action {
            Some(Quit | Cancel) => return Ok(Start::Exit(0)),
            _ if rows.is_none() => continue,
            Some(Up | PrevFocus) => {
                welcome.selected = (welcome.selected + SOURCES.len() - 1) % SOURCES.len()
            }
            Some(Down | Focus) => welcome.selected = (welcome.selected + 1) % SOURCES.len(),
            Some(First) => welcome.selected = 0,
            Some(Last) => welcome.selected = SOURCES.len() - 1,
            Some(Open) => match prepare(SOURCES[welcome.selected]) {
                Ok(start) => return Ok(start),
                Err(message) => {
                    welcome.message = Some(message);
                    dirty = true;
                    continue;
                }
            },
            _ => continue,
        }
        prefix = None;
        welcome.message = None;
        dirty = true;
    }
}
