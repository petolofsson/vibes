//! One private connection per child. A request has exactly one outstanding reply.
use super::source::{self, Media};
use serde_json::{Value, json};
use std::{
    io,
    os::{fd::OwnedFd, unix::net::UnixStream as Socket},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::{Child, Command},
    time::timeout,
};
use vibes::playback::{Intent, Status, Update};

fn target_gain(intent: Intent) -> f64 {
    if intent.muted {
        0.0
    } else {
        intent.volume.gain()
    }
}

const LIMIT: usize = 64 * 1024;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

#[derive(Default)]
struct Frame(Vec<u8>);

impl Frame {
    // Preserve partial input across select! cancellation. read_line has no size limit.
    async fn read(&mut self, stream: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Value> {
        loop {
            let buf = stream.fill_buf().await?;
            if buf.is_empty() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let end = buf.iter().position(|&b| b == b'\n');
            let n = end.unwrap_or(buf.len());
            if self.0.len() + n > LIMIT {
                return Err(INVALID.into());
            }
            self.0.extend_from_slice(&buf[..n]);
            stream.consume(n + usize::from(end.is_some()));
            if end.is_some() {
                let v: Value = serde_json::from_slice(&self.0)?;
                self.0.clear();
                if !v.is_object() {
                    return Err(INVALID.into());
                }
                return Ok(v);
            }
        }
    }
}

#[derive(Default)]
struct Observed {
    entry: Option<u64>,
    started: bool,
    loaded: bool,
    ready: bool,
    ended: bool,
    paused: bool,
    volume: Option<f64>,
    muted: Option<bool>,
    position: f64,
    duration: u32,
}

impl Observed {
    fn seconds(&self, requested: u32) -> u32 {
        // After a paused seek mpv can report a position just short of the
        // target (e.g. 23.854 for 24). Flooring it loses a second per seek.
        // Keep elapsed time and rejected seeks tied to the decoder elsewhere.
        if self.position.round() == f64::from(requested) {
            requested
        } else {
            (self.position + 0.001) as u32
        }
    }

    fn clear_file(&mut self) {
        // Observations span files. mpv only reports changes to these global controls.
        *self = Self {
            paused: self.paused,
            volume: self.volume,
            muted: self.muted,
            ..Self::default()
        };
    }

    fn event(&mut self, v: &Value) -> io::Result<()> {
        let ours = self.entry.is_some() && self.entry == v["playlist_entry_id"].as_u64();
        match v["event"].as_str().ok_or(INVALID)? {
            "start-file" if ours => self.started = true,
            "file-loaded" if self.started => self.loaded = true,
            "playback-restart" if self.loaded => self.ready = true,
            "end-file" if ours => match v["reason"].as_str() {
                Some("eof") => self.ended = true,
                Some("stop") => (),
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            },
            "shutdown" => return Err(io::ErrorKind::BrokenPipe.into()),
            "property-change" if !v["data"].is_null() => {
                let data = &v["data"];
                let number = || {
                    data.as_f64()
                        .filter(|n| (0.0..=u32::MAX as f64).contains(n))
                        .ok_or(INVALID)
                };
                match v["name"].as_str() {
                    Some("time-pos") if self.loaded => self.position = number()?,
                    Some("duration") if self.loaded => self.duration = number()?.ceil() as u32,
                    Some("pause") => self.paused = data.as_bool().ok_or(INVALID)?,
                    Some("volume") => {
                        let volume = number()?;
                        if volume > 100.0 {
                            return Err(INVALID.into());
                        }
                        self.volume = Some(volume);
                    }
                    Some("mute") => self.muted = Some(data.as_bool().ok_or(INVALID)?),
                    _ => (),
                }
            }
            _ => (),
        }
        Ok(())
    }
}

pub enum PipeSeek {
    Reached,
    Pending,
    Reopen,
}

#[derive(Debug, PartialEq)]
enum PipeStep {
    Land(u32),
    Advance(u32),
    Wait,
    Reopen,
}

fn pipe_step(cache: &Value, position: f64, seconds: u32) -> io::Result<PipeStep> {
    let ranges = cache["seekable-ranges"].as_array().ok_or(INVALID)?;
    let target = f64::from(seconds);
    let mut end = None;
    for range in ranges {
        let start = range["start"].as_f64().ok_or(INVALID)?;
        let last = range["end"]
            .as_f64()
            .filter(|v| *v >= start)
            .ok_or(INVALID)?;
        // Opus can start a few milliseconds after zero.
        if start <= target + 0.05 && target <= last {
            return Ok(PipeStep::Land(seconds));
        }
        end = Some(last.max(end.unwrap_or(last)));
    }
    let Some(end) = end else {
        return Ok(PipeStep::Wait);
    };
    if target < end {
        return Ok(PipeStep::Reopen);
    }
    if cache["eof"] == true {
        // The stream's duration hint may include encoder padding.
        return Ok(PipeStep::Land((end.ceil() as u32).saturating_sub(1)));
    }
    // Leave decoder preroll at the edge and avoid tiny steps as packets arrive.
    let next = (end as u32).saturating_sub(1);
    if f64::from(next) >= position + 5.0 || (cache["idle"] == true && f64::from(next) > position) {
        Ok(PipeStep::Advance(next))
    } else {
        Ok(PipeStep::Wait)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Shutdown {
    Exited,
    Forced,
}

// Keep the child owned until wait completes. A failed kill can race a
// normal exit, so it never excuses skipping the wait.
async fn force_and_reap(
    child: &mut Child,
    kill: impl FnOnce(&mut Child) -> io::Result<()>,
) -> io::Result<Shutdown> {
    let signalled = kill(child);
    child
        .wait()
        .await
        .map_err(|_| io::Error::other("decoder wait failed"))?;
    signalled.map_err(|_| io::Error::other("decoder kill failed"))?;
    Ok(Shutdown::Forced)
}

pub struct Backend {
    child: Child,
    stream: BufReader<UnixStream>,
    frame: Frame,
    outbound: Vec<u8>,
    sequence: u64,
    observed: Observed,
    initial_gain: Option<(f64, bool)>,
    tap: super::levels::Tap,
}

impl Backend {
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn pid(&self) -> u32 {
        self.child.id().expect("running test decoder")
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(crate) async fn leave_reply_pending(&mut self) -> io::Result<()> {
        self.send(json!(["get_property", "pause"])).await
    }

    pub async fn spawn(silent: bool) -> io::Result<Self> {
        super::startup(move || Self::start(silent)).await
    }

    fn start(silent: bool) -> io::Result<Self> {
        if !source::available() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (local, remote) = Socket::pair()?;
        local.set_nonblocking(true)?;
        let stream = BufReader::new(UnixStream::from_std(local)?);
        let mut cmd = Command::new(source::MPV);
        cmd.env_clear()
            .env("LC_ALL", "C")
            .current_dir("/")
            .process_group(0)
            .kill_on_drop(true)
            .stdin(Stdio::from(OwnedFd::from(remote)))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "--no-config",
                "--idle=yes",
                "--no-terminal",
                "--input-ipc-client=fd://0",
                "--no-video",
                "--no-ytdl",
                "--no-load-scripts",
                "--no-osc",
                "--no-load-stats-overlay",
                "--no-load-auto-profiles",
                "--no-load-console",
                "--no-load-commands",
                "--no-load-select",
                "--no-load-positioning",
                "--no-load-context-menu",
                "--no-input-terminal",
                "--no-autoload-files",
                "--no-resume-playback",
                "--no-save-position-on-quit",
                "--no-access-references",
                "--no-audio-display",
                "--no-load-unsafe-playlists",
                "--demuxer=+lavf",
                "--demuxer-lavf-o=protocol_whitelist=file",
                "--no-cache",
                "--pause",
                "--volume-max=100",
                "--volume=0",
                "--audio-buffer=0.05",
            ]);
        if silent {
            cmd.arg("--ao=null");
        } else {
            cmd.arg("--ao=pipewire,pulse");
            if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|p| std::path::Path::new(p).is_absolute())
            {
                cmd.env("XDG_RUNTIME_DIR", dir);
            }
        }
        let mut child = cmd.spawn()?;
        let tap = super::levels::Tap::new(child.stdout.take().ok_or(INVALID)?);
        Ok(Self {
            child,
            tap,
            stream,
            frame: Frame::default(),
            outbound: Vec::new(),
            sequence: 0,
            observed: Observed::default(),
            initial_gain: None,
        })
    }

    async fn send(&mut self, command: Value) -> io::Result<()> {
        self.sequence += 1;
        self.outbound.clear();
        serde_json::to_writer(
            &mut self.outbound,
            &json!({"command":command,"request_id":self.sequence}),
        )?;
        self.outbound.push(b'\n');
        self.stream.get_mut().write_all(&self.outbound).await
    }

    async fn rpc(&mut self, command: Value) -> io::Result<Value> {
        let v = self.exchange(command).await?;
        reply(v, self.sequence)
    }

    async fn exchange(&mut self, command: Value) -> io::Result<Value> {
        self.send(command).await?;
        loop {
            let v = self.frame.read(&mut self.stream).await?;
            if v.get("request_id").is_some() {
                return Ok(v);
            }
            self.observed.event(&v)?;
        }
    }
    pub async fn event(&mut self) -> io::Result<()> {
        self.observed
            .event(&self.frame.read(&mut self.stream).await?)
    }

    pub async fn init(&mut self) -> io::Result<()> {
        let version = self.rpc(json!(["get_property", "mpv-version"])).await?;
        if !version.as_str().is_some_and(supported) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        for (i, key) in ["time-pos", "duration", "pause", "volume", "mute"]
            .iter()
            .enumerate()
        {
            self.rpc(json!(["observe_property", i + 1, key])).await?;
        }
        Ok(())
    }

    pub async fn stop(&mut self) -> io::Result<()> {
        self.observed.clear_file();
        self.rpc(json!(["stop"])).await?;
        self.tap.reset();
        Ok(())
    }

    // mpv rebuilds the filter on load and seek. Seed it before decoding so
    // even the first buffered samples ramp to the current level.
    async fn prepare_gain(&mut self, intent: Intent) -> io::Result<()> {
        let gain = target_gain(intent);
        if self.initial_gain != Some((gain, intent.normalize)) {
            let normalize = if intent.normalize {
                "dynaudnorm=f=100:g=5:m=5:p=0.9,"
            } else {
                ""
            };
            // Smooth the control signal only, then scale each music sample.
            let filter = format!(
                "@vibes:lavfi=[{normalize}asplit=2[music][control];\
                 [control]aeval=1:c=same,volume={gain}:precision=double,\
                 lowpass=f=35:p=1:r=f64[gain];[music][gain]amultiply]"
            );
            self.rpc(json!(["af", "add", filter])).await?;
            self.initial_gain = Some((gain, intent.normalize));
        }
        Ok(())
    }

    async fn set_analysis(&mut self, enabled: bool) -> io::Result<()> {
        if enabled == self.tap.enabled {
            return Ok(());
        }
        self.tap.reset();
        let command = if enabled {
            json!(["af", "pre", super::levels::TAP])
        } else {
            json!(["af", "remove", "@levels"])
        };
        let v = self.exchange(command).await?;
        // A missing optional filter must not stop music. Reject malformed or unrelated replies.
        if v["request_id"].as_u64() == Some(self.sequence) && v["error"] == "error running command"
        {
            return Ok(());
        }
        reply(v, self.sequence)?;
        self.tap.enabled = enabled;
        Ok(())
    }

    pub async fn load(&mut self, media: Media, position: u32, intent: Intent) -> io::Result<()> {
        self.observed.clear_file();
        self.rpc(json!(["set_property", "pause", true])).await?;
        self.prepare_gain(intent).await?;
        self.set_analysis(intent.analyze).await?;
        let mut options = json!({"demuxer-lavf-format":media.format,"start":position.to_string()});
        if media.is_pipe {
            // The input itself is forward-only. Keep a bounded, in-memory seek window.
            options["cache"] = json!("yes");
            // The producer already buffers and reconnects independently.
            // Play each available packet without waiting for a refill threshold.
            options["cache-pause"] = json!("no");
            options["demuxer-seekable-cache"] = json!("yes");
            options["demuxer-max-bytes"] = json!("4MiB");
            options["demuxer-max-back-bytes"] = json!("2MiB");
            options["cache-secs"] = json!("60");
        }
        let loaded = self
            .rpc(json!([
                "loadfile",
                media.location(),
                "replace",
                -1,
                options
            ]))
            .await?;
        self.observed.entry = Some(loaded["playlist_entry_id"].as_u64().ok_or(INVALID)?);
        while !self.observed.ready && !self.observed.ended {
            self.event().await?;
        }
        Ok(())
    }

    async fn seek_exact(&mut self, seconds: u32) -> io::Result<()> {
        self.tap.reset();
        self.rpc(json!(["seek", seconds, "absolute+exact"])).await?;
        while !self.observed.ended {
            let v = self.frame.read(&mut self.stream).await?;
            self.observed.event(&v)?;
            if v["event"] == "playback-restart" {
                break;
            }
        }
        Ok(())
    }

    /// Never issue an out-of-cache seek on a forward-only pipe. Moving the
    /// paused read head within the window lets the demuxer buffer more data.
    pub async fn seek_pipe(&mut self, intent: Intent) -> io::Result<PipeSeek> {
        let seconds = intent.seconds;
        if !self.observed.paused {
            self.rpc(json!(["set_property", "pause", true])).await?;
        }
        let cache = self
            .rpc(json!(["get_property", "demuxer-cache-state"]))
            .await?;
        let step = pipe_step(&cache, self.observed.position, seconds)?;
        match step {
            PipeStep::Reopen => return Ok(PipeSeek::Reopen),
            PipeStep::Wait => tokio::time::sleep(Duration::from_millis(40)).await,
            PipeStep::Advance(to) | PipeStep::Land(to) => {
                self.prepare_gain(intent).await?;
                self.seek_exact(to).await?;
                // Property notifications can lag playback-restart. Confirm the
                // actual position before publishing a new seek revision.
                let at = self
                    .rpc(json!(["get_property", "time-pos"]))
                    .await?
                    .as_f64()
                    .filter(|v| (*v - f64::from(to)).abs() < 0.5)
                    .ok_or(INVALID)?;
                self.observed.position = at;
                if matches!(step, PipeStep::Land(_)) {
                    return Ok(PipeSeek::Reached);
                }
            }
        }
        Ok(PipeSeek::Pending)
    }

    pub async fn control(&mut self, desired: Intent, previous: Option<Intent>) -> io::Result<()> {
        let seek = previous.is_some_and(|p| p.seek != desired.seek);
        let options = self
            .initial_gain
            .is_some_and(|(_, on)| on != desired.normalize);
        if previous.is_none_or(|p| p.speed != desired.speed) {
            self.rpc(json!([
                "set_property",
                "speed",
                f64::from(desired.speed.clamp(50, 200)) / 100.0
            ]))
            .await?;
        }
        if seek || options {
            self.rpc(json!(["set_property", "pause", true])).await?;
            self.prepare_gain(desired).await?;
            if seek {
                self.seek_exact(desired.seconds).await?;
            }
        }
        if !self.observed.ended {
            self.set_analysis(desired.analyze).await?;
        }
        // Confirm the filter accepts commands before releasing playback.
        // Leave mpv's block-based mixer at unity except for a hard mute.
        let volume = if desired.muted { 0.0 } else { 100.0 };
        if !self.observed.ended
            && (seek
                || options
                || previous.is_none_or(|p| p.volume != desired.volume || p.muted != desired.muted))
        {
            let gain = target_gain(desired);
            self.rpc(json!([
                "af-command",
                "vibes",
                "volume",
                gain.to_string(),
                "volume"
            ]))
            .await?;
        }
        if previous.is_none_or(|p| p.muted != desired.muted) {
            self.rpc(json!(["set_property", "volume", volume])).await?;
            self.rpc(json!(["set_property", "mute", desired.muted]))
                .await?;
        }
        if seek || options || previous.is_none_or(|p| p.paused != desired.paused) {
            self.rpc(json!(["set_property", "pause", desired.paused]))
                .await?;
        }
        while !self.observed.ended
            && (self.observed.paused != desired.paused
                || self.observed.muted != Some(desired.muted)
                || self.observed.volume != Some(volume))
        {
            self.event().await?;
        }
        Ok(())
    }

    pub fn update(&self, intent: Intent) -> Update {
        let o = &self.observed;
        Update {
            levels: if intent.analyze && !o.paused && !intent.muted && !o.ended {
                self.tap.at(o.position)
            } else {
                None
            },
            generation: intent.generation,
            seek: intent.seek,
            seconds: o.seconds(intent.seconds),
            duration: o.duration,
            status: if o.ended {
                Status::Ended
            } else if o.paused {
                Status::Paused
            } else {
                Status::Playing
            },
        }
    }

    pub async fn close(mut self) -> io::Result<Shutdown> {
        let exited = timeout(Duration::from_secs(2), async {
            let _ = self.send(json!(["quit"])).await;
            let _ = self.stream.get_mut().shutdown().await;
            self.child.wait().await
        })
        .await;
        if matches!(exited, Ok(Ok(_))) {
            Ok(Shutdown::Exited)
        } else {
            force_and_reap(&mut self.child, Child::start_kill).await
        }
    }
}

fn reply(mut v: Value, seq: u64) -> io::Result<Value> {
    if v["request_id"].as_u64() != Some(seq) || v["error"] != "success" {
        return Err(INVALID.into());
    }
    Ok(v["data"].take())
}

fn supported(value: &str) -> bool {
    let Some(s) = value
        .strip_prefix("mpv v")
        .or_else(|| value.strip_prefix("mpv "))
    else {
        return false;
    };
    let mut parts = s.split('.');
    let mut number = || parts.next().and_then(|n| n.parse::<u32>().ok());
    matches!((number(),number(),number()), (Some(a),Some(b),Some(c)) if (a,b,c)>=(0,42,0))
        && parts.next().is_none()
}

#[cfg(all(test, target_os = "linux"))]
#[path = "volume_test.rs"]
mod volume_test;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn stalled_decoder_is_killed_and_reaped_and_kill_failure_is_reported() {
        let spawn = |seconds: &str| {
            Command::new("/usr/bin/sleep")
                .arg(seconds)
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .unwrap()
        };
        let mut exiting = spawn("0");
        let failure = force_and_reap(
            &mut exiting,
            |_| Err(io::ErrorKind::PermissionDenied.into()),
        )
        .await
        .unwrap_err();
        assert_eq!(failure.to_string(), "decoder kill failed");
        assert!(exiting.id().is_none());

        for (seconds, expected) in [("0", Shutdown::Exited), ("30", Shutdown::Forced)] {
            let (socket, _peer) = UnixStream::pair().unwrap();
            let backend = Backend {
                child: spawn(seconds),
                stream: BufReader::new(socket),
                frame: Frame::default(),
                outbound: Vec::new(),
                sequence: 0,
                observed: Observed::default(),
                initial_gain: None,
                tap: super::super::levels::Tap::new(tokio::io::empty()),
            };
            let pid = backend.child.id().unwrap();
            let outcome = timeout(Duration::from_secs(5), backend.close())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(outcome, expected);
            assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
        }
    }

    #[test]
    fn pipe_seeks_follow_the_available_window_and_wait_for_slow_input() {
        let mut cache = json!({"seekable-ranges":[]});
        let plan = |cache: &Value, target| pipe_step(cache, 26.0, target).unwrap();
        assert_eq!(plan(&cache, 130), PipeStep::Wait);
        cache["seekable-ranges"] = json!([{"start":0.007,"end":27.5}]);
        assert_eq!(plan(&cache, 0), PipeStep::Land(0));
        assert_eq!(plan(&cache, 130), PipeStep::Wait);
        cache["seekable-ranges"] = json!([{"start":10.2,"end":86.5}]);
        assert_eq!(plan(&cache, 10), PipeStep::Reopen);
        assert_eq!(plan(&cache, 11), PipeStep::Land(11));
        assert_eq!(plan(&cache, 130), PipeStep::Advance(85));
        cache["eof"] = json!(true);
        assert_eq!(plan(&cache, 87), PipeStep::Land(86));
        assert!(pipe_step(&json!({"seekable-ranges":[{}]}), 26.0, 0).is_err());
    }

    #[tokio::test]
    async fn malformed_truncated_and_oversized_frames_fail_closed() {
        for bytes in [
            b"oops\n".to_vec(),
            b"{}\n".to_vec()[..2].to_vec(),
            b"[]\n".to_vec(),
            vec![b' '; LIMIT + 1],
        ] {
            let mut reader = BufReader::with_capacity(11, bytes.as_slice());
            assert!(Frame::default().read(&mut reader).await.is_err());
        }
        let mut reader = BufReader::with_capacity(3, &b"{\"a\":1}\n{\"a\":2}\n"[..]);
        let mut frame = Frame::default();
        for n in 1..=2 {
            assert_eq!(frame.read(&mut reader).await.unwrap()["a"], n);
        }
    }
    #[test]
    fn replies_must_match_and_only_reviewed_versions_qualify() {
        assert!(supported("mpv v0.42.0"));
        for bad in ["mpv v0.41.0", "mpv v0.42.0-rc", "other 1.0.0", "mpv v0.42"] {
            assert!(!supported(bad));
        }
        assert!(reply(json!({"request_id":2,"error":"success"}), 1).is_err());
        assert!(reply(json!({"request_id":1,"error":"failure"}), 1).is_err());
    }
    #[test]
    fn fractional_seek_reports_do_not_accumulate_whole_second_errors() {
        let mut state = Observed {
            loaded: true,
            paused: true,
            ..Observed::default()
        };
        let mut target = 24;
        for expected in [24, 19, 14, 9] {
            state
                .event(&json!({
                    "event": "property-change", "name": "time-pos",
                    "data": f64::from(expected) - 0.146
                }))
                .unwrap();
            assert_eq!(state.seconds(target), expected);
            assert_eq!(state.seconds(90), expected - 1);
            target = state.seconds(target) - 5;
        }
        state.position = 10.9;
        assert_eq!(state.seconds(target), 10);
    }

    #[test]
    fn invalid_volume_cannot_replace_the_last_confirmed_value() {
        let mut state = Observed::default();
        let volume = |data: Value| json!({"event":"property-change","name":"volume","data":data});
        state.event(&volume(json!(99.8))).unwrap();
        for bad in [json!(-1), json!(100.1), json!(300), json!("quiet")] {
            assert_eq!(state.event(&volume(bad)).unwrap_err().kind(), INVALID);
            assert_eq!(state.volume, Some(99.8));
        }
    }

    #[test]
    fn old_end_cannot_stop_new_file_and_controls_survive_loading() {
        let mut state = Observed {
            entry: Some(2),
            ..Observed::default()
        };
        state
            .event(&json!({"event":"end-file","reason":"eof","playlist_entry_id":1}))
            .unwrap();
        assert!(!state.ended);
        state
            .event(&json!({"event":"end-file","reason":"eof","playlist_entry_id":2}))
            .unwrap();
        assert!(state.ended);
        state
            .event(&json!({"event":"property-change","name":"volume","data":64.0}))
            .unwrap();
        state.clear_file();
        assert_eq!(state.volume, Some(64.0));
        assert!(!state.ended);
    }
}
