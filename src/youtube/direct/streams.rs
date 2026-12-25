//! Per-login resolver state and bounded, sequential queue preloads.
use super::{PlayError, Preferred, Stream, TrackId, Url, media_url, resolve, transfer};
use crate::youtube::cache::audio;
use futures_util::{FutureExt, future::BoxFuture};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{Mutex, oneshot, watch},
    time::Instant,
};
use zeroize::Zeroizing;

const INTRO_BUDGET: usize = 8 * 1024 * 1024;
const MAX_INTROS: usize = 64;
// Keep headroom for foreground resolutions without evicting queued intros.
const MAX_LINKS: usize = MAX_INTROS + 8;
const LIFETIME: Duration = Duration::from_secs(15 * 60);
const MARGIN: u64 = 60;
const SPACING: Duration = Duration::from_millis(600);
const SWITCH_GRACE: Duration = Duration::from_millis(15);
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

fn reusable_expiry(url: &Url) -> Option<u64> {
    expiry(url).filter(|deadline| *deadline > now().saturating_add(MARGIN))
}

pub(super) fn expired(url: &Url) -> bool {
    expiry(url).is_some_and(|deadline| deadline <= now())
}

#[derive(Default)]
pub(super) struct Links {
    #[cfg(test)]
    pub(super) fixture: Option<Url>,
    pub(super) saver: bool,
    recent: VecDeque<Link>,
    denied: VecDeque<(TrackId, u16, Instant)>,
    pub(super) worker: Option<super::worker::Resolver>,
    pub(super) verified: Option<Installation>,
    pub(super) cooldown: Option<Instant>,
}

impl Links {
    fn invalidate(&mut self, id: &TrackId) {
        self.recent.retain(|entry| &entry.id != id);
    }

    pub(super) fn reject(&mut self, id: &TrackId, error: transfer::Error) {
        self.invalidate(id);
        self.worker = None;
        if let transfer::Error::Denied(_, Some(tag)) = error {
            self.denied
                .retain(|(track, format, _)| track != id || *format != tag);
            if self.denied.len() == MAX_LINKS {
                self.denied.pop_front();
            }
            self.denied
                .push_back((id.clone(), tag, Instant::now() + COOLDOWN));
        }
    }

    pub(super) fn selector(&self, id: &TrackId, preferred: Preferred) -> String {
        let now = Instant::now();
        // A foreground attempt can exhaust two formats. Prefer other renditions
        // across both containers, including when only one container is offered.
        let filters: String = self
            .denied
            .iter()
            .rev()
            .filter(|(track, _, until)| track == id && *until > now)
            .take(2)
            .map(|(_, tag, _)| format!("[format_id!~='^{tag}(-|$)']"))
            .collect();
        preferred.selector(self.saver, &filters)
    }

    fn purge(&mut self) {
        let minimum = now().saturating_add(MARGIN);
        let at = Instant::now();
        self.denied.retain(|(_, _, until)| *until > at);
        self.recent
            .retain(|entry| entry.until > at && entry.expires > minimum);
    }

    fn matches(&self, id: &TrackId, stream: &Stream) -> bool {
        self.recent.iter().any(|entry| {
            &entry.id == id && entry.address.trim_end_matches('\n') == stream.url().as_str()
        })
    }

    pub(super) fn get(&mut self, id: &TrackId) -> Option<Url> {
        self.purge();
        let entry = self.recent.iter().find(|entry| &entry.id == id)?;
        #[cfg(test)]
        if self.fixture.is_some() {
            return Url::parse(&entry.address).ok();
        }
        media_url(&entry.address).ok()
    }

    pub(super) fn remember(&mut self, id: TrackId, url: &Url, address: Zeroizing<String>) {
        self.invalidate(&id);
        // Unknown lifetimes are usable only for the current foreground request.
        let Some(expires) = reusable_expiry(url) else {
            return;
        };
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

type IntroResult = Result<Stream, (Url, transfer::Error)>;

struct Preload {
    started: bool,
    promote: oneshot::Sender<()>,
    transfer: BoxFuture<'static, Option<IntroResult>>,
}

pub(super) struct Preparation {
    pub opened: bool,
    pub cache: Option<audio::Entry>,
    pub links: Shared,
    pub lookup: Option<Lookup>,
    pub stream: Option<Stream>,
    opening: Option<Preload>,
    pub complete: watch::Sender<bool>,
}

impl Preparation {
    pub(super) async fn intro(&mut self, url: &Url) -> Result<Option<Stream>, transfer::Error> {
        use transfer::Error::{Denied, Refresh, Stop};
        let stream = if let Some(work) = self.opening.take() {
            // Once headers are validated, promote the remaining response
            // immediately. Never spend the preload timeout on a manual skip.
            let _ = work.promote.send(());
            match tokio::time::timeout(SWITCH_GRACE, work.transfer).await {
                Ok(Some(Err((_, limit @ Stop("rate_limited", _))))) => {
                    return Err(limit);
                }
                // The foreground already selected its URL before polling the
                // intro. Refresh a rejected link instead of opening it again.
                // Redirects still need the foreground's own validation.
                Ok(Some(Err((failed, error)))) if &failed == url => match error {
                    Denied(..) | Refresh("link_expired" | "link_gone", ..) => return Err(error),
                    _ => None,
                },
                Ok(Some(Ok(stream))) => Some(stream),
                _ => None,
            }
        } else {
            self.stream.take()
        };
        Ok(stream.filter(|s| s.url() == url))
    }
}

#[derive(Default)]
pub(in crate::youtube) struct Streams {
    pub(in crate::youtube) cache: Option<Arc<audio::Store>>,
    saver: bool,
    links: Shared,
    probe: Option<BoxFuture<'static, Option<Installation>>>,
    target: Option<TrackId>,
    pending: Option<Pending>,
    next_start: Option<Instant>,
    revision: u64,
    complete: Option<watch::Receiver<bool>>,
    preloading: Option<Preload>,
    ready: HashMap<TrackId, Stream>,
}

impl Streams {
    // Only local setup can run before the first selection.
    // Keep ownership here so sign-out cancels it along with the session.
    pub(in crate::youtube) fn warm_resolver(&mut self) {
        let links = self.links.clone();
        self.probe = Some(Box::pin(async move {
            let (_hold, mut cancel) = oneshot::channel();
            let installation = super::resolver::select(None, &mut cancel).await.ok()?;
            super::worker::warm(installation.clone(), &links).await;
            Some(installation)
        }));
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::youtube) fn has_intro(&self, id: &TrackId) -> bool {
        self.ready.contains_key(id)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::youtube) fn use_fixture(&mut self, url: &Url) -> usize {
        self.links.try_lock().expect("idle before playback").fixture = Some(url.clone());
        self.ready.values().map(Stream::prefix_capacity).sum()
    }

    // Drop old prefetch and isolate late replies from the new quality profile.
    pub(in crate::youtube) async fn quality(&mut self, saver: bool) {
        let links = {
            let mut old = self.links.lock().await;
            if old.saver == saver {
                old.purge();
                if old.cooldown.is_some_and(|until| until <= Instant::now()) {
                    old.cooldown = None;
                    if self.pending.is_none() && self.preloading.is_none() {
                        self.target = None;
                    }
                }
                self.ready.retain(|id, stream| old.matches(id, stream));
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
            saver,
            cache: self.cache.take(),
            probe: self.probe.take(),
            complete: self.complete.take(),
            revision: self.revision,
            next_start: self.next_start,
            ..Self::default()
        };
    }

    pub(in crate::youtube) fn sync_queue(&mut self, revision: u64) {
        if self.revision != revision {
            self.clear();
            self.revision = revision;
        }
    }

    pub(in crate::youtube) fn clear(&mut self) {
        self.prepare(None);
        self.ready.clear();
    }

    pub(in crate::youtube) fn prepare(&mut self, target: Option<TrackId>) {
        if self.target == target {
            return;
        }
        self.target = target.clone();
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
                if let Err((code, _)) = result {
                    crate::diagnostics::log::warn("stream_preload", code);
                    links.lock().await.cooldown = Some(Instant::now() + COOLDOWN);
                }
                result.map(Some)
            });
            Pending {
                delay_until: Some(Instant::now() + SPACING),
                lookup,
            }
        });
    }

    fn has_room(&self) -> bool {
        self.ready.len() < MAX_INTROS
            && self
                .ready
                .values()
                .map(Stream::prefix_capacity)
                .sum::<usize>()
                <= INTRO_BUDGET - transfer::MAX_PREFIX as usize
    }

    fn candidate<'a>(
        &mut self,
        next: &TrackId,
        mut queue: impl DoubleEndedIterator<Item = &'a TrackId>,
    ) -> Option<TrackId> {
        let cached = |id| {
            self.cache
                .as_ref()
                .is_some_and(|cache| cache.entry(id, self.saver).position().is_some())
        };
        if !self.ready.contains_key(next) && !cached(next) {
            // A jump outside the prepared window gives its successor priority.
            // Reserve a full range before starting the only in-flight preload.
            while !self.has_room() {
                let evict = queue
                    .rfind(|id| self.ready.contains_key(*id))
                    .or_else(|| self.ready.keys().next())?
                    .clone();
                self.ready.remove(&evict);
            }
            return Some(next.clone());
        }
        if !self.complete.as_ref().is_some_and(|done| *done.borrow()) || !self.has_room() {
            return None;
        }
        queue
            .find(|id| !self.ready.contains_key(*id) && !cached(id))
            .cloned()
    }

    pub(in crate::youtube) fn schedule<'a>(
        &mut self,
        queue: impl IntoIterator<Item = &'a TrackId, IntoIter: DoubleEndedIterator>,
        duration: u32,
        seconds: u32,
        speed: u16,
    ) {
        // Leave headroom under the 15-minute link lifetime, including on
        // slow playback. Re-evaluate on seeks and speed changes.
        let remaining =
            (u64::from(duration.saturating_sub(seconds)) * 100).div_ceil(u64::from(speed.max(1)));
        if remaining > 600 && !self.complete.as_ref().is_some_and(|done| *done.borrow()) {
            self.prepare(None);
            return;
        }
        let mut queue = queue.into_iter();
        let next = queue.next();
        let target = next.and_then(|id| self.candidate(id, queue));
        self.prepare(target);
        // A skip can arrive as soon as playback starts. Give only the
        // immediate successor a head start, pacing actual starts across
        // rapid changes. Its audio must still wait for full transfer.
        if self.target.as_ref() == next
            && (duration != 0 || self.complete.as_ref().is_some_and(|done| *done.borrow()))
            && let Some(work) = &mut self.pending
            && let Some(deadline) = &mut work.delay_until
        {
            let now = Instant::now();
            *deadline = (*deadline).min(self.next_start.unwrap_or(now).max(now));
        }
    }

    pub(in crate::youtube) async fn advance(&mut self) {
        if let Some(probe) = &mut self.probe {
            let installation = probe.await;
            self.probe = None;
            self.links.lock().await.verified = installation;
            return;
        }
        self.advance_with(transfer::preload).await;
    }

    pub(super) async fn advance_with<F>(
        &mut self,
        load_prefix: impl FnOnce(Url, oneshot::Receiver<()>) -> F + Send + 'static,
    ) where
        F: Future<Output = Result<Stream, transfer::Error>> + Send + 'static,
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
                let (Some(work), Some(complete)) = (&mut self.preloading, &mut self.complete)
                else {
                    return std::future::pending().await;
                };
                if !work.started {
                    complete.wait_for(|done| *done).await.ok()?;
                    work.started = true;
                }
                (&mut work.transfer).await
            };
            tokio::select! {
                result = load => {
                    match result {
                        Some(Ok(stream)) => {
                            if let Some(id) = self.target.take() {
                                self.ready.insert(id, stream);
                            }
                        }
                        // A usable link disappeared while we waited for the song.
                        // Let the scheduler resolve it again at its normal pace.
                        None if self.preloading.as_ref().is_some_and(|work| work.started) => {
                            self.target = None;
                        }
                        _ => {}
                    }
                    self.preloading = None;
                }
                () = expire => {
                    let mut links = self.links.lock().await;
                    links.purge();
                    self.ready.retain(|id, stream| links.matches(id, stream));
                    if self.target.as_ref().is_some_and(|id| links.get(id).is_none()) {
                        self.target = None;
                        self.preloading = None;
                    }
                }
            }
            return;
        };
        if let Some(deadline) = work.delay_until {
            if deadline > Instant::now() {
                tokio::time::sleep_until(deadline).await;
            }
            work.delay_until = None;
            self.next_start = Some(Instant::now() + SPACING);
        }
        // A completed lookup is already in Links. A speculative failure
        // never interrupts playback or prevents a foreground attempt.
        let resolved = matches!((&mut work.lookup).await,
            Ok(Some(url)) if reusable_expiry(&url).is_some());
        self.pending = None;
        if resolved
            && let Some(id) = self.target.clone()
            && self.complete.is_some()
        {
            let links = self.links.clone();
            let (promote, foreground) = oneshot::channel();
            let transfer = Box::pin(async move {
                let url = links.lock().await.get(&id)?;
                let stream = load_prefix(url.clone(), foreground).await;
                if let Err(error) = stream {
                    let mut links = links.lock().await;
                    if links.get(&id).as_ref() == Some(&url) {
                        links.reject(&id, error);
                    }
                    links.cooldown = Some(Instant::now() + COOLDOWN);
                }
                Some(stream.map_err(|error| (url, error)))
            });
            self.preloading = Some(Preload {
                started: false,
                promote,
                transfer,
            });
        }
    }

    pub(super) fn take_at_end(&mut self, id: &TrackId) -> Preparation {
        if self.target.as_ref() == Some(id)
            && let Some(work) = self.preloading.take()
            && work.started
        {
            // Poll once. A validated response can move directly to playback.
            // Never delay the foreground request waiting for DNS or headers.
            let _ = work.promote.send(());
            match work.transfer.now_or_never().flatten() {
                Some(Ok(stream)) => {
                    self.ready.insert(id.clone(), stream);
                }
                Some(Err((_, limit @ transfer::Error::Stop("rate_limited", _)))) => {
                    let mut prepared = self.take(id);
                    prepared.lookup = Some(Box::pin(async move { Err(limit.details()) }));
                    return prepared;
                }
                _ => (),
            }
        }
        self.take(id)
    }

    pub(super) fn take(&mut self, id: &TrackId) -> Preparation {
        let (complete, rx) = watch::channel(false);
        let matches = self.target.take().as_ref() == Some(id);
        let opening = self
            .preloading
            .take()
            .filter(|work| matches && work.started);
        self.complete = Some(rx);
        let pending = self
            .pending
            .take()
            // A click during the delay needs only the normal foreground attempt.
            .filter(|work| matches && work.delay_until.is_none())
            .map(|work| work.lookup)
            .or_else(|| {
                // A fast first click takes over the running probe. resolve()
                // still rechecks trust and identity before sending any ID.
                let probe = self.probe.take()?;
                let links = self.links.clone();
                Some(Box::pin(async move {
                    let installation = probe.await;
                    links.lock().await.verified = installation;
                    Ok(None)
                }) as Lookup)
            });
        Preparation {
            opened: false,
            cache: self.cache.as_ref().map(|cache| cache.entry(id, self.saver)),
            links: self.links.clone(),
            lookup: pending,
            stream: self.ready.remove(id),
            opening,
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

    #[tokio::test(start_paused = true)]
    async fn first_selection_shares_only_the_local_probe_across_quality_changes() {
        for click_early in [false, true] {
            let mut streams = Streams::default();
            let (send, receive) = oneshot::channel();
            streams.probe = Some(Box::pin(async { receive.await.ok() }));
            assert!(
                tokio::time::timeout(Duration::from_secs(1), streams.advance())
                    .await
                    .is_err()
            );
            streams.quality(true).await;
            let installation = (PathBuf::from("fixture"), 1, 2, 3, 4);
            send.send(installation.clone()).unwrap();
            if !click_early {
                streams.advance().await;
            }
            let selected = streams.take(&track());
            assert_eq!(selected.lookup.is_some(), click_early);
            if let Some(work) = selected.lookup {
                assert!(work.await.unwrap().is_none());
            }
            assert!(streams.probe.is_none());
            let links = selected.links.lock().await;
            assert_eq!(links.verified.as_ref(), Some(&installation));
            assert!(links.recent.is_empty());
        }
    }

    fn link(expires: &str) -> Url {
        media_url(&format!(
            "https://rr1.example.googlevideo.com/videoplayback?{expires}"
        ))
        .unwrap()
    }

    async fn prepare_queue(count: usize, size: usize) -> (Streams, Vec<TrackId>) {
        let mut streams = Streams::default();
        let current = streams.take(&track());
        current.complete.send_replace(true);
        let queue: Vec<_> = (0..=count)
            .map(|i| TrackId::parse(format!("t{i:010}")).unwrap())
            .collect();
        for (index, id) in queue.iter().take(count).enumerate() {
            let url = link(&format!("expire={}&id={index}", now() + 3600));
            current.links.lock().await.remember(
                id.clone(),
                &url,
                Zeroizing::new(format!("{url}\n")),
            );
            streams.schedule(&queue, 120, 0, 100);
            assert!(streams.target.as_ref() == Some(id));
            streams
                .advance_with(move |requested, _| async move {
                    assert_eq!(requested, url);
                    Ok(Stream::cached_intro(requested, size))
                })
                .await;
            streams.advance().await;
            streams.quality(false).await;
            assert_eq!(streams.ready.len(), index + 1);
        }
        (streams, queue)
    }

    #[tokio::test(start_paused = true)]
    #[ignore = "release timing of repeated player updates, no network or decoder"]
    async fn steady_preload_updates() {
        for (count, size) in [(0, 0), (16, transfer::MAX_PREFIX as usize), (MAX_INTROS, 1)] {
            let (mut streams, queue) = prepare_queue(count, size).await;
            let start = std::time::Instant::now();
            for _ in 0..50_000 {
                streams.quality(false).await;
                streams.schedule(&queue[..count], 180, 5, 100);
                std::hint::black_box(&streams);
            }
            eprintln!(
                "{count} intros: {} ns/update",
                start.elapsed().as_nanos() / 50_000
            );
            assert_eq!(streams.ready.len(), count);
            assert!(streams.target.is_none());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn jumps_reuse_only_the_selected_intro_and_defer_the_rest_until_full() {
        let (mut streams, queue) = prepare_queue(12, 300_000).await;
        streams.schedule([&queue[0], &queue[0], &queue[1]], 180, 0, 100);
        assert!(streams.target.is_none());
        let jumped = streams.take(&queue[9]);
        assert!(jumped.stream.unwrap().url().as_str().ends_with("id=9"));
        assert_eq!(streams.ready.len(), 11);
        streams.schedule(&queue, 180, 0, 100);
        assert!(streams.target.is_none());
        jumped.complete.send_replace(true);
        streams.schedule(&queue, 180, 0, 100);
        assert!(streams.target.as_ref() == Some(&queue[9]));
        assert!(
            streams
                .take_at_end(&queue[0])
                .stream
                .unwrap()
                .url()
                .as_str()
                .ends_with("id=0")
        );
        streams.sync_queue(1);
        assert!(streams.ready.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn reserve_an_entire_range_and_prioritize_the_next_song_after_a_jump() {
        for (count, size) in [(16, transfer::MAX_PREFIX as usize), (MAX_INTROS, 1)] {
            let (mut streams, queue) = prepare_queue(count, size).await;
            streams.schedule(&queue, 180, 0, 100);
            assert!(streams.target.is_none());
            streams.schedule(queue.last().into_iter().chain(&queue[..count]), 180, 0, 100);
            assert!(streams.target.as_ref() == queue.last());
            assert!(streams.ready.contains_key(&queue[0]));
            assert!(!streams.ready.contains_key(&queue[count - 1]));
            assert!(streams.has_room());
            assert_eq!(streams.ready.len(), count - 1);
            streams.clear();
            assert!(streams.ready.is_empty() && streams.pending.is_none());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn expired_or_replaced_links_and_quality_changes_release_intros() {
        let (mut streams, queue) = prepare_queue(3, 300_000).await;
        let new = link(&format!("expire={}&id=changed", now() + 3600));
        streams.links.lock().await.remember(
            queue[1].clone(),
            &new,
            Zeroizing::new(new.to_string()),
        );
        streams.quality(false).await;
        assert_eq!(streams.ready.len(), 2);
        advance(LIFETIME).await;
        streams.advance().await;
        assert!(streams.ready.is_empty());
        let (mut streams, _) = prepare_queue(2, 300_000).await;
        streams.quality(true).await;
        assert!(streams.ready.is_empty());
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
    async fn promoted_lookup_respects_rate_limit() {
        let mut streams = Streams::default();
        let send = pending_lookup(&mut streams).await;
        let prepared = streams.take(&track());
        let limit = ("rate_limited", "Audio rate limited. Try later");
        send.send(Err(limit)).unwrap();
        // A second attempt would succeed locally, without running a helper.
        prepared.links.lock().await.fixture = Some(link("id=2"));
        let (_hold, mut cancel) = oneshot::channel();
        assert_eq!(
            super::super::lookup_url(&track(), &mut cancel, &prepared.links, prepared.lookup).await,
            Err(limit)
        );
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
            .advance_with(move |requested, _| async move {
                assert_eq!(requested, url);
                started.send(()).unwrap();
                wait.await.unwrap();
                Err(transfer::Error::Retry("early_eof", "short"))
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
    async fn failed_preload_drops_the_rejected_link_before_playback() {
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
        current.complete.send_replace(true);
        streams
            .advance_with(move |requested, _| async move {
                assert_eq!(requested, url);
                Err(transfer::Error::Denied(Preferred::M4a, Some(251)))
            })
            .await;
        streams.advance().await;
        let prepared = streams.take(&next);
        assert!(prepared.stream.is_none() && prepared.lookup.is_none());
        let mut links = prepared.links.lock().await;
        assert!(links.cooldown.is_some());
        assert!(links.get(&next).is_none());
        assert!(links.selector(&next, Preferred::Webm).contains("^251(-|$)"));
    }

    #[tokio::test(start_paused = true)]
    async fn expired_lookup_waiting_on_current_audio_can_be_rescheduled() {
        let mut streams = Streams::default();
        let current = streams.take(&track());
        let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
        let url = link(&format!("expire={}", now() + 3600));
        current
            .links
            .lock()
            .await
            .remember(next.clone(), &url, Zeroizing::new(url.to_string()));
        streams.schedule([&next], 120, 1, 100);
        streams
            .advance_with(|_, _| async { panic!("expired intro") })
            .await;
        advance(LIFETIME).await;
        streams.quality(false).await;
        current.complete.send_replace(true);
        streams.advance().await;
        assert!(streams.preloading.is_none());
        streams.schedule([&next], 120, 2, 100);
        assert!(streams.pending.is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn uncacheable_lookup_does_not_repeat_on_each_update() {
        let mut streams = Streams::default();
        let current = streams.take(&track());
        current.complete.send_replace(true);
        pending_lookup(&mut streams)
            .await
            .send(Ok(Some(link("no_expiry=1"))))
            .unwrap();
        streams.advance().await;
        streams.schedule([&track()], 120, 1, 100);
        assert!(streams.pending.is_none() && streams.preloading.is_none());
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
            .advance_with(|_, _| async { panic!("premature media request") })
            .await;
        drop(current);
        streams.advance().await;
        assert!(streams.preloading.is_none());
        assert!(streams.take(&track()).stream.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn near_end_only_expedites_the_immediate_successor() {
        let (mut streams, queue) = prepare_queue(1, 300_000).await;
        streams.schedule(&queue, 120, 119, 100);
        assert!(streams.target.as_ref() == Some(&queue[1]));
        let delay = streams.pending.as_ref().unwrap().delay_until.unwrap();
        assert_eq!(delay - Instant::now(), Duration::from_millis(600));
        advance(SPACING).await;
        streams.schedule(&queue[1..], 120, 119, 100);
        assert_eq!(
            streams.pending.as_ref().unwrap().delay_until,
            Some(Instant::now())
        );
    }

    #[tokio::test(start_paused = true)]
    async fn scheduling_accounts_for_speed_rewinds_and_near_end_seeks() {
        let mut streams = Streams::default();
        streams.schedule(Some(&track()), 1800, 0, 100);
        assert!(streams.pending.is_none());
        streams.schedule(Some(&track()), 1800, 1200, 100);
        assert!(streams.pending.is_some());
        streams.schedule(Some(&track()), 1800, 1200, 50);
        assert!(streams.pending.is_none());
        streams.schedule(Some(&track()), 1800, 1500, 50);
        assert_eq!(
            streams.pending.as_ref().unwrap().delay_until,
            Some(Instant::now())
        );
        streams.schedule(Some(&track()), 1800, 1795, 50);
        assert_eq!(
            streams.pending.as_ref().unwrap().delay_until,
            Some(Instant::now())
        );
        streams.schedule(Some(&track()), 1800, 0, 100);
        assert!(streams.pending.is_none());
        streams.schedule(Some(&track()), 0, 30, 100);
        assert_eq!(
            streams.pending.as_ref().unwrap().delay_until,
            Some(Instant::now() + SPACING)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn missing_headers_get_only_a_short_grace_on_manual_skip() {
        for natural in [true, false] {
            let mut streams = Streams::default();
            let current = streams.take(&track());
            let url = link(&format!("expire={}", now() + 3600));
            current
                .links
                .lock()
                .await
                .remember(track(), &url, Zeroizing::new(url.to_string()));
            streams.prepare(Some(track()));
            current.complete.send_replace(true);
            let (started, running) = oneshot::channel();
            let (hold, wait) = oneshot::channel::<()>();
            streams
                .advance_with(move |_, promote| async move {
                    started.send(()).unwrap();
                    tokio::select! {
                        _ = wait => unreachable!(),
                        _ = promote => std::future::pending().await,
                    }
                })
                .await;
            tokio::select! {
                _ = streams.advance() => panic!("missing headers"),
                result = running => result.unwrap(),
            }
            let start = Instant::now();
            let mut prepared = if natural {
                streams.take_at_end(&track())
            } else {
                streams.take(&track())
            };
            assert!(prepared.intro(&url).await.unwrap().is_none() && hold.is_closed());
            assert_eq!(
                start.elapsed(),
                if natural {
                    Duration::ZERO
                } else {
                    SWITCH_GRACE
                }
            );
            assert_eq!(prepared.links.lock().await.get(&track()), Some(url));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn manual_skip_refreshes_only_the_matching_rejected_link() {
        use transfer::Error::{Denied, Refresh};
        let denied = Denied(Preferred::M4a, Some(251));
        for (failure, replaced, refresh) in [
            (denied, false, true),
            (denied, true, false),
            (Refresh("link_expired", "", Preferred::Webm), false, true),
            (Refresh("link_gone", "", Preferred::M4a), false, true),
            (Refresh("link_moved", "", Preferred::M4a), false, false),
        ] {
            let mut streams = Streams::default();
            let current = streams.take(&track());
            let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
            let url = link(&format!("expire={}&itag=251", now() + 3600));
            current.links.lock().await.remember(
                next.clone(),
                &url,
                Zeroizing::new(url.to_string()),
            );
            current.complete.send_replace(true);
            streams.schedule([&next], 120, 0, 100);
            streams
                .advance_with(move |_, promote| async move {
                    promote.await.unwrap();
                    Err(failure)
                })
                .await;
            assert!(streams.advance().now_or_never().is_none());
            let mut prepared = streams.take(&next);
            if replaced {
                let fresh = link(&format!("expire={}&itag=140", now() + 3600));
                prepared.links.lock().await.remember(
                    next.clone(),
                    &fresh,
                    Zeroizing::new(fresh.to_string()),
                );
                assert!(prepared.intro(&fresh).await.unwrap().is_none());
                assert_eq!(prepared.links.lock().await.get(&next), Some(fresh));
            } else {
                let result = prepared.intro(&url).await;
                if refresh {
                    assert!(matches!(result, Err(error) if error == failure));
                } else {
                    assert!(result.unwrap().is_none());
                }
                assert!(prepared.links.lock().await.get(&next).is_none());
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn promoted_media_request_respects_rate_limit() {
        for natural in [false, true] {
            let mut streams = Streams::default();
            let current = streams.take(&track());
            let url = link(&format!("expire={}", now() + 3600));
            current
                .links
                .lock()
                .await
                .remember(track(), &url, Zeroizing::new(url.to_string()));
            current.complete.send_replace(true);
            streams.prepare(Some(track()));
            let limit = transfer::Error::Stop("rate_limited", "Audio rate limited. Try later");
            streams
                .advance_with(move |_, promote| async move {
                    promote.await.unwrap();
                    Err(limit)
                })
                .await;
            assert!(streams.advance().now_or_never().is_none());
            if natural {
                let prepared = streams.take_at_end(&track());
                assert_eq!(prepared.lookup.unwrap().await, Err(limit.details()));
            } else {
                let mut prepared = streams.take(&track());
                assert!(matches!(prepared.intro(&url).await, Err(error) if error == limit));
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn rapid_skips_pace_background_requests_across_queue_changes() {
        let mut streams = Streams::default();
        let mut starts = Vec::new();
        for index in 0..12 {
            let current = streams.take(&track());
            current.complete.send_replace(true);
            streams.sync_queue(index);
            let next = TrackId::parse(format!("t{index:010}")).unwrap();
            let url = link(&format!("expire={}&id={index}", now() + 3600));
            current.links.lock().await.remember(
                next.clone(),
                &url,
                Zeroizing::new(url.to_string()),
            );
            streams.schedule([&next], 120, 0, 100);
            let scheduled = streams.advance_with(move |requested, _| async move {
                assert_eq!(requested, url);
                Ok(Stream::cached_intro(requested, 100))
            });
            if scheduled.now_or_never().is_some() {
                streams.advance().await;
                assert!(streams.ready.contains_key(&next));
                starts.push(index);
            }
            advance(Duration::from_millis(100)).await;
        }
        assert_eq!(starts, [0, 6]);
    }

    #[tokio::test(start_paused = true)]
    async fn skip_promotes_only_a_started_matching_response() {
        for case in ["matching", "changed_url", "other_track", "not_started"] {
            let mut streams = Streams::default();
            let current = streams.take(&track());
            let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
            let url = link(&format!("expire={}", now() + 3600));
            current.links.lock().await.remember(
                next.clone(),
                &url,
                Zeroizing::new(url.to_string()),
            );
            streams.schedule([&next], 120, 0, 100);
            streams
                .advance_with(|requested, promote| async move {
                    promote.await.unwrap();
                    tokio::time::sleep(Duration::from_millis(2)).await;
                    Ok(Stream::cached_intro(requested, 100))
                })
                .await;
            current.complete.send_replace(true);
            if case != "not_started" {
                assert!(streams.advance().now_or_never().is_none());
            }
            let selected = if case == "other_track" { track() } else { next };
            let mut prepared = streams.take(&selected);
            let url = if case == "changed_url" {
                link("id=replaced")
            } else {
                url
            };
            assert_eq!(
                prepared.intro(&url).await.unwrap().is_some(),
                case == "matching"
            );
            assert!(prepared.intro(&url).await.unwrap().is_none());
        }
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

        streams.prepare(Some(track()));
        streams.advance().await;
        streams.quality(false).await;
        streams.schedule(Some(&track()), 180, 0, 100);
        assert!(streams.pending.is_none());
        advance(COOLDOWN).await;
        streams.quality(false).await;
        streams.schedule(Some(&track()), 180, 0, 100);
        assert!(streams.pending.is_some());
    }
}
