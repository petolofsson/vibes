//! One optional, private-session MPRIS connection per local player.
use super::{Event, can_skip, media};
use crossterm::event::MediaKeyCode;
use dbus::{
    Message, MessageType, MethodErr, Path,
    arg::{ArgType, Iter, PropMap, RefArg, Variant},
    channel::Channel,
};
use mio::{Events, Interest, Poll, Token, Waker, unix::SourceFd};
use std::{
    env, fs, io,
    os::unix::fs::{FileTypeExt, MetadataExt},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::watch, time::timeout};
use vibes::playback::{Player, Status, Volume};

#[cfg(test)]
mod tests;

const OBJECT: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const DBUS: &str = "org.freedesktop.DBus";
const US: i64 = 1_000_000;

pub(crate) fn local_bus() -> Option<String> {
    let present = |name| env::var_os(name).is_some_and(|s| !s.is_empty());
    if present("SSH_CONNECTION")
        || present("SSH_CLIENT")
        || present("SSH_TTY")
        || !(present("DISPLAY") || present("WAYLAND_DISPLAY"))
    {
        return None;
    }
    let uid = rustix::process::geteuid().as_raw();
    let runtime = format!("/run/user/{uid}");
    let dir = fs::symlink_metadata(&runtime).ok()?;
    if dir.uid() != uid || !dir.is_dir() || dir.mode() & 0o077 != 0 {
        return None;
    }
    let socket = format!("{runtime}/bus");
    let address = format!("unix:path={socket}");
    let configured = env::var("DBUS_SESSION_BUS_ADDRESS").ok()?;
    if configured.split(',').next()? != address {
        return None;
    }
    let meta = fs::symlink_metadata(socket).ok()?;
    (meta.uid() == uid && meta.file_type().is_socket()).then_some(address)
}

pub(super) struct Bus {
    channel: Channel,
    ready: watch::Receiver<()>,
    stop: Arc<Waker>,
    last: Option<State>,
}

impl Drop for Bus {
    fn drop(&mut self) {
        // Interrupt the blocking wait even when the desktop is idle.
        let _ = self.stop.wake();
    }
}

impl Bus {
    pub async fn open() -> Option<Self> {
        Self::connect(local_bus()?).await
    }

    async fn connect(address: String) -> Option<Self> {
        // Registration can block. No desktop calls on the terminal thread.
        let task = tokio::task::spawn_blocking(move || {
            let mut channel = Channel::open_private(&address).ok()?;
            channel.register().ok()?;
            let name = format!("{ROOT}.vibes.instance{}", std::process::id());
            let request =
                Message::new_method_call(DBUS, "/org/freedesktop/DBus", DBUS, "RequestName")
                    .ok()?
                    .append2(name, 4u32); // do not replace or queue
            let reply = channel
                .send_with_reply_and_block(request, Duration::from_millis(450))
                .ok()?;
            if reply.read1::<u32>().ok()? != 1 {
                return None;
            }
            channel.set_watch_enabled(true);
            Some(channel)
        });
        let channel = timeout(Duration::from_secs(1), task).await.ok()?.ok()??;

        // libdbus owns the socket and can close it on disconnect. Register its
        // watch once without claiming ownership or extending the fd's lifetime.
        const STOP: Token = Token(1);
        let mut poll = Poll::new().ok()?;
        poll.registry()
            .register(
                &mut SourceFd(&channel.watch().fd),
                Token(0),
                Interest::READABLE | Interest::WRITABLE,
            )
            .ok()?;
        let stop = Arc::new(Waker::new(poll.registry(), STOP).ok()?);
        let keep_alive = Arc::clone(&stop);
        let (notify, ready) = watch::channel(());
        tokio::task::spawn_blocking(move || {
            // Mio only guarantees delivery while the waker is alive.
            let _stop = keep_alive;
            let mut events = Events::with_capacity(2);
            loop {
                match poll.poll(&mut events, None) {
                    Ok(()) => (),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
                if events.iter().any(|event| event.token() == STOP) || notify.send(()).is_err() {
                    break;
                }
            }
        });
        Some(Self {
            channel,
            ready,
            stop,
            last: None,
        })
    }

    async fn receive(&mut self) -> Option<Message> {
        let ch = &self.channel;
        loop {
            // Drain buffered calls one at a time. Flush outstanding replies
            // before accepting more calls from a slow desktop.
            if !ch.has_messages_to_send()
                && let Some(msg) = ch.pop_message()
            {
                return Some(msg);
            }
            ch.read_write(Some(Duration::ZERO)).ok()?;
            if !ch.has_messages_to_send()
                && let Some(msg) = ch.pop_message()
            {
                return Some(msg);
            }
            self.ready.changed().await.ok()?;
        }
    }

    pub async fn dispatch(&mut self, p: &mut Player) -> Event {
        let Some(msg) = self.receive().await else {
            return Event::Disconnected;
        };
        if msg.msg_type() != MessageType::MethodCall {
            return Event::Handled;
        }
        let (reply, event) =
            respond(&msg, p).unwrap_or_else(|e| (e.to_message(&msg), Event::Handled));
        let ch = &self.channel;
        if !msg.get_no_reply()
            && (ch.send(reply).is_err() || ch.read_write(Some(Duration::ZERO)).is_err())
        {
            return Event::Disconnected;
        }
        event
    }

    pub fn publish(&mut self, p: &Player) {
        let state = State::from(p);
        if self.last == Some(state) {
            return;
        }
        let previous = self.last.replace(state);
        let ch = &self.channel;
        if previous.is_some_and(|s| s.track == state.track && s.seek != state.seek) {
            let signal = Message::new_signal(OBJECT, PLAYER, "Seeked")
                .expect("static Seeked signal identifiers are valid")
                .append1(micros(p.seconds));
            let _ = ch.send(signal);
        }
        let mut properties = state.properties();
        properties.remove("CanControl");
        let signal = Message::new_signal(OBJECT, PROPERTIES, "PropertiesChanged")
            .expect("static property signal identifiers are valid")
            .append3(PLAYER, properties, Vec::<String>::new());
        let _ = ch.send(signal);
    }
}

fn micros(seconds: u32) -> i64 {
    i64::from(seconds) * US
}
fn value(v: impl RefArg + 'static) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(v))
}

// Only these fields can leave the process. Track references identify one playback
// generation, so even replay of the same queue entry rejects an obsolete seek.
#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    status: &'static str,
    track: Option<u64>,
    seek: u64,
    duration: u32,
    volume_step: u8,
    next: bool,
    previous: bool,
}

impl From<&Player> for State {
    fn from(p: &Player) -> Self {
        let intent = p.intent();
        let stopped = intent.stopped
            || p.status.failed()
            || matches!(p.status, Status::Loading | Status::Recovering);
        Self {
            status: if stopped {
                "Stopped"
            } else if p.paused {
                "Paused"
            } else {
                "Playing"
            },
            track: (!p.queue().is_empty()).then_some(intent.generation),
            seek: intent.seek,
            duration: p.duration(),
            volume_step: if intent.muted {
                0
            } else {
                intent.volume.step()
            },
            next: can_skip(p, 1),
            previous: can_skip(p, -1),
        }
    }
}

impl State {
    fn path(self) -> Option<Path<'static>> {
        self.track.map(|id| {
            Path::new(format!("{OBJECT}/track/t{id}"))
                .expect("static path and decimal generation form a D-Bus path")
        })
    }
    fn can_seek(self) -> bool {
        self.duration > 0 && self.status != "Stopped"
    }
    fn metadata(self) -> PropMap {
        let mut meta = PropMap::new();
        if let Some(path) = self.path() {
            meta.insert("mpris:trackid".into(), value(path));
            if self.duration > 0 {
                meta.insert("mpris:length".into(), value(micros(self.duration)));
            }
        }
        meta
    }
    fn properties(self) -> PropMap {
        PropMap::from([
            ("PlaybackStatus".into(), value(self.status.to_owned())),
            ("Rate".into(), value(1.0)),
            ("MinimumRate".into(), value(1.0)),
            ("MaximumRate".into(), value(1.0)),
            ("Metadata".into(), value(self.metadata())),
            (
                "Volume".into(),
                value(f64::from(self.volume_step) / f64::from(Volume::STEPS)),
            ),
            ("CanGoNext".into(), value(self.next)),
            ("CanGoPrevious".into(), value(self.previous)),
            ("CanPlay".into(), value(self.track.is_some())),
            ("CanPause".into(), value(self.track.is_some())),
            ("CanSeek".into(), value(self.can_seek())),
            ("CanControl".into(), value(true)),
        ])
    }
}

fn properties(interface: &str, p: &Player) -> Result<PropMap, MethodErr> {
    match interface {
        ROOT => Ok(PropMap::from([
            ("Identity".into(), value("vibes".to_owned())),
            ("CanQuit".into(), value(true)),
            ("CanRaise".into(), value(false)),
            ("HasTrackList".into(), value(false)),
            ("SupportedUriSchemes".into(), value(Vec::<String>::new())),
            ("SupportedMimeTypes".into(), value(Vec::<String>::new())),
        ])),
        PLAYER => {
            let mut map = State::from(p).properties();
            map.insert("Position".into(), value(micros(p.seconds)));
            Ok(map)
        }
        _ => Err(MethodErr::no_interface("unsupported")),
    }
}

fn end(args: &mut Iter<'_>) -> Result<(), MethodErr> {
    if args.arg_type() != ArgType::Invalid {
        return Err(MethodErr::invalid_arg("trailing data"));
    }
    Ok(())
}

fn respond(msg: &Message, p: &mut Player) -> Result<(Message, Event), MethodErr> {
    if msg.path().as_deref() != Some(OBJECT) {
        return Err(MethodErr::no_path("unsupported"));
    }
    let mut args = msg.iter_init();
    let mut reply = msg.method_return();
    let mut event = Event::Handled;
    match (msg.interface().as_deref(), msg.member().as_deref()) {
        (Some("org.freedesktop.DBus.Introspectable"), Some("Introspect")) => {
            end(&mut args)?;
            reply = reply.append1(include_str!("mpris.xml"));
        }
        (Some("org.freedesktop.DBus.Peer"), Some("Ping")) => end(&mut args)?,
        (Some(ROOT), Some("Quit")) => {
            end(&mut args)?;
            event = Event::Quit
        }
        (Some(PROPERTIES), Some("GetAll")) => {
            let interface: &str = args.read()?;
            end(&mut args)?;
            reply = reply.append1(properties(interface, p)?);
        }
        (Some(PROPERTIES), Some("Get")) => {
            let interface: &str = args.read()?;
            let name: &str = args.read()?;
            end(&mut args)?;
            if name.len() > 64 {
                return Err(MethodErr::no_property("unsupported"));
            }
            let property = properties(interface, p)?
                .remove(name)
                .ok_or_else(|| MethodErr::no_property("unsupported"))?;
            reply = reply.append1(property);
        }
        (Some(PROPERTIES), Some("Set")) => {
            let interface: &str = args.read()?;
            let name: &str = args.read()?;
            let Variant(number): Variant<f64> = args.read()?;
            end(&mut args)?;
            match (interface, name) {
                (PLAYER, "Volume") if number.is_finite() => {
                    p.set_volume_fraction(number);
                    p.muted = false;
                }
                (PLAYER, "Rate") if number == 1.0 => (),
                _ => return Err(MethodErr::invalid_arg("unsupported setting")),
            }
        }
        (Some(PLAYER), Some("SetPosition")) => {
            let id: Path<'_> = args.read()?;
            let target: i64 = args.read()?;
            end(&mut args)?;
            let state = State::from(&*p);
            if state.can_seek()
                && state.path().as_deref() == Some(&*id)
                && (0..micros(state.duration)).contains(&target)
            {
                p.seek_to((target / US) as u32);
            }
        }
        (Some(PLAYER), Some("Seek")) => {
            let offset: i64 = args.read()?;
            end(&mut args)?;
            let state = State::from(&*p);
            if state.can_seek() {
                let target = micros(p.seconds).saturating_add(offset).max(0);
                if target >= micros(state.duration) {
                    media(p, MediaKeyCode::TrackNext);
                } else {
                    p.seek_to((target / US) as u32);
                }
            }
        }
        (Some(PLAYER), Some(method)) => {
            end(&mut args)?;
            let key = match method {
                "Play" => MediaKeyCode::Play,
                "Pause" => MediaKeyCode::Pause,
                "PlayPause" => MediaKeyCode::PlayPause,
                "Stop" => MediaKeyCode::Stop,
                "Next" => MediaKeyCode::TrackNext,
                "Previous" => MediaKeyCode::TrackPrevious,
                _ => return Err(MethodErr::no_method("unsupported")),
            };
            media(p, key);
        }
        _ => return Err(MethodErr::no_method("unsupported")),
    }
    Ok((reply, event))
}
