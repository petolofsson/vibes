//! Only the visible song may start a lookup. Keep results in this session.
use crate::youtube::{catalog, external::TrackId, library::Library};
use futures_util::future::LocalBoxFuture;
use std::{collections::VecDeque, time::Duration};
use vibes::{app::App, lyrics::Sheet};

type Lookup = Result<Option<Sheet>, &'static str>;

#[derive(Default)]
pub(super) struct Lyrics {
    track: Option<u16>,
    read: Option<LocalBoxFuture<'static, Lookup>>,
    cache: VecDeque<(TrackId, Option<Sheet>)>,
}

impl Lyrics {
    pub fn sync(&mut self, app: &mut App, library: &Library, permitted: bool) {
        let target = app
            .lyrics_target()
            .filter(|_| permitted && app.sheet().is_none());
        if self.track == target {
            return;
        }
        // Dropping a lookup also kills an in-flight catalog process.
        self.track = target;
        self.read = None;
        app.set_lyric_status(None);
        let Some(key) = target.and_then(|id| library.track(id)?.track.clone()) else {
            return;
        };
        if let Some((_, sheet)) = self.cache.iter().find(|(k, _)| k == &key) {
            Self::display(app, sheet.clone());
            return;
        }
        app.set_lyric_status(Some("Loading lyrics..."));
        self.read = Some(Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            catalog::lyrics(&key).await
        }));
    }

    pub async fn next(&mut self) -> Lookup {
        match &mut self.read {
            Some(read) => read.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, library: &Library, result: Lookup) {
        self.read = None;
        if self.track != app.lyrics_target() || app.sheet().is_some() {
            return;
        }
        let Some(key) = self.track.and_then(|id| library.track(id)?.track.clone()) else {
            return;
        };
        match result {
            Ok(sheet) => {
                self.cache.push_front((key, sheet.clone()));
                self.cache.truncate(8);
                Self::display(app, sheet);
            }
            Err(status) => {
                crate::diagnostics::log::warn("lyrics", "lookup_failed");
                app.set_lyric_status(Some(status));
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
