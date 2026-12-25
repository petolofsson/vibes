//! Share a single cancellable lookup between the pane and both preload targets.
use super::{
    TrackId,
    info::{Info, Recent},
};
use crate::youtube::{catalog, library::Library};
use futures_util::future::LocalBoxFuture;
use std::time::Duration;
use tokio::time::Instant;
use vibes::{app::App, lyrics::Sheet};

type Lookup = Result<Option<Sheet>, &'static str>;

struct Pending {
    recording: TrackId,
    read: LocalBoxFuture<'static, Lookup>,
}

#[derive(Default)]
pub(super) struct Lyrics {
    visible: Option<u16>,
    pending: Option<Pending>,
    cache: Recent<Option<Sheet>>,
    failed: Recent<Instant>,
}

impl Lyrics {
    pub fn sync(&mut self, app: &mut App, library: &Library, permitted: bool, info: &Info) {
        let visible = app
            .lyrics_target()
            .filter(|_| permitted && app.sheet().is_none());
        let key = |id| library.recording(id);
        // A queue, playlist and search can all name the same recording
        // with different row numbers. Only the pane follows the row.
        let active = self.pending.as_ref().map(|p| &p.recording);
        let visible_key = visible.and_then(key);
        let mut target = None;
        if self.visible != visible {
            self.visible = visible;
            app.set_lyric_status(None);
            if let Some(key) = visible_key {
                if let Some(sheet) = self.cache.get(key) {
                    Self::display(app, sheet.clone());
                } else {
                    app.set_lyric_status(Some("Loading lyrics..."));
                    target = Some(key);
                }
            }
        } else if active.is_some() && active == visible_key {
            return;
        }
        if permitted && target.is_none() {
            if active.is_some() && active == info.keep_lyrics.and_then(key) && app.sheet().is_none()
            {
                return;
            }
            let current = info.lyrics.filter(|_| app.sheet().is_none());
            target = current
                .into_iter()
                .chain(info.next)
                .filter_map(key)
                .find(|&k| {
                    Some(k) != visible_key
                        && self.cache.get(k).is_none()
                        && self
                            .failed
                            .get(k)
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(300))
                });
        }
        if active == target {
            return;
        }
        self.pending = target.cloned().map(|key| Pending {
            recording: key.clone(),
            read: Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                catalog::lyrics(&key).await
            }),
        });
    }

    pub async fn next(&mut self) -> Lookup {
        match &mut self.pending {
            Some(pending) => pending.read.as_mut().await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, library: &Library, result: Lookup) {
        let Some(Pending { recording: key, .. }) = self.pending.take() else {
            return;
        };
        let recording = |id| library.recording(id);
        let show = app.lyrics_target().and_then(recording) == Some(&key) && app.sheet().is_none();
        if !show && self.visible.and_then(recording) == Some(&key) {
            return;
        }
        match result {
            Ok(sheet) => {
                if show {
                    Self::display(app, sheet.clone());
                }
                self.cache.insert(key, sheet);
            }
            Err(status) => {
                crate::diagnostics::log::warn("lyrics", "lookup_failed");
                self.failed.insert(key, Instant::now());
                if show {
                    app.set_lyric_status(Some(status));
                }
            }
        }
    }

    fn display(app: &mut App, sheet: Option<Sheet>) {
        match sheet {
            Some(sheet) => app.set_lyrics(sheet),
            None => app.set_lyric_status(Some("No lyrics on YouTube Music")),
        }
    }
}
