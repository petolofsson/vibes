//! Only explicit commands use short-lived desktop connections.
pub(super) mod browser;
pub(super) mod kwin;
use super::{Command, Status, TrackId};
use crate::desktop::local_bus;
use crate::youtube::callback::SignInLink;
use dbus::{
    MessageType, Path,
    arg::{PropMap, prop_cast},
    blocking::{Connection, stdintf::org_freedesktop_dbus::Properties},
    strings::BusName,
};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, oneshot};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const DBUS: &str = "org.freedesktop.DBus";
const CALL: Duration = Duration::from_millis(450);
static WORKER: Semaphore = Semaphore::const_new(1);

enum Request {
    Open(String, Option<String>),
    Control(TrackId, Command),
}

pub(super) async fn sign_in(link: &SignInLink) -> Status {
    // A terminal app has no Wayland surface or input serial of its own.
    // Forward a launcher-provided activation token only for the sign-in handoff.
    let activation = std::env::var("XDG_ACTIVATION_TOKEN")
        .ok()
        .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.contains(char::is_control));
    dispatch(Request::Open(link.as_str().to_owned(), activation)).await
}

pub(super) async fn send(track: &TrackId, command: Command) -> Status {
    dispatch(match command {
        Command::Open => Request::Open(track.browser_link(), None),
        _ => Request::Control(track.clone(), command),
    })
    .await
}

async fn dispatch(request: Request) -> Status {
    let Ok(permit) = WORKER.try_acquire() else {
        return Status::Unconfirmed;
    };
    let limit = Duration::from_secs(match request {
        Request::Open(..) => 15,
        Request::Control(..) => 4,
    });
    let deadline = Instant::now() + limit;
    let (tx, rx) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let active = || !tx.is_closed() && Instant::now() < deadline;
        let status = match local_bus().and_then(|addr| Connection::new_address(&addr).ok()) {
            Some(bus) => match request {
                Request::Open(uri, activation) => {
                    open(&bus, &uri, activation, active).unwrap_or(Status::Manual)
                }
                Request::Control(track, command) => {
                    control(&bus, &track, command, active).unwrap_or(Status::Unconfirmed)
                }
            },
            None => Status::Manual,
        };
        let _ = tx.send(status);
    });
    tokio::time::timeout(limit, rx)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(Status::Unconfirmed)
}

fn owner(bus: &Connection, name: &str) -> Option<BusName<'static>> {
    let proxy = bus.with_proxy(DBUS, "/org/freedesktop/DBus", CALL);
    let (unique,): (String,) = proxy.method_call(DBUS, "GetNameOwner", (name,)).ok()?;
    BusName::new(unique).ok().filter(|n| n.starts_with(':'))
}

fn open(
    bus: &Connection,
    uri: &str,
    activation: Option<String>,
    active: impl Fn() -> bool,
) -> Option<Status> {
    let mut options = PropMap::new();
    if let Some(token) = activation {
        options.insert(
            "activation_token".into(),
            dbus::arg::Variant(Box::new(token)),
        );
    }
    let portal = bus.with_proxy(
        PORTAL,
        "/org/freedesktop/portal/desktop",
        Duration::from_secs(3),
    );
    if !active() {
        return None;
    }
    let (handle,): (Path<'static>,) = portal
        .method_call(
            "org.freedesktop.portal.OpenURI",
            "OpenURI",
            ("", uri, options),
        )
        .ok()?;
    // The method returns a request, not the result. Keep the connection alive for its
    // directed Response signal, which may already be queued behind the method reply.
    let sender = owner(bus, PORTAL)?;
    while active() {
        let Some(msg) = bus
            .channel()
            .blocking_pop_message(Duration::from_millis(100))
            .ok()?
        else {
            continue;
        };
        if msg.msg_type() == MessageType::Signal
            && msg.sender().as_ref() == Some(&sender)
            && msg.path().as_ref() == Some(&handle)
            && msg.interface().as_deref() == Some("org.freedesktop.portal.Request")
            && msg.member().as_deref() == Some("Response")
        {
            return Some(match msg.read1::<u32>().ok()? {
                0 => Status::Opened,
                1 => Status::Cancelled,
                _ => Status::Manual,
            });
        }
    }
    Some(Status::Unconfirmed)
}

fn matches_track(url: &str, track: &TrackId) -> bool {
    if url.len() > 4096 || !url.starts_with("https://music.youtube.com/watch?") {
        return false;
    }
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    let mut ids = url.query_pairs().filter(|(k, _)| k == "v");
    ids.next().is_some_and(|(_, id)| id == track.0) && ids.next().is_none()
}

fn current(bus: &Connection, name: &BusName<'_>, track: &TrackId) -> Option<bool> {
    let player = bus.with_proxy(name.clone(), PLAYER_PATH, CALL);
    let metadata: PropMap = player.get(PLAYER, "Metadata").ok()?;
    Some(prop_cast::<String>(&metadata, "xesam:url").is_some_and(|url| matches_track(url, track)))
}

fn control(
    bus: &Connection,
    track: &TrackId,
    command: Command,
    active: impl Fn() -> bool,
) -> Option<Status> {
    let proxy = bus.with_proxy(DBUS, "/org/freedesktop/DBus", CALL);
    let (names,): (Vec<String>,) = proxy.method_call(DBUS, "ListNames", ()).ok()?;
    let mut players = names
        .iter()
        .filter(|name| name.starts_with("org.mpris.MediaPlayer2."));
    let mut matched = None;
    // Refuse to act on an incomplete or ambiguous scan. Never use a global media key.
    for name in players.by_ref().take(16) {
        if !active() {
            return None;
        }
        let unique = owner(bus, name)?;
        if current(bus, &unique, track)? && matched.replace(unique).is_some() {
            return Some(Status::NoMatch);
        }
    }
    let Some(name) = matched.filter(|_| players.next().is_none()) else {
        return Some(Status::NoMatch);
    };
    let player = bus.with_proxy(name.clone(), PLAYER_PATH, CALL);
    let (method, capability) = match command {
        Command::Toggle => (
            "PlayPause",
            if player.get::<String>(PLAYER, "PlaybackStatus").ok()? == "Playing" {
                "CanPause"
            } else {
                "CanPlay"
            },
        ),
        Command::Next => ("Next", "CanGoNext"),
        Command::Previous => ("Previous", "CanGoPrevious"),
        Command::Open => return None,
    };
    if !player.get::<bool>(PLAYER, "CanControl").ok()?
        || !player.get::<bool>(PLAYER, capability).ok()?
    {
        return Some(Status::Unsupported);
    }
    // A browser can change its active tab between discovery and the command.
    if !current(bus, &name, track)? || !active() {
        return Some(Status::NoMatch);
    }
    let (): () = player.method_call(PLAYER, method, ()).ok()?;
    Some(Status::Sent)
}

#[cfg(test)]
mod tests;
