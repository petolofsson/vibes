//! No API session, desktop client or provider metadata in the playback worker.
mod resolver;
mod streams;
mod transfer;
mod worker;
use super::{api, cache::audio, external::TrackId};
use crate::audio::{Backend, Media, PipeSeek, startup};
use crate::diagnostics::log;
use std::{io, os::unix::fs::MetadataExt, path::Path, process::Stdio, time::Duration};
pub(super) use streams::Streams;
use streams::{Lookup, Preparation, Shared};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::unix::pipe::Sender,
    process::Command,
    sync::{oneshot, watch},
    task::JoinHandle,
    time::timeout,
};
use transfer::{Buffered, Error as StreamError, Stream};
use url::Url;
#[cfg(test)]
use vibes::playback::Player;
use vibes::playback::{Intent, Status, Update};
use zeroize::Zeroizing;

const MAX_LINK: usize = 8192;
const MAX_AUDIO: u64 = 128 * 1024 * 1024;
type PlayError = (&'static str, &'static str);
const CANCELLED: &str = "Playback cancelled";
const CANCELLED_LOOKUP: PlayError = ("cancelled", CANCELLED);
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;
const LIMIT: Duration = Duration::from_secs(12);
// Leave room for a stalled read and a replacement range request.
const PIPE_LIMIT: Duration = Duration::from_secs(36);
const SEEK_LIMIT: Duration = Duration::from_secs(30);

pub(super) fn trusted(path: &Path) -> bool {
    trusted_path(path, false)
}

pub(super) fn trusted_path(path: &Path, directory: bool) -> bool {
    let uid = rustix::process::geteuid().as_raw();
    path.is_absolute()
        && path
            .components()
            .all(|c| !matches!(c, std::path::Component::ParentDir))
        && path.ancestors().all(|p| {
            p.symlink_metadata().is_ok_and(|m| {
                (m.uid() == 0 || m.uid() == uid)
                    && m.mode() & 0o6022 == 0
                    && m.mode() & 0o111 != 0
                    && if p == path && !directory {
                        m.is_file()
                    } else {
                        m.is_dir()
                    }
            })
        })
}

pub(crate) use resolver::available as resolver_available;
pub(super) use resolver::preflight;

fn isolated(path: &Path) -> Command {
    let mut c = Command::new(path);
    c.env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/usr/bin")
        .env("HOME", "/nonexistent")
        .env("PYTHONNOUSERSITE", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .current_dir("/")
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    c
}

const OPTIONS: &[&str] = &[
    "--ignore-config",
    "--no-plugin-dirs",
    "--no-js-runtimes",
    "--no-remote-components",
    "--no-cache-dir",
    "--no-cookies",
    "--no-cookies-from-browser",
    "--no-playlist",
    "--no-warnings",
    "--no-progress",
    "--no-geo-bypass",
    "--no-update",
    "--retries",
    "0",
    "--extractor-retries",
    "0",
    "--socket-timeout",
    "6",
    "--extractor-args",
    "youtube:player_client=default,android",
];

fn command(path: &Path) -> Command {
    let mut c = isolated(path);
    c.args(OPTIONS);
    c
}

async fn output(
    mut cmd: Command,
    input: &str,
    cancel: &mut oneshot::Receiver<()>,
) -> io::Result<Zeroizing<String>> {
    let mut child = tokio::select! {
        biased;
        _ = &mut *cancel => return Err(io::ErrorKind::Interrupted.into()),
        result = startup(move || cmd.spawn()) => result?,
    };
    let result = tokio::select! { biased; _=cancel=>Err(io::ErrorKind::Interrupted.into()), res=timeout(LIMIT, async {
        let mut stdin = child.stdin.take().ok_or(INVALID)?;
        stdin.write_all(input.as_bytes()).await?;
        drop(stdin);
        let mut text = Zeroizing::new(String::new());
        child
            .stdout
            .take()
            .ok_or(INVALID)?
            .take(MAX_LINK as u64 + 1)
            .read_to_string(&mut text)
            .await?;
        if text.len() > MAX_LINK || !child.wait().await?.success() {
            return Err(INVALID.into());
        }
        Ok(text)
    })=>res.unwrap_or(Err(io::ErrorKind::TimedOut.into())) };
    if result.is_err() {
        let _ = child.kill().await;
    }
    result
}

fn media_url(s: &str) -> io::Result<Url> {
    let s = s.strip_suffix('\n').unwrap_or(s);
    if !super::printable(s, MAX_LINK) || !s.starts_with("https://") || s.contains(['\\', '#']) {
        return Err(INVALID.into());
    }
    let url = Url::parse(s).map_err(|_| INVALID)?;
    let host = url.domain().ok_or(INVALID)?;
    if !host.ends_with(".googlevideo.com")
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || !s.starts_with(&format!("https://{host}/videoplayback?"))
        || url.path() != "/videoplayback"
        || url.query().is_none_or(str::is_empty)
    {
        return Err(INVALID.into());
    }
    Ok(url)
}

async fn resolve(
    id: &TrackId,
    cancel: &mut oneshot::Receiver<()>,
    links: &Shared,
) -> Result<Url, PlayError> {
    if let Some(url) = links.lock().await.get(id) {
        return Ok(url);
    }
    resolve_fresh(id, cancel, links, Preferred::Webm).await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Preferred {
    Webm,
    M4a,
}

impl Preferred {
    fn selector(self, saver: bool, filters: &str) -> String {
        let quality = if saver { "worstaudio" } else { "bestaudio" };
        let (first, second) = match self {
            Self::Webm => ("webm", "m4a"),
            Self::M4a => ("m4a", "webm"),
        };
        let combined = if saver { "worst" } else { "best" };
        let choices = |suffix: &str| {
            format!(
                "{quality}[protocol=https][ext={first}]{suffix}/{quality}[protocol=https][ext={second}]{suffix}/{combined}[protocol=https][ext=mp4][acodec!=none][vcodec!=none]{suffix}/{combined}[protocol=https][ext=webm][acodec!=none][vcodec!=none]{suffix}"
            )
        };
        if filters.is_empty() {
            choices("")
        } else {
            // A fresh URL for the same format may work when no other format is available.
            format!("{}/{}", choices(filters), choices(""))
        }
    }

    fn alternate(failed: &Url) -> Self {
        // A MIME hint can only reorder the two fixed selections. Assume
        // the normal WebM preference if the link has no format hint.
        if failed
            .query_pairs()
            .any(|(k, v)| k == "mime" && matches!(v.as_ref(), "audio/mp4" | "video/mp4"))
        {
            Self::Webm
        } else {
            Self::M4a
        }
    }
}

async fn resolve_fresh(
    id: &TrackId,
    cancel: &mut oneshot::Receiver<()>,
    links: &Shared,
    preferred: Preferred,
) -> Result<Url, PlayError> {
    #[cfg(test)]
    {
        let mut links = links.lock().await;
        if let Some(mut url) = links.fixture.clone() {
            url.query_pairs_mut().append_pair("id", id.as_str());
            links.remember(id.clone(), &url, Zeroizing::new(url.to_string()));
            return Ok(url);
        }
    }
    let cached = links.lock().await.verified.clone();
    let installation = resolver::select(cached.as_ref(), cancel)
        .await
        .map_err(|message| match message {
            CANCELLED => CANCELLED_LOOKUP,
            resolver::WRONG_VERSION => ("resolver_version", message),
            _ => ("resolver_unavailable", message),
        })?;

    let selector = {
        let mut links = links.lock().await;
        links.verified = Some(installation.clone());
        links.selector(id, preferred)
    };
    let reply = worker::lookup(links, installation, id, &selector, cancel).await?;
    let now = std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default();
    let url = resolver::ready_url(&reply, now, cancel).await?;
    links
        .lock()
        .await
        .remember(id.clone(), &url, Zeroizing::new(url.to_string()));
    Ok(url)
}

// Fragmented MP4 may report only the duration of fragments buffered so far.
// Keep only a bounded numeric hint from the validated media link.
fn duration_hint(url: &Url) -> u32 {
    let mut values = url.query_pairs().filter(|(key, _)| key == "dur");
    let Some(seconds) = values.next().and_then(|(_, v)| v.parse::<f64>().ok()) else {
        return 0;
    };
    if values.next().is_none() && seconds > 0.0 && seconds <= 86_400.0 {
        seconds.ceil() as u32
    } else {
        0
    }
}

async fn lookup_url(
    id: &TrackId,
    cancel: &mut oneshot::Receiver<()>,
    links: &Shared,
    prepared: Option<Lookup>,
) -> Result<Url, PlayError> {
    if let Some(work) = prepared {
        let ready = tokio::select! {
            biased;
            _ = &mut *cancel => return Err(CANCELLED_LOOKUP),
            // A promoted lookup shares its rate limit with the foreground.
            // Other speculative failures still allow a foreground attempt.
            result = work => match result {
                Err(error @ ("rate_limited", _)) => return Err(error),
                result => result.unwrap_or(None),
            },
        };
        if let Some(url) = ready {
            return Ok(url);
        }
    }
    resolve(id, cancel, links).await
}

#[derive(Debug, PartialEq)]
enum Playback {
    Ended(Update),
    Finished,
    Reopen(u64),
}

#[derive(Default)]
enum Attempt {
    #[default]
    Initial,
    Replacement(StreamError),
    Resume,
}

// All links for the same playback share one transfer retry budget.
#[derive(Default)]
struct Recovery {
    retries: transfer::Retries,
    attempt: Attempt,
    played: bool,
}

impl Recovery {
    fn refresh(&mut self, error: StreamError) -> Result<Preferred, PlayError> {
        use StreamError::Denied;
        let (code, message) = error.details();
        match (&self.attempt, error) {
            (Attempt::Initial, _) => {
                let preferred = match error {
                    StreamError::Retry(..) => Preferred::Webm,
                    StreamError::Refresh(_, _, preferred) | Denied(preferred, _) => preferred,
                    StreamError::Stop(..) => return Err((code, message)),
                };
                self.attempt = Attempt::Replacement(error);
                log::warn("stream_refresh", code);
                Ok(preferred)
            }
            (Attempt::Replacement(Denied(_, first)), Denied(_, second)) => {
                let reason = match (*first, second) {
                    (Some(a), Some(b)) if a == b => "denied_same_format",
                    (Some(_), Some(_)) => "denied_both_formats",
                    _ => code,
                };
                if !self.played {
                    return Err((reason, message));
                }
                // Retry like Play, retaining recent format denials and the current position.
                self.attempt = Attempt::Resume;
                log::warn("stream_refresh", reason);
                Ok(Preferred::Webm)
            }
            (Attempt::Resume, Denied(..)) => Err(("denied_after_resume", message)),
            _ => Err((code, message)),
        }
    }

    async fn wait_for_refresh(
        &mut self,
        error: StreamError,
        events: &watch::Sender<Update>,
        cancel: &mut oneshot::Receiver<()>,
    ) -> Result<Option<Preferred>, PlayError> {
        // Loading can already carry a saved seek. Require decoder progress
        // and remember it when Recovering replaces the playback status.
        let last = *events.borrow();
        self.played |= last.seconds > 0 && matches!(last.status, Status::Playing | Status::Paused);
        let preferred = self.refresh(error)?;
        events.send_modify(|o| o.status = Status::Recovering);
        let delay = if matches!(self.attempt, Attempt::Resume) {
            log::timing("resume");
            2_000
        } else {
            // Opening retries still belong to start/switch/advance. Once the
            // decoder has progressed, time the first 403 recovery separately.
            if self.played && matches!(error, StreamError::Denied(..)) {
                log::timing("recover");
            }
            500
        };
        tokio::select! {
            biased;
            _ = cancel => Ok(None),
            _ = tokio::time::sleep(super::backoff(delay)) => Ok(Some(preferred)),
        }
    }
}

fn resume_position(intent: Intent, last: Update) -> u32 {
    if last.generation == intent.generation
        && last.seek == intent.seek
        && matches!(
            last.status,
            Status::Playing | Status::Paused | Status::Recovering
        )
    {
        last.seconds
    } else {
        intent.seconds
    }
}

async fn decode(
    backend: &mut Backend,
    media: Media,
    duration: u32,
    commands: &mut watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
) -> io::Result<Playback> {
    let initial = *commands.borrow();
    timeout(PIPE_LIMIT, backend.load(media, 0, initial)).await??;
    let mut previous: Option<Intent> = None;
    loop {
        let mut intent = *commands.borrow_and_update();
        if previous.is_none() {
            // Commands only contain the last requested seek. Playback may
            // have progressed since then, or a new seek may still be pending.
            intent.seconds = resume_position(intent, *events.borrow());
        }
        if previous.map_or(intent.seconds != 0, |p| p.seek != intent.seek) {
            let mut deadline = tokio::time::Instant::now() + SEEK_LIMIT;
            loop {
                let step = tokio::time::timeout_at(deadline, backend.seek_pipe(intent)).await??;
                let latest = *commands.borrow_and_update();
                if latest.seek != intent.seek {
                    // The decoder may be partway through the previous jump.
                    // Keep it paused and reposition even for a new target of 0.
                    intent = latest;
                    deadline = tokio::time::Instant::now() + SEEK_LIMIT;
                    continue;
                }
                match step {
                    PipeSeek::Reopen => return Ok(Playback::Reopen(intent.seek)),
                    PipeSeek::Pending => continue,
                    PipeSeek::Reached => {
                        // Seeking held the decoder paused. Apply even a pause or
                        // volume change that arrived during the jump.
                        intent = Intent {
                            seconds: intent.seconds,
                            ..latest
                        };
                        previous = None;
                        break;
                    }
                }
            }
        }
        let positioned = previous.is_none();
        if previous != Some(intent) {
            timeout(LIMIT, backend.control(intent, previous)).await??;
            previous = Some(intent);
        }
        let mut status = backend.update(intent);
        status.duration = status.duration.max(duration);
        // An incomplete HTTP response can also make the decoder report EOF.
        // Only the owner of the transfer can authorize queue advance.
        if status.status == Status::Ended {
            return Ok(Playback::Ended(status));
        }
        if positioned {
            log::timing(if status.status == Status::Paused {
                "paused"
            } else {
                "playing"
            });
        }
        events.send_if_modified(|o| {
            if *o == status {
                false
            } else {
                *o = status;
                true
            }
        });
        tokio::select! {
            cmd=commands.changed()=>if cmd.is_err(){return Ok(Playback::Finished)},
            result=backend.event()=>result?,
            _=tokio::time::sleep(PIPE_LIMIT), if !intent.paused=>return Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

async fn play_pipe(
    backend: &mut Backend,
    format: &'static str,
    duration: u32,
    commands: &mut watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
    write: impl AsyncFnOnce(Sender) -> Result<(), StreamError>,
) -> Result<Playback, StreamError> {
    let (media, writer) = Media::pipe(format)
        .map_err(|_| StreamError::Stop("pipe_setup", "Audio pipe unavailable"))?;
    let result = {
        let audio = async {
            decode(backend, media, duration, commands, events)
                .await
                .map_err(|_| StreamError::Stop("decode_failed", "Check audio output or stream"))
        };
        tokio::pin!(audio);
        tokio::select! {
            sent = write(writer) => match sent {
                Ok(()) => audio.await,
                Err(error) => Err(error),
            },
            result = &mut audio => result,
        }
    };
    // Close the old pipe before replaying the same track on a fresh one.
    if matches!(result, Ok(Playback::Reopen(_)))
        && !matches!(timeout(LIMIT, backend.stop()).await, Ok(Ok(())))
    {
        return Err(StreamError::Stop("decoder_stop", "Could not stop audio"));
    }
    result
}

async fn play_buffered(
    backend: &mut Backend,
    track: &Buffered,
    commands: &mut watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
) -> Result<Playback, StreamError> {
    let mut reopened = None;
    loop {
        let result = play_pipe(
            backend,
            track.format,
            track.duration,
            commands,
            events,
            async |writer| track.feed(writer).await,
        )
        .await?;
        let Playback::Reopen(seek) = result else {
            return Ok(result);
        };
        if reopened.replace(seek) == Some(seek) {
            return Err(StreamError::Stop(
                "seek_failed",
                "Audio position unavailable",
            ));
        }
    }
}

async fn play_stream(
    backend: &mut Backend,
    stream: Stream,
    retries: &mut transfer::Retries,
    commands: &mut watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
    complete: &watch::Sender<bool>,
    cache: Option<audio::Entry>,
) -> Result<(), StreamError> {
    let cache = cache.filter(|_| {
        !stream
            .url()
            .query_pairs()
            .any(|(key, value)| key == "mime" && value.starts_with("video/"))
    });
    let (track, download) = stream.buffer()?;
    let transfer = download.fill(retries, |percent| {
        // Once decoding starts, progress must never overwrite playback state.
        events.send_if_modified(|o| {
            if matches!(o.status, Status::Loading | Status::Buffering(_)) {
                o.status = Status::Buffering(percent);
                true
            } else {
                false
            }
        });
    });
    let audio = play_buffered(backend, &track, commands, events);
    tokio::pin!(audio);
    let result = tokio::select! {
        biased;
        sent = transfer => {
            if sent.is_ok() {
                complete.send_replace(true);
                if let Some(entry) = cache {
                    entry.store(track.format, track.duration, track.bytes.clone());
                }
            }
            // Closing the producer lets mpv drain even a truncated prefix.
            // Report the transfer failure before publishing a natural end.
            let decoded = audio.await;
            sent?;
            decoded?
        }
        decoded = &mut audio => match decoded? {
            Playback::Ended(_) => return Err(StreamError::Retry("early_eof", "Audio transfer ended early")),
            other => other,
        }
    };
    if let Playback::Ended(update) = result {
        events.send_replace(update);
    }
    Ok(())
}

async fn close_decoder(slot: &mut Option<Backend>) -> Result<(), StreamError> {
    if let Some(backend) = slot.take() {
        backend
            .close()
            .await
            .map_err(|_| StreamError::Stop("decoder_close", "Player stopped"))?;
    }
    Ok(())
}

async fn stop_or_retire(slot: &mut Option<Backend>, limit: Duration) -> Result<(), StreamError> {
    if let Some(backend) = slot
        && !matches!(timeout(limit, backend.stop()).await, Ok(Ok(())))
    {
        close_decoder(slot).await?;
    }
    Ok(())
}

async fn ready_decoder(slot: &mut Option<Backend>) -> Result<&mut Backend, StreamError> {
    // At EOF the output can still be draining. A manual switch can also
    // spend seconds resolving a link after the initial stop. Recheck mpv.
    stop_or_retire(slot, LIMIT).await?;
    if let Some(backend) = slot {
        return Ok(backend);
    }
    let backend = Backend::spawn(cfg!(test))
        .await
        .map_err(|_| StreamError::Stop("decoder_start", "Check mpv installation"))?;
    let backend = slot.insert(backend);
    if !matches!(timeout(LIMIT, backend.init()).await, Ok(Ok(()))) {
        return Err(StreamError::Stop("decoder_init", "Check mpv installation"));
    }
    Ok(backend)
}

async fn ready_stream(
    slot: &mut Option<Backend>,
    open: impl Future<Output = Result<Stream, StreamError>>,
) -> Result<(&mut Backend, Stream), StreamError> {
    // A cold request can run while mpv drains or starts.
    tokio::try_join!(ready_decoder(slot), open)
}

async fn play_attempt(
    url: Url,
    prepared: &mut Preparation,
    slot: &mut Option<Backend>,
    retries: &mut transfer::Retries,
    commands: &mut watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
) -> Result<(), StreamError> {
    let open = async {
        match prepared.intro(&url).await? {
            Some(stream) => {
                log::timing("intro_ready");
                Ok(stream)
            }
            None => {
                log::timing("link_ready");
                transfer::open(url, retries).await
            }
        }
    };
    let (backend, stream) = ready_stream(slot, open).await?;
    prepared.opened = true;
    log::timing("decoder_ready");
    play_stream(
        backend,
        stream,
        retries,
        commands,
        events,
        &prepared.complete,
        prepared.cache.clone(),
    )
    .await
}

async fn play(
    id: TrackId,
    mut commands: watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
    mut cancel: oneshot::Receiver<()>,
    prepared: &mut Preparation,
    slot: &mut Option<Backend>,
    closing: Option<Closing>,
) -> Result<(), PlayError> {
    let mut recovery = Recovery::default();
    // Stop the old file while resolving the new link, even when lookup
    // fails or this selection is cancelled. Only pass on a responsive mpv.
    enum Input {
        Saved(audio::Recording),
        Online(Url),
    }
    let initial = async {
        if let Some(entry) = &prepared.cache
            && let Some(recording) = tokio::select! {
                biased;
                _ = &mut cancel => return Err(CANCELLED_LOOKUP),
                data = entry.read() => data,
            }
        {
            return Ok(Input::Saved(recording));
        }
        lookup_url(&id, &mut cancel, &prepared.links, prepared.lookup.take())
            .await
            .map(Input::Online)
    };
    let input = if let Some(worker) = closing {
        // Both costs start at selection and overlap. Log each completion
        // before the join so a slow lookup and a slow stop are distinguishable.
        let stop = async {
            stop_previous(worker)
                .await
                .inspect(|_| log::timing("previous_stopped"))
        };
        let lookup = async { initial.await.inspect(|_| log::timing("lookup_ready")) };
        let (stopped, input) = tokio::join!(stop, lookup);
        *slot = stopped?;
        input
    } else {
        initial.await
    };
    let mut link = match input {
        Ok(Input::Online(url)) => Ok(url),
        Err(error) => Err(error),
        Ok(Input::Saved(recording)) => {
            log::timing("cache_ready");
            let track = Buffered {
                format: recording.format,
                duration: recording.duration,
                bytes: watch::channel(recording.bytes).1,
            };
            prepared.complete.send_replace(true);
            let playback = async {
                let backend = ready_decoder(slot).await?;
                log::timing("decoder_ready");
                play_buffered(backend, &track, &mut commands, events).await
            };
            let result = tokio::select! {
                biased;
                _ = &mut cancel => return Ok(()),
                result = playback => result,
            };
            if let Err(error) = result {
                if let Some(entry) = &prepared.cache {
                    entry.forget();
                }
                return Err(error.details());
            }
            if let Ok(Playback::Ended(update)) = result {
                events.send_replace(update);
            }
            return Ok(());
        }
    };
    loop {
        let error = match link {
            Ok(url) => tokio::select! {
                biased;
                _ = &mut cancel => return Ok(()),
                result = play_attempt(url, prepared, slot, &mut recovery.retries, &mut commands, events) => match result {
                    Ok(()) => return Ok(()),
                    Err(error) => error,
                }
            },
            Err(CANCELLED_LOOKUP) => return Ok(()),
            Err(("resolver_timeout", message)) => {
                StreamError::Refresh("resolver_timeout", message, Preferred::Webm)
            }
            Err(failure) => return Err(failure),
        };
        close_decoder(slot).await.map_err(|e| e.details())?;
        prepared.links.lock().await.reject(&id, error);
        let Some(preferred) = recovery
            .wait_for_refresh(error, events, &mut cancel)
            .await?
        else {
            return Ok(());
        };
        link = resolve_fresh(&id, &mut cancel, &prepared.links, preferred).await;
    }
}

type Worker = JoinHandle<Option<Backend>>;
type Closing = (Worker, oneshot::Sender<()>);

async fn stop_previous((task, done): Closing) -> Result<Option<Backend>, PlayError> {
    let mut slot = task
        .await
        .map_err(|_| ("decoder_close", "Player stopped"))?;
    // A skip can interrupt another IPC command. Discard the child if it
    // replies out of sequence or cannot confirm the stop promptly.
    stop_or_retire(&mut slot, Duration::from_millis(250))
        .await
        .map_err(|e| e.details())?;
    let _ = done.send(());
    Ok(slot)
}

#[derive(Default)]
pub(super) struct Handoff {
    decoder: Option<Backend>,
    closing: Option<Worker>,
}

impl Handoff {
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn decoder_pid(&self) -> Option<u32> {
        self.decoder.as_ref().map(Backend::pid)
    }

    pub fn from_decoder(decoder: Option<Backend>) -> Self {
        Self {
            decoder,
            closing: None,
        }
    }
}

async fn close_task(task: Worker) -> io::Result<()> {
    if let Some(backend) = task.await.map_err(io::Error::other)? {
        backend.close().await?;
    }
    Ok(())
}

pub(super) struct Active {
    unavailable: oneshot::Receiver<()>,
    commands: watch::Sender<Intent>,
    events: watch::Receiver<Update>,
    held: Option<Update>,
    stop: oneshot::Sender<()>,
    task: Worker,
    retiring: Option<oneshot::Receiver<()>>,
}

impl Active {
    pub fn start(streams: &mut Streams, id: TrackId, intent: Intent, handoff: Handoff) -> Self {
        let lookup = if handoff.decoder.is_some() {
            streams.take_at_end(&id)
        } else {
            streams.take(&id)
        };
        Self::start_prepared(id, intent, handoff, lookup)
    }

    fn start_prepared(id: TrackId, intent: Intent, handoff: Handoff, lookup: Preparation) -> Self {
        log::timing(if handoff.closing.is_some() {
            "switch"
        } else if handoff.decoder.is_some() {
            "advance"
        } else {
            "start"
        });
        let (commands, rx) = watch::channel(intent);
        let (tx, events) = watch::channel(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Loading,
            seconds: intent.seconds,
            duration: 0,
        });
        let (stop, cancel) = oneshot::channel();
        let mut decoder = handoff.decoder;
        let (closing, retiring) = handoff
            .closing
            .map(|task| {
                let (done, wait) = oneshot::channel();
                ((task, done), wait)
            })
            .unzip();

        let (mark, unavailable) = oneshot::channel();
        let task = tokio::spawn(async move {
            let mut lookup = lookup;
            let result = play(id, rx, &tx, cancel, &mut lookup, &mut decoder, closing).await;
            if result.is_ok()
                && matches!(
                    tx.borrow().status,
                    Status::Ended | Status::Playing | Status::Paused
                )
            {
                return decoder;
            }
            let closed = close_decoder(&mut decoder).await.map_err(|e| e.details());
            if let Err((code, message)) = result.and(closed) {
                crate::diagnostics::log::error("stream", code);
                // No transport, decoder or partial-transfer failure can opt
                // into queue skipping, even if a later refresh is denied.
                if !lookup.opened
                    && intent.seconds == 0
                    && matches!(
                        code,
                        "song_unavailable"
                            | "link_denied"
                            | "denied_same_format"
                            | "denied_both_formats"
                            | "link_gone"
                            | "availability_delay"
                    )
                {
                    let _ = mark.send(());
                }
                tx.send_modify(|o| o.status = Status::Failed(message));
            }
            None
        });
        Self {
            unavailable,
            commands,
            events,
            held: None,
            stop,
            task,
            retiring,
        }
    }

    #[cfg(test)]
    pub(super) fn simulated(intent: Intent, status: Status) -> (Self, watch::Receiver<Intent>) {
        let (active, rx, _) = Self::controlled(intent, status);
        (active, rx)
    }

    #[cfg(test)]
    pub(super) fn controlled(
        intent: Intent,
        status: Status,
    ) -> (Self, watch::Receiver<Intent>, watch::Sender<Update>) {
        let (commands, rx) = watch::channel(intent);
        let (tx, events) = watch::channel(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Loading,
            seconds: intent.seconds,
            duration: 0,
        });
        tx.send_modify(|update| {
            update.status = status;
            update.seconds = 8;
            update.duration = 90;
        });
        let (stop, cancel) = oneshot::channel();
        let control = tx.clone();
        let task = tokio::spawn(async move {
            let _ = cancel.await;
            drop(tx);
            None
        });
        (
            Self {
                unavailable: oneshot::channel().1,
                commands,
                events,
                held: None,
                stop,
                task,
                retiring: None,
            },
            rx,
            control,
        )
    }

    pub(super) fn unavailable(&mut self) -> bool {
        self.unavailable.try_recv().is_ok()
    }

    pub fn send(&self, intent: Intent) {
        if self.commands.borrow().seek != intent.seek {
            log::timing("seek");
        }
        self.commands.send_replace(intent);
    }
    // A replacement screen can outlive the stream. Coalesce progress and
    // retain a terminal result exactly once, including a closed channel.
    pub(super) async fn hold_update(&mut self) {
        if self
            .held
            .is_some_and(|u| matches!(u.status, Status::Ended | Status::Failed(_)))
        {
            return std::future::pending().await;
        }
        self.held = Some(self.receive().await);
    }

    pub async fn update(&mut self) -> Update {
        if let Some(update) = self.held.take() {
            return update;
        }
        self.receive().await
    }

    async fn receive(&mut self) -> Update {
        if self.events.changed().await.is_ok() {
            *self.events.borrow_and_update()
        } else {
            Update {
                status: Status::Failed("Player stopped"),
                ..*self.events.borrow()
            }
        }
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn observer(&self) -> watch::Receiver<Update> {
        self.events.clone()
    }

    #[cfg(test)]
    pub(super) async fn abort_for_test(&self) {
        self.task.abort();
        while !self.task.is_finished() {
            tokio::task::yield_now().await;
        }
    }

    pub async fn replace(self) -> Handoff {
        let _ = self.stop.send(());
        // Bound rapid skips to one retiring worker and one foreground lookup.
        if let Some(wait) = self.retiring {
            let _ = wait.await;
        }
        Handoff {
            decoder: None,
            closing: Some(self.task),
        }
    }

    pub async fn finish(self) -> io::Result<Option<Backend>> {
        if self.events.borrow().status != Status::Ended {
            self.close().await?;
            return Ok(None);
        }
        let _ = self.stop.send(());
        self.task.await.map_err(io::Error::other)
    }

    pub async fn close(self) -> io::Result<()> {
        let _ = self.stop.send(());
        close_task(self.task).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn switch_overlaps_lookup_with_shutdown_and_joins_both_on_cancel() {
        let intent = Player::local(&[1], true).intent();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut streams = Streams::default();
        let mut prepared = streams.take(&id);
        let (started, lookup_started) = oneshot::channel();
        let (dropped, lookup_dropped) = oneshot::channel::<()>();
        prepared.lookup = Some(Box::pin(async move {
            let _guard = dropped;
            started.send(()).unwrap();
            std::future::pending().await
        }));
        let (mut old, _) = Active::simulated(intent, Status::Playing);
        let (release, wait) = oneshot::channel();
        let worker = old.task;
        old.task = tokio::spawn(async move {
            let result = worker.await.unwrap();
            wait.await.unwrap();
            result
        });
        let handoff = old.replace().await;
        let next = Active::start_prepared(id, intent, handoff, prepared);
        lookup_started.await.unwrap();
        let mut close = tokio::spawn(next.close());
        assert!(lookup_dropped.await.is_err());
        assert!(timeout(Duration::from_secs(1), &mut close).await.is_err());
        release.send(()).unwrap();
        close.await.unwrap().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_fast_link_cannot_start_a_second_decoder_during_shutdown() {
        let intent = Player::local(&[1], true).intent();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut prepared = Streams::default().take(&id);
        let (started, lookup_started) = oneshot::channel();
        prepared.lookup = Some(Box::pin(async move {
            started.send(()).unwrap();
            Ok(Some(Url::parse("https://example.invalid/audio").unwrap()))
        }));
        let (release, wait) = oneshot::channel();
        let handoff = Handoff {
            decoder: None,
            closing: Some(tokio::spawn(async move {
                wait.await.unwrap();
                None
            })),
        };
        let mut active = Active::start_prepared(id, intent, handoff, prepared);
        lookup_started.await.unwrap();
        assert!(
            timeout(Duration::from_secs(1), active.update())
                .await
                .is_err()
        );
        let closing = tokio::spawn(active.close());
        tokio::task::yield_now().await;
        release.send(()).unwrap();
        closing.await.unwrap().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn mid_song_double_denial_resumes_once_at_confirmed_progress() {
        let mut player = Player::local(&[1, 2], true);
        let intent = player.intent();
        let (events, _) = watch::channel(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Playing,
            seconds: 45,
            duration: 80,
        });
        let (_stop, mut cancel) = oneshot::channel();
        let mut recovery = Recovery::default();
        let first = StreamError::Denied(Preferred::M4a, Some(251));
        let second = StreamError::Denied(Preferred::Webm, Some(140));
        assert_eq!(
            recovery.wait_for_refresh(first, &events, &mut cancel).await,
            Ok(Some(Preferred::M4a))
        );
        assert_eq!(events.borrow().status, Status::Recovering);
        player.apply(*events.borrow());
        player.toggle();
        let start = tokio::time::Instant::now();
        assert_eq!(
            recovery
                .wait_for_refresh(second, &events, &mut cancel)
                .await,
            Ok(Some(Preferred::Webm))
        );
        assert!(start.elapsed() >= Duration::from_secs(2));
        player.apply(*events.borrow());
        assert!(player.intent().paused);
        assert_eq!(resume_position(intent, *events.borrow()), 45);
        assert_eq!((player.current(), player.queue().len()), (0, 2));
        assert_eq!(
            recovery.wait_for_refresh(first, &events, &mut cancel).await,
            Err(("denied_after_resume", "Audio link denied (403)"))
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_saved_start_position_does_not_count_as_playback_and_resume_is_cancellable() {
        let intent = Player::local(&[1], true).intent();
        let (events, _) = watch::channel(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Loading,
            seconds: 45,
            duration: 80,
        });
        let (stop, mut cancel) = oneshot::channel();
        let denied = StreamError::Denied(Preferred::M4a, Some(251));
        let mut recovery = Recovery::default();
        recovery
            .wait_for_refresh(denied, &events, &mut cancel)
            .await
            .unwrap();
        assert_eq!(
            recovery
                .wait_for_refresh(denied, &events, &mut cancel)
                .await,
            Err(("denied_same_format", "Audio link denied (403)"))
        );

        let mut recovery = Recovery::default();
        recovery
            .wait_for_refresh(denied, &events, &mut cancel)
            .await
            .unwrap();
        events.send_modify(|o| o.status = Status::Paused);
        let interrupt = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            stop.send(()).unwrap();
        };
        let (result, ()) = tokio::join!(
            recovery.wait_for_refresh(denied, &events, &mut cancel),
            interrupt
        );
        assert_eq!(result, Ok(None));
    }

    #[test]
    fn failures_other_than_double_denial_get_at_most_one_new_link() {
        let denied = StreamError::Denied(Preferred::Webm, Some(140));
        let expired = StreamError::Refresh("link_expired", "expired", Preferred::Webm);
        let limited = StreamError::Stop("rate_limited", "rate limited");
        for (first, second) in [(denied, limited), (expired, denied), (denied, expired)] {
            let mut recovery = Recovery {
                played: true,
                ..Default::default()
            };
            recovery.refresh(first).unwrap();
            assert_eq!(recovery.refresh(second), Err(second.details()));
        }
        let mut recovery = Recovery::default();
        assert_eq!(
            recovery.refresh(StreamError::Stop("rate_limited", "rate limited")),
            Err(("rate_limited", "rate limited"))
        );
        recovery
            .refresh(StreamError::Refresh(
                "link_gone",
                "expired",
                Preferred::Webm,
            ))
            .unwrap();
        assert_eq!(
            recovery.refresh(StreamError::Retry("connection_lost", "lost")),
            Err(("connection_lost", "lost"))
        );
        assert_eq!(
            recovery.refresh(StreamError::Refresh(
                "link_gone",
                "expired",
                Preferred::Webm
            )),
            Err(("link_gone", "expired"))
        );
    }

    #[test]
    fn last_confirmed_progress_never_overrides_an_unacknowledged_seek_or_new_track() {
        let mut intent = Player::local(&[1], true).intent();
        intent.seconds = 5;
        let mut last = Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Playing,
            seconds: 45,
            duration: 80,
        };
        assert_eq!(resume_position(intent, last), 45);
        last.status = Status::Paused;
        assert_eq!(resume_position(intent, last), 45);
        last.status = Status::Recovering;
        assert_eq!(resume_position(intent, last), 45);
        last.generation += 1;
        assert_eq!(resume_position(intent, last), 5);
        last.generation = intent.generation;
        intent.seek += 1;
        assert_eq!(resume_position(intent, last), 5);
    }

    #[test]
    fn only_a_single_canonical_media_link() {
        let good = "https://rr1.example.googlevideo.com/videoplayback?id=1";
        assert!(media_url(&format!("{good}\n")).is_ok());
        for value in [
            format!("{good}\n{good}"),
            format!("{good}#x"),
            good.replace("https:", "http:"),
            good.replace("rr1.", "foo@rr1."),
            good.replace("com/", "com:443/"),
            good.replace(".com/", ".com.example/"),
            good.replace("com/", "com/../"),
            good.replace("rr1.example.", ""),
            good.replace("id=1", ""),
        ] {
            assert!(media_url(&value).is_err());
        }
        let cmd = command(Path::new("/usr/bin/yt-dlp"));
        let args: Vec<_> = cmd.as_std().get_args().collect();
        for flag in [
            "--ignore-config",
            "--no-js-runtimes",
            "--no-cookies-from-browser",
            "--no-cookies",
            "--no-plugin-dirs",
            "--no-remote-components",
        ] {
            assert!(args.contains(&std::ffi::OsStr::new(flag)));
        }
    }

    #[tokio::test]
    #[ignore = "requires the reviewed local resolver, offline version check only"]
    async fn resolver_preflight() {
        let (_hold, mut cancel) = oneshot::channel();
        for _ in 0..5 {
            let start = std::time::Instant::now();
            let installation = resolver::select(None, &mut cancel).await.unwrap();
            let probe = start.elapsed();
            let start = std::time::Instant::now();
            let verified = resolver::select(Some(&installation), &mut cancel)
                .await
                .unwrap();
            eprintln!(
                "probe_us={} recheck_us={}",
                probe.as_micros(),
                start.elapsed().as_micros()
            );
            assert_eq!(verified, installation);
        }
    }

    #[test]
    fn only_a_single_bounded_duration_can_extend_the_progress_bar() {
        for (query, expected) in [
            ("id=a&dur=185.1", 186),
            ("dur=185", 185),
            ("dur=1&dur=2", 0),
            ("id=a", 0),
            ("dur=NaN", 0),
            ("dur=inf", 0),
            ("dur=-1", 0),
            ("dur=86401", 0),
        ] {
            let url = media_url(&format!(
                "https://test.googlevideo.com/videoplayback?{query}"
            ))
            .unwrap();
            assert_eq!(duration_hint(&url), expected);
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn tone(container: &str, codec: &str, seconds: &str) -> Vec<u8> {
        let mut gen_cmd = std::process::Command::new("/usr/bin/ffmpeg");
        gen_cmd.args([
            "-nostdin",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=120",
            "-t",
            seconds,
            "-c:a",
            codec,
            "-b:a",
            "160k",
            "-f",
            container,
        ]);
        if container == "mp4" {
            gen_cmd.args([
                "-movflags",
                "frag_keyframe+empty_moov+default_base_moof",
                "-frag_duration",
                "2000000",
            ]);
        } else {
            gen_cmd.args(["-vbr", "off"]);
        }
        let bytes = gen_cmd.arg("pipe:1").output().unwrap();
        assert!(bytes.status.success());
        bytes.stdout
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires host ffmpeg and mpv, generates tones, no network or sound"]
    async fn fresh_stream_restores_elapsed_time_and_honors_pause_during_recovery() {
        for (format, container, codec) in [("matroska", "webm", "libopus"), ("mov", "mp4", "aac")] {
            let bytes = tone(container, codec, "24");
            let mut backend = Backend::spawn(true).await.unwrap();
            backend.init().await.unwrap();
            let intent = Player::local(&[1], true).intent();
            let (tx, mut commands) = watch::channel(intent);
            let (events, mut rx) = watch::channel(backend.update(intent));
            let fail = play_pipe(
                &mut backend,
                format,
                24,
                &mut commands,
                &events,
                async |mut writer| {
                    writer.write_all(&bytes[..bytes.len() / 2]).await.unwrap();
                    rx.wait_for(|u| u.status == Status::Playing && u.seconds >= 1)
                        .await
                        .unwrap();
                    Err(StreamError::Refresh(
                        "link_gone",
                        "expired",
                        Preferred::Webm,
                    ))
                },
            );
            let failure = timeout(Duration::from_secs(8), fail).await;
            backend.close().await.unwrap();
            assert_eq!(
                failure.unwrap(),
                Err(StreamError::Refresh(
                    "link_gone",
                    "expired",
                    Preferred::Webm
                ))
            );
            let position = rx.borrow().seconds;
            assert!(position > intent.seconds);
            // The original command is still at zero. Change pause without seeking.
            tx.send(Intent {
                paused: true,
                ..intent
            })
            .unwrap();
            let mut backend = Backend::spawn(true).await.unwrap();
            backend.init().await.unwrap();
            let restore = play_pipe(
                &mut backend,
                format,
                24,
                &mut commands,
                &events,
                async |mut writer| {
                    writer.write_all(&bytes).await.unwrap();
                    Ok(())
                },
            );
            let check = async {
                let restored = *rx.wait_for(|u| u.status == Status::Paused).await.unwrap();
                assert_eq!(restored.seconds, position, "{format}");
                assert_eq!(restored.seek, intent.seek);
                drop(tx);
            };
            let result = timeout(Duration::from_secs(8), async {
                tokio::join!(restore, check)
            })
            .await;
            backend.close().await.unwrap();
            assert_eq!(result.unwrap().0, Ok(Playback::Finished));
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires host ffmpeg and mpv, generates tones, no network or sound"]
    async fn buffered_rewind_replays_from_memory_and_keeps_pause() {
        for (format, container, codec) in [("matroska", "webm", "libopus"), ("mov", "mp4", "aac")] {
            let track = Buffered {
                format,
                duration: 240,
                bytes: watch::channel(tone(container, codec, "240")).1,
            };
            let mut backend = Backend::spawn(true).await.unwrap();
            backend.init().await.unwrap();
            let intent = Player::local(&[1], true).intent();
            let (tx, mut commands) = watch::channel(intent);
            let (events, mut rx) = watch::channel(Update {
                status: Status::Buffering(100),
                ..backend.update(intent)
            });
            // Simulate pause and a resume position arriving before buffering completes.
            tx.send(Intent {
                seconds: 212,
                paused: true,
                ..intent
            })
            .unwrap();
            let run = play_buffered(&mut backend, &track, &mut commands, &events);
            let rewind = async {
                let initial = *rx.wait_for(|u| u.status == Status::Paused).await.unwrap();
                assert_eq!(initial.seconds, 212);
                let seek = intent.seek + 1;
                tx.send(Intent {
                    seek,
                    seconds: 12,
                    paused: true,
                    ..intent
                })
                .unwrap();
                let ack = *rx.wait_for(|u| u.seek == seek).await.unwrap();
                assert_eq!((ack.status, ack.seconds), (Status::Paused, 12));
                drop(tx);
            };
            let result =
                timeout(Duration::from_secs(12), async { tokio::join!(run, rewind) }).await;
            backend.close().await.unwrap();
            result.unwrap().0.unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires host ffmpeg and mpv, generates tones, no network or sound"]
    async fn anonymous_pipe_seeks_past_the_buffer_and_reopens_for_discarded_audio() {
        for (format, container, codec) in [("matroska", "webm", "libopus"), ("mov", "mp4", "aac")] {
            let bytes = tone(container, codec, "240");
            let mut backend = Backend::spawn(true).await.unwrap();
            backend.init().await.unwrap();
            let mut player = Player::local(&[1], true);
            let intent = player.intent();
            let (tx, mut commands) = watch::channel(intent);
            let (events, mut rx) = watch::channel(backend.update(intent));
            let stalled = tokio::sync::Notify::new();
            let resume = tokio::sync::Notify::new();
            let mut reopens = 0;
            let run = async {
                loop {
                    let result = play_pipe(
                        &mut backend,
                        format,
                        240,
                        &mut commands,
                        &events,
                        async |mut writer| {
                            let (head, tail) = bytes.split_at(bytes.len() / 3);
                            writer
                                .write_all(head)
                                .await
                                .map_err(|_| StreamError::Stop("fixture_pipe", "fixture pipe"))?;
                            if reopens == 0 {
                                stalled.notify_one();
                                resume.notified().await;
                            }
                            writer
                                .write_all(tail)
                                .await
                                .map_err(|_| StreamError::Stop("fixture_pipe", "fixture pipe"))
                        },
                    )
                    .await;
                    match result.unwrap() {
                        Playback::Ended(update) => break update,
                        Playback::Finished => panic!("commands closed before EOF"),
                        Playback::Reopen(_) => {
                            assert_eq!(commands.borrow().seconds, 12, "{format}");
                            reopens += 1;
                            assert_eq!(reopens, 1);
                        }
                    }
                }
            };
            let seek = async {
                let initial = *rx
                    .wait_for(|u| u.status == Status::Playing && u.duration >= 240)
                    .await
                    .unwrap();
                player.apply_single(initial);
                // Change the destination and pause while the first jump is
                // waiting for more bytes. No intermediate position is public.
                player.seek_stream(190);
                tx.send(player.intent()).unwrap();
                stalled.notified().await;
                assert_eq!(rx.borrow().seek, initial.seek);
                for (seconds, paused) in [
                    (154, true),
                    (212, true),
                    (203, false),
                    (12, true),
                    (239, false),
                ] {
                    if player.paused != paused {
                        player.toggle();
                    }
                    player.seek_stream(seconds);
                    let intent = player.intent();
                    tx.send(intent).unwrap();
                    if seconds == 154 {
                        resume.notify_one();
                    }
                    let ack = *rx.wait_for(|u| u.seek == intent.seek).await.unwrap();
                    assert_eq!(ack.seconds, seconds, "{format}");
                    assert_eq!(
                        ack.status,
                        if paused {
                            Status::Paused
                        } else {
                            Status::Playing
                        }
                    );
                    player.apply_single(ack);
                }
            };
            let result = timeout(Duration::from_secs(12), async { tokio::join!(run, seek) }).await;
            backend.close().await.unwrap();
            let (end, ()) = result.unwrap();
            assert_eq!(reopens, 1, "{format}");
            assert_eq!(end.status, Status::Ended);
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires host ffmpeg and mpv, generates silence, no network or sound"]
    async fn anonymous_pipe_decodes_both_audio_formats() {
        for (format, container, codec) in [("matroska", "webm", "libopus"), ("mov", "mp4", "aac")] {
            let mut gen_cmd = std::process::Command::new("/usr/bin/ffmpeg");
            gen_cmd.args([
                "-nostdin",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc",
                "-t",
                "8",
                "-c:a",
                codec,
                "-f",
                container,
            ]);
            if container == "mp4" {
                gen_cmd.args(["-movflags", "frag_keyframe+empty_moov"]);
            }
            let bytes = gen_cmd.arg("pipe:1").output().unwrap();
            assert!(bytes.status.success());
            let mut backend = Backend::spawn(true).await.unwrap();
            backend.init().await.unwrap();
            let (media, mut writer) = Media::pipe(format).unwrap();
            let mut player = Player::local(&[1], true);
            player.effects.meter = vibes::playback::MeterStyle::Spectrum;
            let mut intent = player.intent();
            let (tx, mut commands) = watch::channel(intent);
            let (events, mut rx) = watch::channel(Update {
                levels: None,
                generation: intent.generation,
                seek: 0,
                status: Status::Loading,
                seconds: 0,
                duration: 0,
            });
            let write = tokio::spawn(async move { writer.write_all(&bytes.stdout).await });
            let playback = async {
                let seek = async {
                    player.apply_single(
                        *rx.wait_for(|u| u.status == Status::Playing && u.levels.is_some())
                            .await
                            .unwrap(),
                    );
                    for seconds in [5, 0, 7] {
                        player.seek_stream(seconds);
                        intent = player.intent();
                        tx.send(intent).unwrap();
                        let ack = rx
                            .wait_for(|u| u.seek == intent.seek && u.seconds.abs_diff(seconds) <= 1)
                            .await
                            .unwrap();
                        assert_eq!(ack.status, Status::Playing);
                        player.apply_single(*ack);
                    }
                };
                let (result, ()) =
                    tokio::join!(decode(&mut backend, media, 0, &mut commands, &events), seek);
                result
            };
            let result = timeout(Duration::from_secs(8), playback).await;
            backend.close().await.unwrap();
            assert!(matches!(result.unwrap().unwrap(), Playback::Ended(_)));
            write.await.unwrap().unwrap();
        }
    }
}
