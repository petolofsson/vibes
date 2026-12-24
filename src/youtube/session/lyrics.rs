//! Share a single cancellable lookup between the pane and both preload targets.
use super::info::{Info, Recent};
use crate::youtube::{catalog, library::Library};
use futures_util::future::LocalBoxFuture;
use std::time::Duration;
use tokio::time::Instant;
use vibes::{app::App, lyrics::Sheet};

type Lookup = Result<Option<Sheet>, &'static str>;

#[derive(Default)]
pub(super) struct Lyrics {
    visible: Option<u16>,
    track: Option<u16>,
    read: Option<LocalBoxFuture<'static, Lookup>>,
    cache: Recent<Option<Sheet>>,
    failed: Recent<Instant>,
}

impl Lyrics {
    pub fn sync(&mut self, app: &mut App, library: &Library, permitted: bool, info: &Info) {
        let visible = app
            .lyrics_target()
            .filter(|_| permitted && app.sheet().is_none());
        let key = |id| library.track(id)?.track.as_ref();
        let mut target = None;
        if self.visible != visible {
            self.visible = visible;
            app.set_lyric_status(None);
            if let Some(id) = visible
                && let Some(key) = key(id)
            {
                if let Some(sheet) = self.cache.get(key) {
                    Self::display(app, sheet.clone());
                } else {
                    app.set_lyric_status(Some("Loading lyrics..."));
                    target = Some(id);
                }
            }
        } else if self.read.is_some() && self.track == visible {
            target = visible;
        }
        if permitted && target.is_none() {
            let current = info.lyrics.filter(|_| app.sheet().is_none());
            target = current.into_iter().chain(info.next).find(|&id| {
                Some(id) != visible
                    && key(id).is_some_and(|k| {
                        self.cache.get(k).is_none()
                            && self
                                .failed
                                .get(k)
                                .is_none_or(|t| t.elapsed() >= Duration::from_secs(300))
                    })
            });
        }
        if self.track == target && self.read.is_some() {
            return;
        }
        self.track = target;
        self.read = None;
        if let Some(key) = target.and_then(key).cloned() {
            self.read = Some(Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                catalog::lyrics(&key).await
            }));
        }
    }

    pub async fn next(&mut self) -> Lookup {
        match &mut self.read {
            Some(read) => read.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, library: &Library, result: Lookup) {
        self.read = None;
        let Some(key) = self.track.and_then(|id| library.track(id)?.track.clone()) else {
            return;
        };
        let show = self.track == app.lyrics_target() && app.sheet().is_none();
        if self.track == self.visible && !show {
            return;
        }
        match result {
            Ok(sheet) => {
                self.cache.insert(key, sheet.clone());
                if show {
                    Self::display(app, sheet);
                }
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
