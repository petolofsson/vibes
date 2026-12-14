//! At most one reconciliation at a time. A short restart reuses the last
//! successful check. An opened list also gets checked for same-size edits.
use super::{Account, Error, Page, Source, cache, preload::Preload};
use crate::youtube::{
    api::{Job, PlaylistId},
    library::Library,
};
use futures_util::future::LocalBoxFuture;
use std::collections::{HashSet, VecDeque};
use tokio::time::Instant;
use vibes::app::App;

type Work = LocalBoxFuture<'static, Result<Option<Page>, Error>>;

#[derive(Default)]
pub(super) struct Refresh {
    active: Option<(Source, Work)>,
    pending: VecDeque<PlaylistId>,
    checked: HashSet<PlaylistId>,
    stopped: bool,
    pub(super) collection: bool,
    wake: Option<Instant>,
}

impl Refresh {
    pub fn schedule(&mut self, app: &App, library: &Library, account: &impl Account) {
        let Some(cache) = &library.cache else {
            *self = Self::default();
            return;
        };
        if self.stopped {
            return;
        }
        if !self.collection && self.active.is_none() {
            let at = *self
                .wake
                .get_or_insert_with(|| Instant::now() + cache.delay());
            if Instant::now() >= at {
                self.collection = true;
                self.wake = None;
                self.active = Some((
                    Source::Playlists,
                    Box::pin(account.refresh(Job::Collection)),
                ));
                return;
            }
        }
        if let Some(key) = app.music_page().and_then(|p| p.key)
            && let Some(Source::Entries(id)) = library.source(key)
            && !self.checked.contains(id)
            && let Some(saved) = cache.saved(id)
            && cache::now().saturating_sub(saved.checked) >= cache::AUDIT_INTERVAL
            && !self.pending.contains(id)
        {
            self.pending.push_front(id.clone());
        }
        if self.active.is_some() {
            return;
        }
        while let Some(id) = self.pending.pop_front() {
            let Some(saved) = cache.saved(&id) else {
                continue;
            };
            if self.checked.insert(id.clone()) {
                let job = Job::Songs(id.clone(), saved.rows.clone());
                self.active = Some((Source::Entries(id), Box::pin(account.refresh(job))));
                return;
            }
        }
    }

    pub async fn next(&mut self) -> Option<Result<Option<Page>, Error>> {
        if let Some((_, work)) = &mut self.active {
            return Some(work.await);
        }
        if let Some(at) = self.wake {
            tokio::time::sleep_until(at).await;
            return None;
        }
        std::future::pending().await
    }

    pub fn complete(
        &mut self,
        result: Result<Option<Page>, Error>,
        library: &mut Library,
        app: &mut App,
        preload: &mut Preload,
    ) -> Result<(), Error> {
        let (source, _) = self.active.take().ok_or(Error::Response)?;
        let Some(cache) = library.cache.as_mut() else {
            return Ok(());
        };
        match result {
            Err(Error::Expired) => return Err(Error::Expired),
            Err(error) => {
                error.warn();
                self.stopped = true;
                self.wake = None;
                if matches!(error, Error::Busy | Error::Forbidden) {
                    preload.stop()
                }
                app.notice = "Playlist sync paused. Showing cached lists".into();
            }
            Ok(None) => {
                let old = cache.get(&source).ok_or(Error::Response)?;
                cache.record(&source, old);
            }
            Ok(Some(page)) => {
                if source != page.source || page.next.is_some() {
                    return Err(Error::Response);
                }
                if source == Source::Playlists {
                    if cache.get(&source).is_none_or(|old| *old != page.rows) {
                        preload.invalidate();
                    }
                    for row in &page.rows {
                        if let Some(id) = &row.playlist
                            && let Some(saved) = cache.saved(id)
                            && (row.count.is_some_and(|n| n as usize != saved.rows.len())
                                || row.etag != saved.etag)
                            && !self.pending.contains(id)
                        {
                            self.pending.push_back(id.clone());
                        }
                    }
                }
                if library.reconcile(app, page).is_none() {
                    app.notice = "Playlist sync reached the session limit".into();
                }
            }
        }
        Ok(())
    }
}
