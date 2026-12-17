//! Per-login resolver state and one bounded next-song preload.
use super::{PlayError, Stream, TrackId, Url, media_url, resolve, transfer};
use futures_util::future::BoxFuture;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{Mutex, watch},
    time::Instant,
};
use zeroize::Zeroizing;

const MAX_LINKS: usize = 8;
const LIFETIME: Duration = Duration::from_secs(15 * 60);
const MARGIN: u64 = 60;
const COOLDOWN: Duration = Duration::from_secs(300);

pub(super) type Shared = Arc<Mutex<Links>>;
pub(super) type Lookup = BoxFuture<'static, Result<Option<Url>, PlayError>>;
pub(super) type Installation = (PathBuf, u64, u64, i64, i64);

struct Link {
    id: TrackId,
    address: Zeroizing<String>,
    until: Instant,
    expires: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Only an unambiguous deadline can distinguish a stale link from a
// general server denial. Never expose the URL or its timestamp to the log.
fn expiry(url: &Url) -> Option<u64> {
    let mut values = url.query_pairs().filter(|(key, _)| key == "expire");
    let expires = values.next()?.1.parse().ok()?;
    values.next().is_none().then_some(expires)
}

pub(super) fn expired(url: &Url) -> bool {
    expiry(url).is_some_and(|deadline| deadline <= now())
}

#[derive(Default)]
pub(super) struct Links {
    pub(super) saver: bool,
    recent: VecDeque<Link>,
    pub(super) verified: Option<Installation>,
    pub(super) cooldown: Option<Instant>,
}

impl Links {
    pub(super) fn invalidate(&mut self, id: &TrackId) {
        self.recent.retain(|entry| &entry.id != id);
    }

    fn purge(&mut self) {
        let minimum = now().saturating_add(MARGIN);
        let at = Instant::now();
        self.recent
            .retain(|entry| entry.until > at && entry.expires > minimum);
    }

    pub(super) fn get(&mut self, id: &TrackId) -> Option<Url> {
        self.purge();
        let entry = self.recent.iter().find(|entry| &entry.id == id)?;
        media_url(&entry.address).ok()
    }

    pub(super) fn remember(&mut self, id: TrackId, url: &Url, address: Zeroizing<String>) {
        self.invalidate(&id);
        // Unknown lifetimes are usable only for the current foreground request.
        let Some(expires) = expiry(url) else {
            return;
        };
        if expires <= now().saturating_add(MARGIN) {
            return;
        }
        if self.recent.len() == MAX_LINKS {
            self.recent.pop_front();
        }
        self.recent.push_back(Link {
            id,
            address,
            until: Instant::now() + LIFETIME,
            expires,
        });
    }
}

struct Pending {
    delay_until: Option<Instant>,
    lookup: Lookup,
}

pub(super) struct Preparation {
    pub links: Shared,
    pub lookup: Option<Lookup>,
    pub stream: Option<Stream>,
    pub complete: watch::Sender<bool>,
}

#[derive(Default)]
pub(in crate::youtube) struct Streams {
    links: Shared,
    target: Option<TrackId>,
    pending: Option<Pending>,
    revision: u64,
    complete: Option<watch::Receiver<bool>>,
    preloading: Option<BoxFuture<'static, Option<Stream>>>,
    ready: Option<Stream>,
}

impl Streams {
    // Drop old prefetch and isolate late replies from the new quality profile.
    pub(in crate::youtube) async fn quality(&mut self, saver: bool) {
        let links = {
            let old = self.links.lock().await;
            if old.saver == saver {
                return;
            }
            Links {
                saver,
                cooldown: old.cooldown,
                verified: old.verified.clone(),
                ..Links::default()
            }
        };
        *self = Self {
            links: Arc::new(Mutex::new(links)),
            complete: self.complete.take(),
            revision: self.revision,
            ..Self::default()
        };
    }

    pub(in crate::youtube) fn sync_queue(&mut self, revision: u64) {
        if self.revision != revision {
            self.prepare(None);
            self.revision = revision;
        }
    }

    pub(in crate::youtube) fn prepare(&mut self, target: Option<TrackId>) {
        if self.target == target {
            return;
        }
        self.target = target.clone();
        self.ready = None;
        self.preloading = None;
        let links = self.links.clone();
        self.pending = target.map(|id| {
            let lookup: Lookup = Box::pin(async move {
                if links
                    .lock()
                    .await
                    .cooldown
                    .is_some_and(|t| t > Instant::now())
                {
                    return Ok(None);
                }
                // Dropping the future also drops the kill-on-drop child.
                let (_hold, mut cancel) = tokio::sync::oneshot::channel();
                let result = resolve(&id, &mut cancel, &links).await;
                if result.is_err() {
                    links.lock().await.cooldown = Some(Instant::now() + COOLDOWN);
                }
                result.map(Some)
            });
            Pending {
                delay_until: Some(Instant::now() + Duration::from_millis(600)),
                lookup,
            }
        });
    }

    pub(in crate::youtube) async fn advance(&mut self) {
        self.advance_with(transfer::preload).await;
    }

    pub(super) async fn advance_with<F>(
        &mut self,
        load_prefix: impl FnOnce(Url) -> F + Send + 'static,
    ) where
        F: Future<Output = Option<Stream>> + Send + 'static,
    {
        let Some(work) = &mut self.pending else {
            let at = self
                .links
                .lock()
                .await
                .recent
                .front()
                .map(|link| link.until);
            let expire = async {
                match at {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            // Keep the transfer future across UI events. Replacing the target
            // drops that future and its socket without leaving a detached task.
            let load = async {
                match &mut self.preloading {
                    Some(work) => work.await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                result = load => {
                    self.ready = result;
                    self.preloading = None;
                }
                () = expire => {
                    let mut links = self.links.lock().await;
                    links.purge();
                    if self.target.as_ref().is_some_and(|id| links.get(id).is_none()) {
                        self.ready = None;
                        self.preloading = None;
                    }
                }
            }
            return;
        };
        if let Some(deadline) = work.delay_until {
            tokio::time::sleep_until(deadline).await;
            work.delay_until = None;
        }
        // A completed lookup is already in Links. A speculative failure is
        // silent and never prevents an explicit foreground attempt.
        let resolved = matches!((&mut work.lookup).await, Ok(Some(_)));
        self.pending = None;
        if resolved
            && let (Some(id), Some(mut complete)) = (self.target.clone(), self.complete.clone())
        {
            let links = self.links.clone();
            self.preloading = Some(Box::pin(async move {
                complete.wait_for(|done| *done).await.ok()?;
                let url = links.lock().await.get(&id)?;
                let stream = load_prefix(url).await;
                if stream.is_none() {
                    links.lock().await.cooldown = Some(Instant::now() + COOLDOWN);
                }
                stream
            }));
        }
    }

    pub(super) fn take(&mut self, id: &TrackId) -> Preparation {
        let (complete, rx) = watch::channel(false);
        self.complete = Some(rx);
        self.preloading = None;
        let matches = self.target.take().as_ref() == Some(id);
        let pending = self
            .pending
            .take()
            // A click during the delay needs only the normal foreground attempt.
            .filter(|work| matches && work.delay_until.is_none())
            .map(|work| work.lookup);
        Preparation {
            links: self.links.clone(),
            lookup: pending,
            stream: self.ready.take().filter(|_| matches),
            complete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{sync::oneshot, time::advance};

    fn track() -> TrackId {
        TrackId::parse("aZ03x-_9876".into()).unwrap()
    }

    fn link(expires: &str) -> Url {
        media_url(&format!(
            "https://rr1.example.googlevideo.com/videoplayback?{expires}"
        ))
        .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn only_fresh_links_can_bypass_the_resolver() {
        let streams = Streams::default();
        for params in [
            "id=1".into(),
            "expire=bad".into(),
            format!("expire={}", now() + MARGIN),
            format!("expire={}&expire=3", now() + 3600),
        ] {
            let url = link(&params);
            let mut links = streams.links.lock().await;
            links.remember(track(), &url, Zeroizing::new(url.to_string()));
            assert!(links.get(&track()).is_none());
        }
        let url = link(&format!("expire={}", now() + 3600));
        streams
            .links
            .lock()
            .await
            .remember(track(), &url, Zeroizing::new(url.to_string()));
        let (stop, mut cancel) = oneshot::channel();
        drop(stop); // A miss must never start a real helper in this test.
        assert_eq!(
            resolve(&track(), &mut cancel, &streams.links)
                .await
                .unwrap(),
            url
        );
        advance(LIFETIME).await;
        assert!(streams.links.lock().await.get(&track()).is_none());
    }

    async fn pending_lookup(
        streams: &mut Streams,
    ) -> oneshot::Sender<Result<Option<Url>, PlayError>> {
        streams.prepare(Some(track()));
        let (send, receive) = oneshot::channel();
        let (started, running) = oneshot::channel();
        streams.pending.as_mut().unwrap().lookup = Box::pin(async move {
            started.send(()).unwrap();
            receive.await.unwrap()
        });
        tokio::select! {
            _ = streams.advance() => panic!("lookup must wait for reply"),
            result = running => result.unwrap(),
        }
        send
    }

    #[tokio::test(start_paused = true)]
    async fn handoff_uses_the_same_running_lookup_and_drops_stale_work() {
        let mut streams = Streams::default();
        let send = pending_lookup(&mut streams).await;
        streams.prepare(Some(track()));
        let work = streams.take(&track()).lookup;
        let url = link("id=2");
        assert!(send.send(Ok(Some(url.clone()))).is_ok());
        assert_eq!(work.unwrap().await.unwrap(), Some(url));
        assert!(streams.take(&track()).lookup.is_none());
        streams.prepare(Some(track()));
        streams.prepare(None);
        assert!(streams.take(&track()).lookup.is_none());
        streams.prepare(Some(track()));
        let other = TrackId::parse("bZ03x-_9876".into()).unwrap();
        assert!(streams.take(&other).lookup.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn failed_handoff_still_allows_the_foreground_lookup() {
        let mut streams = Streams::default();
        let send = pending_lookup(&mut streams).await;
        let Preparation {
            links,
            lookup: work,
            ..
        } = streams.take(&track());
        // Satisfy the foreground lookup locally, without running a helper.
        let url = link(&format!("expire={}", now() + 3600));
        links
            .lock()
            .await
            .remember(track(), &url, Zeroizing::new(url.to_string()));
        send.send(Err(("resolver_timeout", "Audio resolver timed out")))
            .unwrap();
        let (_stop, mut cancel) = oneshot::channel();
        assert_eq!(
            super::super::lookup_url(&track(), &mut cancel, &links, work).await,
            Ok(url)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn queue_revision_cancels_audio_even_when_the_next_id_is_unchanged() {
        let mut streams = Streams::default();
        let current = streams.take(&track());
        let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
        let url = link(&format!("expire={}", now() + 3600));
        current
            .links
            .lock()
            .await
            .remember(next.clone(), &url, Zeroizing::new(url.to_string()));
        streams.prepare(Some(next.clone()));
        let (started, mut running) = oneshot::channel();
        let (hold, wait) = oneshot::channel::<()>();
        streams
            .advance_with(move |requested| async move {
                assert_eq!(requested, url);
                started.send(()).unwrap();
                wait.await.unwrap();
                None
            })
            .await;
        assert!(
            tokio::time::timeout(Duration::from_secs(2), streams.advance())
                .await
                .is_err()
        );
        assert!(matches!(
            running.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        current.complete.send_replace(true);
        tokio::select! {
            _ = streams.advance() => panic!("transfer must wait for reply"),
            result = running => result.unwrap(),
        }
        streams.sync_queue(0);
        streams.prepare(Some(next.clone()));
        assert!(!hold.is_closed());
        streams.sync_queue(1);
        assert!(hold.is_closed());
        streams.prepare(Some(next.clone()));
        assert!(streams.take(&next).stream.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn failed_current_transfer_never_starts_next_audio() {
        let mut streams = Streams::default();
        let current = streams.take(&track());
        let url = link(&format!("expire={}", now() + 3600));
        current
            .links
            .lock()
            .await
            .remember(track(), &url, Zeroizing::new(url.to_string()));
        streams.prepare(Some(track()));
        streams
            .advance_with(|_| async { panic!("premature media request") })
            .await;
        drop(current);
        streams.advance().await;
        assert!(streams.preloading.is_none());
        assert!(streams.take(&track()).stream.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn early_click_skips_unstarted_preparation() {
        let mut streams = Streams::default();
        streams.prepare(Some(track()));
        assert!(streams.take(&track()).lookup.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn quality_change_discards_old_links_and_keeps_cooldown() {
        let mut streams = Streams::default();
        let old = streams.links.clone();
        let cooldown = Some(Instant::now() + COOLDOWN);
        old.lock().await.cooldown = cooldown;
        streams.prepare(Some(track()));
        streams.quality(false).await;
        assert!(streams.pending.is_some());
        streams.quality(true).await;
        assert!(streams.target.is_none() && streams.pending.is_none());
        let url = link(&format!("expire={}", now() + 3600));
        old.lock()
            .await
            .remember(track(), &url, Zeroizing::new(url.to_string()));
        let mut links = streams.links.lock().await;
        assert!(links.saver && links.get(&track()).is_none());
        assert_eq!(links.cooldown, cooldown);
    }

    #[tokio::test(start_paused = true)]
    async fn cooldown_skips_preparation_but_allows_a_foreground_attempt() {
        let mut streams = Streams::default();
        streams.links.lock().await.cooldown = Some(Instant::now() + COOLDOWN);
        streams.prepare(Some(track()));
        streams.advance().await;
        assert!(streams.take(&track()).lookup.is_none());
        assert!(streams.links.lock().await.recent.is_empty());
    }
}
