//! Private Connect controller. Only the device chosen in this session can receive commands.
use super::{
    stream::{Command, Report, State},
    *,
};
use crate::{Attempt, oauth};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep_until, timeout_at};

pub const CONNECT_SCOPE: &str =
    "playlist-read-private user-modify-playback-state user-read-playback-state";
pub(super) const UNAVAILABLE: Error =
    Error("Spotify device unavailable. Check the app and reconnect.");
const CLOSED: Error = Error("Spotify Connect closed. Check the device and reconnect.");

#[derive(Deserialize)]
struct Output {
    id: Option<String>,
    name: String,
    is_restricted: bool,
    is_private_session: bool,
    #[serde(default)]
    supports_volume: bool,
    volume_percent: Option<u8>,
}

fn valid_device(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn outputs(raw: &[u8]) -> Result<Vec<Output>> {
    #[derive(Deserialize)]
    struct List {
        devices: Vec<Output>,
    }
    let mut list = parse::<List>(raw)?.devices;
    list.retain(|d| {
        let name = d.name.to_lowercase();
        d.id.as_deref().is_some_and(valid_device)
            && !d.is_restricted
            && !d.is_private_session
            && !name.trim().is_empty()
            && name.len() <= 256
            && !name.contains("web player")
            && !name.contains("web playback")
            && !name.contains("browser")
            && d.volume_percent.is_none_or(|v| v <= 100)
    });
    Ok(list)
}

pub struct Connect {
    session: Session,
    devices: Vec<Output>,
}

impl Connect {
    pub async fn sign_in(attempt: Attempt, id: &str) -> Result<Self> {
        let (grant, mut socket) = attempt.callback_connection(id, CONNECT_SCOPE).await?;
        let page = "<!doctype html><meta charset=utf-8><title>vibes</title><script>history.replaceState(null,'','/')</script>Return to vibes to choose a Spotify device. You can close this tab.";
        oauth::reply(&mut socket, "200 OK", page).await;
        let start = Instant::now();
        let Reply::Data(raw) = Request::Exchange(id, &grant).send(&mut None).await? else {
            return Err(AUTH);
        };
        Ok(Self {
            session: Session::accept_scopes(&raw, start, CONNECT_SCOPE)?,
            devices: Vec::new(),
        })
    }

    pub fn expires(&self) -> Instant {
        self.session.expires
    }

    pub async fn devices(&mut self) -> Result<Vec<String>> {
        self.devices.clear();
        let session = &mut self.session;
        if session.expires <= Instant::now() {
            return Err(EXPIRED);
        }
        let reply = timeout_at(
            session.expires,
            Request::Catalog("me/player/devices", &session.token).send(&mut session.api),
        )
        .await
        .map_err(|_| EXPIRED)??;
        self.devices = match reply {
            Reply::Data(raw) => outputs(&raw)?,
            Reply::Notice(message) => return Err(Error(message)),
        };
        Ok(self.devices.iter().map(|d| d.name.clone()).collect())
    }

    pub fn select(mut self, index: usize) -> Result<(catalog::Catalog, Remote)> {
        if self.session.expires <= Instant::now() {
            return Err(EXPIRED);
        }
        if index >= self.devices.len() {
            return Err(UNAVAILABLE);
        }
        let output = self.devices.swap_remove(index);
        let id = output.id.ok_or(UNAVAILABLE)?;
        let expires = self.session.expires;
        let catalog = catalog::Catalog(Session {
            token: self.session.token.clone(),
            expires,
            api: None,
        });
        let (commands, rx) = watch::channel(None);
        let (tx, reports) = mpsc::channel(4);
        let task = tokio::spawn(async move {
            let result = timeout_at(expires, worker(self.session, id, rx, &tx)).await;
            if let Ok(Err(err)) = result {
                let _ = tx.send(Err(err)).await;
            }
        });
        Ok((
            catalog,
            Remote {
                commands,
                reports,
                task,
                expires,
                volume: output.volume_percent,
                adjustable: output.supports_volume,
            },
        ))
    }
}

pub struct Remote {
    commands: watch::Sender<Option<Intent>>,
    reports: mpsc::Receiver<Result<Report>>,
    task: tokio::task::JoinHandle<()>,
    expires: Instant,
    volume: Option<u8>,
    adjustable: bool,
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Remote {
    pub fn volume(&self) -> Option<u8> {
        self.volume
    }
    pub fn adjustable(&self) -> bool {
        self.adjustable
    }
    pub fn expires(&self) -> Instant {
        self.expires
    }
    pub async fn receive(&mut self) -> Result<Report> {
        tokio::select! {
            _ = sleep_until(self.expires) => Err(EXPIRED),
            report = self.reports.recv() => report.ok_or(CLOSED)?,
        }
    }

    pub fn send(&self, cmd: Command<'_>, volume_changed: bool) -> Result<()> {
        if Instant::now() >= self.expires {
            return Err(EXPIRED);
        }
        if cmd.track.is_some_and(|id| !valid_id(id)) || cmd.volume > 100 || cmd.seconds > 86400 {
            return Err(BAD);
        }
        // Preserve the last explicit volume across coalesced commands. Never
        // change a speaker's volume just because the user chose a track.
        let volume = if volume_changed && self.adjustable {
            Some(cmd.volume)
        } else {
            self.commands.borrow().as_ref().and_then(|i| i.volume)
        };
        self.commands
            .send(Some(Intent {
                seq: cmd.seq,
                generation: cmd.generation,
                track: cmd.track.map(str::to_owned),
                seek: cmd.seek,
                seconds: cmd.seconds,
                paused: cmd.paused,
                volume,
            }))
            .map_err(|_| CLOSED)
    }
}

#[derive(Clone, Default)]
struct Intent {
    seq: u64,
    generation: u64,
    track: Option<String>,
    seek: u64,
    seconds: u32,
    paused: bool,
    volume: Option<u8>,
}

#[derive(PartialEq, Debug)]
pub(super) enum Control<'a> {
    Start(&'a str, u32),
    Resume,
    Pause,
    Seek(u32),
    Volume(u8),
}

impl Control<'_> {
    pub(super) fn build(
        &self,
        client: &Client,
        device: &str,
        token: &str,
    ) -> Result<RequestBuilder> {
        if !valid_device(device) {
            return Err(BAD);
        }
        let path = match self {
            Self::Start(id, seconds) if valid_id(id) && *seconds <= 86400 => "play",
            Self::Resume => "play",
            Self::Pause => "pause",
            Self::Seek(s) if *s <= 86400 => "seek",
            Self::Volume(v) if *v <= 100 => "volume",
            _ => return Err(BAD),
        };
        let mut url = format!("https://api.spotify.com/v1/me/player/{path}?device_id={device}");
        match self {
            Self::Seek(s) => url.push_str(&format!("&position_ms={}", s * 1000)),
            Self::Volume(v) => url.push_str(&format!("&volume_percent={v}")),
            _ => (),
        }
        let request = client.put(url).bearer_auth(token);
        Ok(if let Self::Start(id, seconds) = self {
            request.header(CONTENT_TYPE, "application/json").body(
                serde_json::json!({
                    "uris":[format!("spotify:track:{id}")],"position_ms":seconds*1000
                })
                .to_string(),
            )
        } else {
            request
        })
    }
}

fn changes<'a>(old: &Intent, new: &'a Intent) -> Vec<Control<'a>> {
    let mut commands = Vec::new();
    if let Some(v) = new.volume
        && old.volume != new.volume
    {
        commands.push(Control::Volume(v));
    }
    let changed = old.generation != new.generation || old.track != new.track;
    if changed {
        if let Some(id) = &new.track
            && !new.paused
        {
            commands.push(Control::Start(id, new.seconds));
        } else if old.track.is_some() && !old.paused {
            commands.push(Control::Pause);
        }
    } else if new.track.is_some() {
        if old.seek != new.seek {
            commands.push(Control::Seek(new.seconds));
        }
        if old.paused != new.paused {
            commands.push(if new.paused {
                Control::Pause
            } else {
                Control::Resume
            });
        }
    }
    commands
}

#[derive(Deserialize)]
struct Snapshot {
    device: Active,
    is_playing: bool,
    progress_ms: Option<u32>,
    item: Option<Track>,
}

#[derive(Deserialize)]
struct Active {
    id: Option<String>,
    #[serde(flatten)]
    flags: Device,
}

#[derive(Deserialize)]
struct Track {
    id: Option<String>,
    duration_ms: u32,
}

fn observe(
    data: &[u8],
    device: &str,
    intent: &Intent,
    previous: Option<Report>,
) -> Result<Option<Report>> {
    let now = parse::<Snapshot>(data)?;
    let flags = now.device.flags;
    if now.device.id.as_deref() != Some(device)
        || !flags.is_active
        || flags.is_private_session
        || flags.is_restricted
    {
        return Ok(None);
    }
    let (Some(item), Some(ms)) = (now.item, now.progress_ms) else {
        return Ok(None);
    };
    if item.id != intent.track || item.id.is_none() {
        return Ok(None);
    }
    if !(1..=86400000).contains(&item.duration_ms) || ms > item.duration_ms {
        return Err(BAD);
    }
    let duration = item.duration_ms.div_ceil(1000);
    // A transfer, an ad, an unrelated track or a missing device is never EOF.
    let ended = !now.is_playing
        && !intent.paused
        && (ms == item.duration_ms || ms == 0)
        && previous.is_some_and(|r| {
            r.state == State::Playing && r.seconds > 0 && r.seconds + 3 >= duration
        });
    let state = if ended {
        State::Ended
    } else if now.is_playing {
        State::Playing
    } else {
        State::Paused
    };
    Ok(Some(Report {
        seq: intent.seq,
        state,
        seconds: if ended { duration } else { ms / 1000 },
        duration,
    }))
}

fn failed(cmd: &Intent) -> Report {
    Report {
        seq: cmd.seq,
        state: State::Failed,
        seconds: cmd.seconds,
        duration: 0,
    }
}

async fn apply(session: &mut Session, device: &str, old: &Intent, cmd: &Intent) -> Result<bool> {
    for action in changes(old, cmd) {
        match Request::Control(action, device, &session.token)
            .send(&mut session.api)
            .await
        {
            Ok(Reply::Data(_)) => (),
            Ok(Reply::Notice(_)) | Err(UNAVAILABLE) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

async fn worker(
    mut session: Session,
    device: String,
    mut rx: watch::Receiver<Option<Intent>>,
    tx: &mpsc::Sender<Result<Report>>,
) -> Result<()> {
    let mut current = Intent::default();
    let mut last = None;
    let mut next = session.expires;
    let mut settle = Instant::now();
    loop {
        tokio::select! {
            biased;
            changed = rx.changed() => {
                changed.map_err(|_| CLOSED)?;
                let mut cmd = rx.borrow_and_update().clone().ok_or(CLOSED)?;
                if !apply(&mut session, &device, &current, &cmd).await? {
                    tx.send(Ok(failed(&cmd))).await.map_err(|_| CLOSED)?;
                    cmd.track = None;
                }
                // A new, paused selection has not been started on this device.
                // Its first play must send the URI, never resume an unrelated song.
                if cmd.paused && (cmd.generation != current.generation || cmd.track != current.track) {
                    cmd.track = None;
                }
                current = cmd;
                last = None;
                next = if current.track.is_some() {Instant::now() + Duration::from_millis(450)} else {session.expires};
                settle = Instant::now() + Duration::from_secs(5);
            }
            result = async {
                sleep_until(next).await;
                Request::Read(Check::Playback, &session.token).send(&mut session.api).await
            } => {
                let report = match result? {
                    Reply::Data(raw) => observe(&raw, &device, &current, last)?,
                    Reply::Notice(INACTIVE) => None,
                    Reply::Notice(message) => return Err(Error(message)),
                };
                if Instant::now() < settle && report.is_none_or(|r| (r.state == State::Paused) != current.paused) {
                    next = Instant::now() + Duration::from_secs(1);
                    continue;
                }
                let report = report.unwrap_or_else(|| failed(&current));
                if matches!(report.state, State::Failed | State::Ended) {
                    current.track = None;
                    next = session.expires;
                } else {
                    current.paused = report.state == State::Paused;
                    current.seconds = report.seconds;
                    next = Instant::now() + Duration::from_secs(if current.paused {5} else {2});
                }
                last = Some(report);
                tx.send(Ok(report)).await.map_err(|_| CLOSED)?;
            }
        }
    }
}

#[cfg(test)]
mod tests;
