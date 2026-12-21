use super::*;
use serde_json::json;

const SONG: &str = "0123456789ABCDEFGHIJKL";
fn playing() -> Intent {
    Intent {
        seq: 1,
        generation: 1,
        track: Some(SONG.into()),
        ..Default::default()
    }
}

#[test]
fn device_list_excludes_unavailable_and_browser_outputs() {
    let speaker =
        json!({"id":"speaker","name":"Office","is_restricted":false,"is_private_session":false});
    let mut list = Vec::new();
    for (field, value) in [
        ("id", json!(null)),
        ("id", json!("")),
        ("id", json!("A&B")),
        ("name", json!("Web Player (Chrome)")),
        ("name", json!("Vibes Browser")),
        ("is_restricted", json!(true)),
        ("is_private_session", json!(true)),
    ] {
        let mut device = speaker.clone();
        device[field] = value;
        list.push(device);
    }
    let devices =
        |rows: &Vec<_>| outputs(&serde_json::to_vec(&json!({"devices":rows})).unwrap()).unwrap();
    assert!(devices(&list).is_empty());
    list.push(speaker);
    let valid = devices(&list);
    assert_eq!(valid.len(), 1);
    assert_eq!(valid[0].name, "Office");
}

#[test]
fn controls_only_address_the_selected_device() {
    let client = https().unwrap().build().unwrap();
    for (action, path) in [
        (Control::Start(SONG, 17), "play?device_id=phone"),
        (Control::Resume, "play?device_id=phone"),
        (Control::Pause, "pause?device_id=phone"),
        (Control::Seek(10), "seek?device_id=phone&position_ms=10000"),
        (
            Control::Volume(9),
            "volume?device_id=phone&volume_percent=9",
        ),
    ] {
        let call = Request::Control(action, "phone", "test");
        assert_eq!(call.status(StatusCode::NO_CONTENT), Ok(None));
        assert_eq!(call.status(StatusCode::NOT_FOUND), Err(UNAVAILABLE));
        let req = call.build(&client).unwrap().build().unwrap();
        assert_eq!(req.method(), "PUT");
        assert_eq!(
            req.url().as_str(),
            format!("https://api.spotify.com/v1/me/player/{path}")
        );
        assert!(req.headers()["authorization"].is_sensitive());
        if matches!(call, Request::Control(Control::Start(..), ..)) {
            let body: serde_json::Value = parse(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(
                body,
                json!({"uris":[format!("spotify:track:{SONG}")],"position_ms":17000})
            );
        } else {
            assert!(req.body().is_none());
        }
    }
    assert!(
        Control::Resume
            .build(&client, "phone&other", "test")
            .is_err()
    );
    for invalid in [
        Control::Start("bad", 0),
        Control::Seek(u32::MAX),
        Control::Volume(101),
    ] {
        assert!(invalid.build(&client, "phone", "test").is_err());
    }
}

#[test]
fn only_explicit_play_starts_audio_and_preserves_volume() {
    let idle = Intent::default();
    let song = playing();
    let mut paused = song.clone();
    paused.paused = true;
    assert!(changes(&idle, &paused).is_empty());
    assert_eq!(changes(&idle, &song), [Control::Start(SONG, 0)]);
    assert_eq!(changes(&song, &paused), [Control::Pause]);
    assert_eq!(changes(&paused, &song), [Control::Resume]);
    let mut new = song.clone();
    new.seconds = 8;
    new.seek += 1;
    assert_eq!(changes(&song, &new), [Control::Seek(8)]);
    new.generation += 1;
    assert_eq!(changes(&song, &new), [Control::Start(SONG, 8)]);
    new.volume = Some(12);
    assert_eq!(
        changes(&song, &new),
        [Control::Volume(12), Control::Start(SONG, 8)]
    );
    assert_eq!(changes(&new, &idle), [Control::Pause]);
}

#[test]
fn only_matching_playback_near_the_end_can_advance_the_queue() {
    let mut data = json!({"device":{"id":"phone","is_active":true,"is_private_session":false,"is_restricted":false},
        "item":{"id":SONG, "duration_ms":100000},"progress_ms":98000,"is_playing":true});
    let read = |value: &serde_json::Value, last| {
        observe(
            &serde_json::to_vec(value).unwrap(),
            "phone",
            &playing(),
            last,
        )
    };
    let last = read(&data, None).unwrap();
    assert_eq!(last.unwrap().state, State::Playing);
    data["is_playing"] = json!(false);
    data["progress_ms"] = json!(100000);
    assert_eq!(read(&data, None).unwrap().unwrap().state, State::Paused);
    assert_eq!(read(&data, last).unwrap().unwrap().state, State::Ended);
    for (key, value) in [
        ("/item", json!(null)),
        ("/device/id", json!("different")),
        ("/item/id", json!("ad")),
        ("/device/is_private_session", json!(true)),
        ("/device/is_restricted", json!(true)),
    ] {
        let mut moved = data.clone();
        *moved.pointer_mut(key).unwrap() = value;
        assert!(read(&moved, last).unwrap().is_none());
    }
    data["progress_ms"] = json!(100001);
    assert!(matches!(read(&data, last), Err(BAD)));
}

#[tokio::test]
async fn choosing_a_device_waits_for_a_command_and_rejects_expired_sessions() {
    fn session(expires: Instant) -> Connect {
        Connect {
            session: Session { expires, token: Zeroizing::new("test".into()), api: None },
            devices: outputs(br#"{"devices":[{"id":"speaker","name":"Office","is_restricted":false,"is_private_session":false,"volume_percent":18,"supports_volume":true}]}"#).unwrap(),
        }
    }
    let expires = Instant::now() + Duration::from_secs(60);
    assert!(matches!(session(expires).select(1), Err(UNAVAILABLE)));
    assert!(matches!(session(Instant::now()).select(0), Err(EXPIRED)));
    let (_, mut remote) = session(expires).select(0).unwrap();
    assert_eq!(remote.volume(), Some(18));
    assert!(remote.adjustable());
    assert!(remote.commands.borrow().is_none());
    assert!(
        timeout(Duration::from_millis(10), remote.receive())
            .await
            .is_err()
    );
    assert!(!remote.task.is_finished());
}
