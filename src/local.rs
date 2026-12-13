//! Bridge local selection, playback events and the UI-independent decoder.
use crate::audio::{Files, Session};
use vibes::{app::App, lyrics::Sheet};

pub(crate) struct Selection {
    pub(crate) files: Files,
    pub(crate) album: bool,
    pub(crate) lyrics: Option<Sheet>,
}

impl Selection {
    pub(crate) fn start(self) -> (App, Session) {
        let Self {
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
    let current = app.player.intent();
    if before.generation != current.generation {
        if effect == UpdateEffect::Ended {
            app.lyric = None;
        }
        session.submit(current)?;
    }
    Ok(())
}
