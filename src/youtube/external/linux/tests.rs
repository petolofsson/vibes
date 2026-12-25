use super::*;

#[test]
fn match_only_the_requested_track_on_the_music_origin() {
    let track = TrackId::parse("aZ03x-_9876".into()).unwrap();
    assert!(matches_track(&track.link(), &track));
    assert!(matches_track(&track.browser_link(), &track));
    assert!(matches_track(
        "https://music.youtube.com/watch?list=PLx&v=aZ03x-_9876&t=20",
        &track
    ));
    for url in [
        "https://www.youtube.com/watch?v=aZ03x-_9876",
        "https://music.youtube.com.evil.example/watch?v=aZ03x-_9876",
        "https://music.youtube.com@evil.example/watch?v=aZ03x-_9876",
        "https://music.youtube.com/watch?v=aZ03x-_9876&v=12345678901",
        "https://music.youtube.com/watch?v=12345678901",
        "https://music.youtube.com/watch?list=aZ03x-_9876",
        "file:///aZ03x-_9876",
    ] {
        assert!(!matches_track(url, &track));
    }
}

use dbus::{Message, arg::Variant, channel::Sender};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command as Process, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

struct PrivateBus(Child);
impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(
    bus: Connection,
    done: Arc<AtomicBool>,
    mut respond: impl FnMut(&Message) -> Vec<Message>,
) {
    while !done.load(Ordering::Acquire) {
        let Some(msg) = bus
            .channel()
            .blocking_pop_message(Duration::from_millis(20))
            .unwrap()
        else {
            continue;
        };
        if msg.msg_type() == MessageType::MethodCall {
            for reply in respond(&msg) {
                bus.send(reply).unwrap();
            }
            bus.channel().flush();
        }
    }
}

#[test]
#[ignore = "requires /usr/bin/dbus-daemon and permission to bind a private Unix socket"]
fn private_desktop_bus() {
    // Never use the developer's desktop bus or default URL handler in this test.
    let mut daemon = PrivateBus(
        Process::new("/usr/bin/dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut addr = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut addr)
        .unwrap();
    let connect = || Connection::new_address(addr.trim()).unwrap();
    let client = connect();
    let track = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let desktop = connect();
    desktop.request_name(PORTAL, false, false, true).unwrap();
    desktop
        .request_name("org.mpris.MediaPlayer2.Test", false, false, true)
        .unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let primary = thread::spawn(move || {
        let mut responses = [0u32, 1, 2, 0].into_iter();
        let mut commands = Vec::new();
        serve(desktop, stop, |msg| {
            let member = msg.member().unwrap();
            match &*member {
                "OpenURI" => {
                    let (window, uri, opts): (String, String, PropMap) = msg.read3().unwrap();
                    assert!(window.is_empty());
                    if responses.len() == 1 {
                        assert_eq!(
                            prop_cast::<String>(&opts, "activation_token").map(String::as_str),
                            Some("test-focus")
                        );
                        assert_eq!(uri, "http://127.0.0.1:12345/test-launch");
                    } else {
                        assert!(opts.is_empty());
                        assert_eq!(uri, "https://music.youtube.com/watch?v=aZ03x-_9876&hl=en");
                    }
                    let path = "/org/freedesktop/portal/desktop/request/test";
                    let mut signal =
                        Message::new_signal(path, "org.freedesktop.portal.Request", "Response")
                            .unwrap()
                            .append2(responses.next().unwrap(), PropMap::new());
                    signal.set_destination(msg.sender());
                    vec![
                        msg.method_return().append1(Path::new(path).unwrap()),
                        signal,
                    ]
                }
                "Get" => {
                    let (iface, prop): (String, String) = msg.read2().unwrap();
                    assert_eq!(iface, PLAYER);
                    let reply = msg.method_return();
                    vec![match prop.as_str() {
                        "Metadata" => reply.append1(Variant(metadata(
                            "https://music.youtube.com/watch?v=aZ03x-_9876&list=PLx",
                        ))),
                        "PlaybackStatus" => reply.append1(Variant("Playing")),
                        "CanPause" | "CanControl" | "CanGoNext" => reply.append1(Variant(true)),
                        "CanGoPrevious" => reply.append1(Variant(false)),
                        _ => panic!("unexpected property"),
                    }]
                }
                "PlayPause" | "Next" => {
                    assert!(msg.destination().unwrap().starts_with(':'));
                    commands.push(member.to_string());
                    vec![msg.method_return()]
                }
                _ => panic!("unexpected command"),
            }
        });
        commands
    });
    let active = || true;
    let link = track.browser_link();
    for status in [Status::Opened, Status::Cancelled, Status::Manual] {
        let deadline = Instant::now() + Duration::from_secs(2);
        assert_eq!(
            open(&client, &link, None, || Instant::now() < deadline),
            Some(status)
        );
    }
    assert_eq!(open(&client, &link, None, || false), None);
    let deadline = Instant::now() + Duration::from_secs(2);
    assert_eq!(
        open(
            &client,
            "http://127.0.0.1:12345/test-launch",
            Some("test-focus".into()),
            || Instant::now() < deadline
        ),
        Some(Status::Opened)
    );
    let send = |cmd| control(&client, &track, cmd, active);
    assert_eq!(send(Command::Toggle), Some(Status::Sent));
    assert_eq!(send(Command::Previous), Some(Status::Unsupported));
    let other = connect();
    other
        .request_name("org.mpris.MediaPlayer2.Other", false, false, true)
        .unwrap();
    let stop = done.clone();
    let second = thread::spawn(move || {
        let mut first = true;
        serve(other, stop, |msg| {
            assert_eq!(msg.member().as_deref(), Some("Get"));
            let url = if std::mem::take(&mut first) {
                "file:///unrelated.flac"
            } else {
                "https://music.youtube.com/watch?v=aZ03x-_9876"
            };
            vec![msg.method_return().append1(Variant(metadata(url)))]
        });
    });
    assert_eq!(send(Command::Next), Some(Status::Sent));
    assert_eq!(send(Command::Toggle), Some(Status::NoMatch));
    done.store(true, Ordering::Release);
    assert_eq!(primary.join().unwrap(), ["PlayPause", "Next"]);
    second.join().unwrap();
}

fn metadata(url: &str) -> PropMap {
    let mut map = PropMap::new();
    map.insert("xesam:url".into(), Variant(Box::new(url.to_owned())));
    map
}
