//! Bridge local selection, playback events and the UI-independent decoder.
mod tags;
use crate::audio::{Files, Session};
use std::{io, path::PathBuf, sync::Arc};
use vibes::{
    app::App, config::files::library::Store, library::Library, lyrics::Sheet,
    navigation::LOCAL_START,
};

pub(crate) fn index(
    files: &Selection,
) -> Option<tokio::sync::oneshot::Receiver<Arc<[vibes::navigation::Tags]>>> {
    if files.files.fixture {
        return None;
    }
    let paths = files.files.paths.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let mut entries = Vec::with_capacity(paths.len());
        for path in paths {
            if tx.is_closed() {
                return;
            }
            entries.push(tags::read(&path));
        }
        let _ = tx.send(entries.into());
    });
    Some(rx)
}

pub(crate) fn open_library(files: &[PathBuf]) -> io::Result<(Arc<Store>, Library)> {
    let (store, mut state) = Store::open()?;
    let original_len = state.paths.len();
    for file in files {
        let path = std::path::absolute(file)?;
        if !state.paths.contains(&path) {
            crate::audio::Media::open(&path)?;
            state.paths.push(path);
        }
    }
    if original_len == 0 {
        state.queue = (LOCAL_START..LOCAL_START + state.paths.len() as u16).collect();
    }
    if state.paths.is_empty() || !state.valid() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if original_len != state.paths.len() {
        store.save(&state)?;
    }
    Ok((Arc::new(store), state))
}
pub(crate) struct Selection {
    pub(crate) library: Option<(Arc<Store>, Library)>,
    pub(crate) files: Files,
    pub(crate) album: bool,
    pub(crate) lyrics: Option<Sheet>,
}

impl Selection {
    pub(crate) fn start(self) -> (App, Session) {
        let Self {
            library,
            files,
            album,
            lyrics,
        } = self;
        let names = files
            .paths
            .iter()
            .map(|p| {
                let title = vibes::clean(&p.file_name().unwrap_or_default().to_string_lossy());
                if title.trim().is_empty() {
                    "Untitled".into()
                } else {
                    title
                }
            })
            .collect();
        let mut app = App::local(names, files.silent, files.fixture);
        app.local_album = album;
        if let Some((_, state)) = library {
            app.install_library(state);
        }
        if let Some(sheet) = lyrics {
            app.set_lyrics(sheet);
        }
        let intent = app.player.intent();
        (app, Session::start(files, intent))
    }
}

// Only a confirmed natural end can consume the album radio allowance.
pub(crate) fn apply_update(
    app: &mut App,
    session: &Session,
    update: vibes::playback::Update,
) -> std::io::Result<()> {
    use vibes::playback::UpdateEffect;
    let before = app.player.intent();
    let effect = app.player.apply(update);
    if effect == UpdateEffect::Ended && !before.paused {
        app.after_end();
    }
    if effect == UpdateEffect::Applied
        && app
            .library
            .as_mut()
            .is_some_and(|lib| lib.observe(&app.player))
    {
        app.refresh_library();
    }
    let current = app.player.intent();
    if before.generation != current.generation || before.analyze != current.analyze {
        if effect == UpdateEffect::Ended {
            app.lyric = None;
        }
        session.submit(current)?;
    }
    Ok(())
}
