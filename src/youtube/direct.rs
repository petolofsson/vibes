//! No API session, desktop client or provider metadata in the playback worker.
mod streams;
mod transfer;
use super::{api, external::TrackId};
use crate::audio::{Backend, Media, PipeSeek, startup};
use std::{
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
pub(super) use streams::Streams;
use streams::{Lookup, Shared};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::unix::pipe::Sender,
    process::Command,
    sync::{oneshot, watch},
    task::JoinHandle,
    time::timeout,
};
use transfer::{Error as StreamError, Stream};
use url::Url;
#[cfg(test)]
use vibes::playback::Player;
use vibes::playback::{Intent, Status, Update};
use zeroize::Zeroizing;

const VERSION: &str = "2026.12.06";
const MAX_LINK: usize = 8192;
const MAX_AUDIO: u64 = 128 * 1024 * 1024;
const CANCELLED: &str = "Playback cancelled";
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;
const LIMIT: Duration = Duration::from_secs(12);
// Allow one stalled read, a replacement request and its first read.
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

pub(crate) fn resolver() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    std::iter::once(PathBuf::from("/usr/bin/yt-dlp"))
        .chain(home.map(|h| h.join(".local/share/uv/tools/ytm-player/bin/yt-dlp")))
        .find(|p| trusted(p))
}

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
) -> Result<Url, &'static str> {
    if let Some(url) = links.lock().await.get(id) {
        return Ok(url);
    }
    // Recheck the protected path every time. Reuse a version probe only
    // while the same executable remains in place during this login.
    let installation = tokio::select! {
        biased;
        _ = &mut *cancel => return Err(CANCELLED),
        result = startup(|| {
            let path = resolver().ok_or(io::ErrorKind::NotFound)?;
            let info = path.symlink_metadata()?;
            Ok((path, info.dev(), info.ino(), info.ctime(), info.ctime_nsec()))
        }) => result.map_err(|_| "Resolver unavailable")?,
    };
    if links.lock().await.verified.as_ref() != Some(&installation) {
        let mut check = command(&installation.0);
        check.arg("--version");
        if !output(check, "", cancel)
            .await
            .is_ok_and(|s| s.trim() == VERSION)
        {
            return Err("Need yt-dlp 2026.12.06");
        }
        links.lock().await.verified = Some(installation.clone());
    }
    let mut cmd = command(&installation.0);
    cmd.args([
        "--format",
        "bestaudio[protocol=https][ext=webm]/bestaudio[protocol=https][ext=m4a]",
        "--get-url",
        "--batch-file",
        "-",
    ]);
    let reply = output(cmd, &format!("{}\n", id.link()), cancel)
        .await
        .map_err(|error| match error.kind() {
            io::ErrorKind::TimedOut => "Audio resolver timed out",
            io::ErrorKind::Interrupted => CANCELLED,
            _ => "No anonymous audio available",
        })?;
    let url = media_url(&reply).map_err(|_| "Unsupported stream address")?;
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
) -> Result<Url, &'static str> {
    if let Some(work) = prepared {
        let ready = tokio::select! {
            biased;
            _ = &mut *cancel => return Err(CANCELLED),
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
    Finished,
    Reopen(u64),
}

// These limits span the entire track, including any user-initiated reopens.
#[derive(Default)]
struct Recovery {
    resumed: bool,
    refreshed: bool,
    reopened: Option<u64>,
}

impl Recovery {
    fn refresh(&mut self, error: StreamError) -> Result<(), &'static str> {
        match error {
            StreamError::Retry(_) | StreamError::Refresh(_) if !self.refreshed => {
                self.refreshed = true;
                Ok(())
            }
            StreamError::Retry(reason)
            | StreamError::Refresh(reason)
            | StreamError::Stop(reason) => Err(reason),
        }
    }
}

fn resume_position(intent: Intent, last: Update) -> u32 {
    if last.generation == intent.generation
        && last.seek == intent.seek
        && matches!(last.status, Status::Playing | Status::Paused)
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
        events.send_if_modified(|o| {
            if *o == status {
                false
            } else {
                *o = status;
                true
            }
        });
        if status.status == Status::Ended {
            return Ok(Playback::Finished);
        }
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
    let (media, writer) =
        Media::pipe(format).map_err(|_| StreamError::Stop("Audio pipe unavailable"))?;
    let result = {
        let audio = async {
            decode(backend, media, duration, commands, events)
                .await
                .map_err(|_| StreamError::Stop("Check audio output or stream"))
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
    // Reuse the decoder only for a clean, requested rewind. An interrupted
    // transfer can leave a control request in flight on the IPC socket.
    if matches!(result, Ok(Playback::Reopen(_)))
        && !matches!(timeout(LIMIT, backend.stop()).await, Ok(Ok(())))
    {
        return Err(StreamError::Stop("Could not stop audio"));
    }
    result
}

async fn play(
    id: TrackId,
    commands: watch::Receiver<Intent>,
    events: watch::Sender<Update>,
    mut cancel: oneshot::Receiver<()>,
    lookup: (Shared, Option<Lookup>),
) -> Result<(), (&'static str, &'static str)> {
    // Pair each failure stage with the fixed user message at its source.
    // Only the stage code is eligible for diagnostics.
    let (links, mut prepared) = lookup;
    let mut commands = commands;
    let mut recovery = Recovery::default();
    loop {
        // Only a committed play starts mpv.
        let mut backend = tokio::select! {
            biased;
            _ = &mut cancel => return Ok(()),
            result = Backend::spawn(false) => result.map_err(|_| ("decoder_start", "Check mpv installation"))?,
        };
        let result = async {
            tokio::select! {
                _ = &mut cancel => return Ok(None),
                result = timeout(LIMIT, backend.init()) => {
                    if !matches!(result, Ok(Ok(()))) {
                        return Err(("decoder_init", "Check mpv installation"));
                    }
                }
            }
            loop {
                let url = match lookup_url(&id, &mut cancel, &links, prepared.take()).await {
                    Ok(url) => url,
                    Err(CANCELLED) => return Ok(None),
                    Err(message) => return Err(("resolution_failed", message)),
                };
                let result = tokio::select! {
                    biased;
                    _ = &mut cancel => return Ok(None),
                    result = async {
                        let stream = timeout(LIMIT, Stream::connect(url)).await
                            .map_err(|_| StreamError::Refresh("Audio connection timed out"))??;
                        play_pipe(
                            &mut backend, stream.format(), stream.duration(), &mut commands, &events,
                            async |writer| stream.feed(writer, &mut recovery.resumed).await,
                        ).await
                    } => result,
                };
                match result {
                    Ok(Playback::Finished) => return Ok(None),
                    Ok(Playback::Reopen(seek)) => {
                        // Earlier packets were discarded. Reopen once per user seek.
                        if recovery.reopened.replace(seek) == Some(seek) {
                            return Err(("seek_failed", "Audio position unavailable"));
                        }
                    }
                    Err(error) => return Ok(Some(error)),
                }
            }
        }
        .await;
        // Drop the pipe and reap the old player before resolving again. This
        // also discards any outstanding IPC reply from a cancelled seek.
        backend
            .close()
            .await
            .map_err(|_| ("decoder_close", "Player stopped"))?;
        let Some(error) = result? else { return Ok(()) };
        links.lock().await.invalidate(&id);
        let code = match error {
            StreamError::Retry(_) => "retries_exhausted",
            StreamError::Refresh(_) => "refresh_failed",
            StreamError::Stop(_) => "playback_failed",
        };
        recovery.refresh(error).map_err(|message| (code, message))?;
        crate::diagnostics::log::warn("stream", "retry");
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
    task: JoinHandle<()>,
}

impl Active {
    pub fn start(streams: &mut Streams, id: TrackId, intent: Intent) -> Self {
        let lookup = streams.take(&id);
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
            if let Err((code, message)) = play(id, rx, tx.clone(), cancel, lookup).await {
                crate::diagnostics::log::error("stream", code);
                tx.send_modify(|o| o.status = Status::Failed(message));
            }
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
    pub async fn close(self) -> io::Result<()> {
        let _ = self.stop.send(());
        self.task.await.map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_new_link_per_track_even_after_partial_recovery() {
        let mut recovery = Recovery::default();
        assert_eq!(
            recovery.refresh(StreamError::Stop("rate limited")),
            Err("rate limited")
        );
        recovery.refresh(StreamError::Refresh("expired")).unwrap();
        assert_eq!(recovery.refresh(StreamError::Retry("lost")), Err("lost"));
        assert_eq!(
            recovery.refresh(StreamError::Refresh("expired")),
            Err("expired")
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
        let mut cmd = command(&resolver().unwrap());
        cmd.arg("--version");
        let (_tx, mut cancel) = oneshot::channel();
        assert!(output(cmd, "", &mut cancel).await.unwrap().trim() == VERSION);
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
    fn tone(container: &str, codec: &str, seconds: &str) -> Vec<u8> {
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
                    Err(StreamError::Refresh("expired"))
                },
            );
            let failure = timeout(Duration::from_secs(8), fail).await;
            backend.close().await.unwrap();
            assert_eq!(failure.unwrap(), Err(StreamError::Refresh("expired")));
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
                                .map_err(|_| StreamError::Stop("fixture pipe"))?;
                            if reopens == 0 {
                                stalled.notify_one();
                                resume.notified().await;
                            }
                            writer
                                .write_all(tail)
                                .await
                                .map_err(|_| StreamError::Stop("fixture pipe"))
                        },
                    )
                    .await;
                    match result.unwrap() {
                        Playback::Finished => break,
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
            result.unwrap();
            assert_eq!(reopens, 1, "{format}");
            assert_eq!(rx.borrow().status, Status::Ended);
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
            result.unwrap().unwrap();
            write.await.unwrap().unwrap();
            assert_eq!(rx.borrow().status, Status::Ended);
        }
    }
}
