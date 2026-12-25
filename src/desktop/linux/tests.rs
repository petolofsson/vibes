use super::*;
use dbus::blocking::{Connection, stdintf::org_freedesktop_dbus::Properties};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

fn call(interface: &str, method: &str) -> Message {
    let mut msg = Message::new_method_call(
        "org.mpris.MediaPlayer2.vibes.test",
        OBJECT,
        interface,
        method,
    )
    .unwrap();
    msg.set_serial(1);
    msg
}

#[test]
fn malformed_calls_cannot_change_the_player_or_open_a_source() {
    let mut p = Player::default();
    let before = p.intent();
    for msg in [
        call(PLAYER, "Next").append1(true),
        call(PLAYER, "OpenUri").append1("file:///CANARY"),
        call(PLAYER, "Seek").append1(42u32),
        call(PROPERTIES, "Set").append3(PLAYER, "Volume", Variant(f64::NAN)),
        call(PROPERTIES, "Set").append3(PLAYER, "Volume", Variant("wrong type")),
        call(PROPERTIES, "Set")
            .append3(PLAYER, "Volume", Variant(0.1))
            .append1(true),
    ] {
        assert!(respond(&msg, &mut p).is_err());
        assert_eq!(p.intent(), before);
    }
}

#[test]
fn desktop_sees_only_track_reference_and_length_and_cannot_seek_a_replacement() {
    let mut p = Player::default();
    let state = State::from(&p);
    let metadata = state.metadata();
    assert_eq!(metadata.len(), 2);
    assert!(metadata.contains_key("mpris:trackid"));
    assert_eq!(
        metadata["mpris:length"].0.as_i64(),
        Some(micros(p.duration()))
    );
    let all = call(PROPERTIES, "GetAll").append1(PLAYER);
    let (reply, _) = respond(&all, &mut p).unwrap();
    let values = reply.read1::<PropMap>().unwrap();
    assert_eq!(values["Position"].0.as_i64(), Some(micros(p.seconds)));
    let seek = call(PLAYER, "SetPosition").append2(state.path().unwrap(), micros(7));
    respond(&seek, &mut p).unwrap();
    assert_eq!(p.seconds, 7);
    respond(&call(PLAYER, "Next"), &mut p).unwrap();
    let next = p.intent();
    respond(&seek, &mut p).unwrap();
    assert_eq!(p.intent(), next);
    assert_eq!(p.current(), 1);
    assert_eq!(p.seconds, 0);
}

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus() -> (Daemon, String) {
    // Both endpoints use a new isolated address, never the user's desktop.
    let mut daemon = Daemon(
        Command::new("/usr/bin/dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    (daemon, address.trim().to_owned())
}

#[tokio::test]
#[ignore = "requires /usr/bin/dbus-daemon and permission to bind a private Unix socket"]
async fn private_desktop_controller_disconnect() {
    let (daemon, address) = private_bus();
    let mut bus = Bus::connect(address).await.unwrap();
    let mut p = Player::default();
    let before = p.intent();
    drop(daemon);
    let event = timeout(Duration::from_secs(2), async {
        loop {
            let event = bus.dispatch(&mut p).await;
            if event != Event::Handled {
                break event;
            }
        }
    })
    .await
    .expect("desktop disconnect was not delivered");
    assert_eq!(event, Event::Disconnected);
    assert_eq!(p.intent(), before);
}

#[tokio::test]
#[ignore = "requires /usr/bin/dbus-daemon and permission to bind a private Unix socket"]
async fn private_desktop_controller() {
    let (_daemon, address) = private_bus();
    let mut bus = Bus::connect(address.clone()).await.unwrap();
    let client = tokio::task::spawn_blocking(move || {
        let conn = Connection::new_address(&address).unwrap();
        let proxy = conn.with_proxy(
            format!("{ROOT}.vibes.instance{}", std::process::id()),
            OBJECT,
            Duration::from_secs(2),
        );
        let identity: String = proxy.get(ROOT, "Identity").unwrap();
        assert_eq!(identity, "Vibes");
        let (): () = proxy.method_call(PLAYER, "Pause", ()).unwrap();
        let status: String = proxy.get(PLAYER, "PlaybackStatus").unwrap();
        assert_eq!(status, "Paused");
        proxy.set(PLAYER, "Volume", 0.0f64).unwrap();
        let zero: f64 = proxy.get(PLAYER, "Volume").unwrap();
        assert_eq!(zero, 0.0);
        proxy.set(PLAYER, "Volume", 0.31f64).unwrap();
        let snapped: f64 = proxy.get(PLAYER, "Volume").unwrap();
        assert_eq!(snapped, 0.3);
        let (): () = proxy.method_call(ROOT, "Quit", ()).unwrap();
    });
    let mut p = Player::default();
    timeout(Duration::from_secs(6), async {
        loop {
            bus.publish(&p);
            match bus.dispatch(&mut p).await {
                Event::Handled => (),
                Event::Quit => break,
                Event::Disconnected => panic!("private bus disconnected"),
            }
        }
    })
    .await
    .unwrap();
    client.await.unwrap();
    assert!(p.paused);
    assert_eq!(p.volume(), 30);

    // Dropping the player must stop the readiness worker even on an idle bus.
    let mut ready = bus.ready.clone();
    drop(bus);
    timeout(Duration::from_secs(2), async {
        while ready.changed().await.is_ok() {}
    })
    .await
    .expect("desktop readiness worker did not stop");
}
