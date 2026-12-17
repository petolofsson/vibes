//! No API session, desktop client or provider metadata in the playback worker.
mod resolver;
mod streams;
mod transfer;
use super::{api, external::TrackId};
use crate::audio::{Backend, Media, PipeSeek, startup};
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

fn command(path: &Path) -> Command {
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
        .stderr(Stdio::null())
        .args([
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
        ]);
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
    let cached = links.lock().await.verified.clone();
    let installation = resolver::select(cached.as_ref(), cancel)
        .await
        .map_err(|message| match message {
            CANCELLED => CANCELLED_LOOKUP,
            resolver::WRONG_VERSION => ("resolver_version", message),
            _ => ("resolver_unavailable", message),
        })?;
    let mut cmd = command(&installation.0);
    links.lock().await.verified = Some(installation);
    cmd.args([
        "--format",
        if links.lock().await.saver {
            "worstaudio[protocol=https][ext=webm]/worstaudio[protocol=https][ext=m4a]"
        } else {
            "bestaudio[protocol=https][ext=webm]/bestaudio[protocol=https][ext=m4a]"
        },
        "--get-url",
        "--batch-file",
        "-",
    ]);
    let reply = output(cmd, &format!("{}\n", id.link()), cancel)
        .await
        .map_err(|error| match error.kind() {
            io::ErrorKind::TimedOut => ("resolver_timeout", "Audio resolver timed out"),
            io::ErrorKind::Interrupted => CANCELLED_LOOKUP,
            _ => ("resolver_lookup", "No anonymous audio available"),
        })?;
    let url = media_url(&reply).map_err(|_| ("invalid_link", "Unsupported stream address"))?;
    links.lock().await.remember(id.clone(), &url, reply);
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
            // A background failure must not consume the foreground attempt.
            result = work => result.unwrap_or(None),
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

// Transfer retries are shared across both link resolutions.
#[derive(Default)]
struct Recovery {
    retries: transfer::Retries,
    refreshed: bool,
}

impl Recovery {
    fn refresh(&mut self, error: StreamError) -> Result<(), PlayError> {
        match error {
            StreamError::Retry(..) | StreamError::Refresh(..) if !self.refreshed => {
                self.refreshed = true;
                Ok(())
            }
            _ => Err(error.details()),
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
) -> Result<(), StreamError> {
    let (track, writer) = stream.buffer()?;
    let transfer = stream.fill(writer, retries, |percent| {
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

async fn ready_decoder(slot: &mut Option<Backend>) -> Result<&mut Backend, StreamError> {
    // At EOF the output can still be draining. Fence the old file's events
    // and check the child is responsive before giving it the new pipe.
    if let Some(backend) = slot
        && !matches!(timeout(LIMIT, backend.stop()).await, Ok(Ok(())))
    {
        close_decoder(slot).await?;
    }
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
        match prepared.stream.take().filter(|s| s.url() == &url) {
            Some(stream) => Ok(stream),
            None => transfer::open(url, retries).await,
        }
    };
    let (backend, stream) = ready_stream(slot, open).await?;
    play_stream(
        backend,
        stream,
        retries,
        commands,
        events,
        &prepared.complete,
    )
    .await
}

async fn play(
    id: TrackId,
    mut commands: watch::Receiver<Intent>,
    events: &watch::Sender<Update>,
    mut cancel: oneshot::Receiver<()>,
    mut prepared: Preparation,
    slot: &mut Option<Backend>,
) -> Result<(), PlayError> {
    let mut recovery = Recovery::default();
    loop {
        let error = match lookup_url(&id, &mut cancel, &prepared.links, prepared.lookup.take())
            .await
        {
            Ok(url) => tokio::select! {
                biased;
                _ = &mut cancel => return Ok(()),
                result = play_attempt(url, &mut prepared, slot, &mut recovery.retries, &mut commands, events) => match result {
                    Ok(()) => return Ok(()),
                    Err(error) => error,
                }
            },
            Err(CANCELLED_LOOKUP) => return Ok(()),
            Err(("resolver_timeout", message)) => StreamError::Refresh("resolver_timeout", message),
            Err(failure) => return Err(failure),
        };
        close_decoder(slot).await.map_err(|e| e.details())?;
        prepared.links.lock().await.invalidate(&id);
        recovery.refresh(error)?;
        crate::diagnostics::log::warn("stream_refresh", error.details().0);
        events.send_modify(|o| o.status = Status::Recovering);
        tokio::select! {
            _ = &mut cancel => return Ok(()),
            _ = tokio::time::sleep(transfer::backoff(500)) => (),
        }
    }
}

pub(super) struct Active {
    commands: watch::Sender<Intent>,
    events: watch::Receiver<Update>,
    held: Option<Update>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<Option<Backend>>,
}

impl Active {
    pub fn start(
        streams: &mut Streams,
        id: TrackId,
        intent: Intent,
        decoder: Option<Backend>,
    ) -> Self {
        let lookup = streams.take(&id);
        Self::start_prepared(id, intent, decoder, lookup)
    }

    fn start_prepared(
        id: TrackId,
        intent: Intent,
        mut decoder: Option<Backend>,
        lookup: Preparation,
    ) -> Self {
        let (commands, rx) = watch::channel(intent);
        let (tx, events) = watch::channel(Update {
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Loading,
            seconds: intent.seconds,
            duration: 0,
        });
        let (stop, cancel) = oneshot::channel();

        let task = tokio::spawn(async move {
            let result = play(id, rx, &tx, cancel, lookup, &mut decoder).await;
            if result.is_ok() && tx.borrow().status == Status::Ended {
                return decoder;
            }
            let closed = close_decoder(&mut decoder).await.map_err(|e| e.details());
            if let Err((code, message)) = result.and(closed) {
                crate::diagnostics::log::error("stream", code);
                tx.send_modify(|o| o.status = Status::Failed(message));
            }
            None
        });
        Self {
            commands,
            events,
            held: None,
            stop,
            task,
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
                commands,
                events,
                held: None,
                stop,
                task,
            },
            rx,
            control,
        )
    }

    pub fn send(&self, intent: Intent) {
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
    #[cfg(test)]
    pub(super) async fn abort_for_test(&self) {
        self.task.abort();
        while !self.task.is_finished() {
            tokio::task::yield_now().await;
        }
    }

    pub async fn finish(self) -> io::Result<Option<Backend>> {
        let _ = self.stop.send(());
        self.task.await.map_err(io::Error::other)
    }

    pub async fn close(self) -> io::Result<()> {
        if let Some(backend) = self.finish().await? {
            backend.close().await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_new_link_per_track_even_after_partial_recovery() {
        let mut recovery = Recovery::default();
        assert_eq!(
            recovery.refresh(StreamError::Stop("rate_limited", "rate limited")),
            Err(("rate_limited", "rate limited"))
        );
        recovery
            .refresh(StreamError::Refresh("link_gone", "expired"))
            .unwrap();
        assert_eq!(
            recovery.refresh(StreamError::Retry("connection_lost", "lost")),
            Err(("connection_lost", "lost"))
        );
        assert_eq!(
            recovery.refresh(StreamError::Refresh("link_gone", "expired")),
            Err(("link_gone", "expired"))
        );
    }

    #[test]
    fn last_confirmed_progress_never_overrides_an_unacknowledged_seek_or_new_track() {
        let mut intent = Player::local(&[1], true).intent();
        intent.seconds = 5;
        let mut last = Update {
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
        preflight().await.unwrap();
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
                    Err(StreamError::Refresh("link_gone", "expired"))
                },
            );
            let failure = timeout(Duration::from_secs(8), fail).await;
            backend.close().await.unwrap();
            assert_eq!(
                failure.unwrap(),
                Err(StreamError::Refresh("link_gone", "expired"))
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
            let mut intent = player.intent();
            let (tx, mut commands) = watch::channel(intent);
            let (events, mut rx) = watch::channel(Update {
                generation: intent.generation,
                seek: 0,
                status: Status::Loading,
                seconds: 0,
                duration: 0,
            });
            let write = tokio::spawn(async move { writer.write_all(&bytes.stdout).await });
            let playback = async {
                let seek = async {
                    player
                        .apply_single(*rx.wait_for(|u| u.status == Status::Playing).await.unwrap());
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
