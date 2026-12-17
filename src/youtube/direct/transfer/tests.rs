use super::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

#[test]
fn resolve_again_for_denied_or_moved_links_and_retry_only_transient_failures() {
    let url = Url::parse("https://example.invalid/audio").unwrap();
    for code in [200, 206] {
        assert_eq!(check_status(code, &url), Ok(()));
    }
    for code in [301, 302, 303, 307, 308, 403, 410] {
        assert!(matches!(check_status(code, &url), Err(Refresh(..))));
    }
    for code in [408, 500, 502, 503, 504] {
        assert!(matches!(check_status(code, &url), Err(Retry(..))));
    }
    for code in [204, 300, 304, 305, 306, 399, 400, 401, 404, 416, 429, 501] {
        assert!(matches!(check_status(code, &url), Err(Stop(..))));
    }
}

#[test]
fn denial_is_not_proof_of_expiry_and_diagnostics_never_include_link_data() {
    for (status, query, expected) in [
        (403, "expire=1", "link_expired"),
        (410, "expire=1", "link_expired"),
        (403, "expire=1&expire=2", "link_denied"),
        (403, "expire=invalid", "link_denied"),
        (403, "expire=9999999999", "link_denied"),
        (410, "", "link_gone"),
        (302, "expire=1", "link_moved"),
        (503, "expire=1", "server_unavailable"),
        (429, "expire=1", "rate_limited"),
    ] {
        let url = Url::parse(&format!(
            "https://example.invalid/audio?secret=CANARY&{query}"
        ))
        .unwrap();
        let error = check_status(status, &url).unwrap_err();
        let (code, message) = error.details();
        assert_eq!(code, expected);
        assert!(!message.contains("CANARY"));
    }
}

#[test]
fn accepts_only_the_requested_interval_with_a_known_bounded_total() {
    assert_eq!(range_total("bytes 0-9/10", 0, 10, WINDOW), Ok(10));
    assert_eq!(range_total("bytes 4-9/10", 4, 6, WINDOW), Ok(10));
    assert_eq!(
        range_total("bytes 0-10485759/10485765", 0, WINDOW, WINDOW),
        Ok(WINDOW + 5)
    );
    assert_eq!(
        range_total("bytes 10485760-10485764/10485765", WINDOW, 5, WINDOW),
        Ok(WINDOW + 5)
    );
    for header in [
        "bytes 0-9/10",
        "bytes 5-9/10",
        "bytes 4-8/10",
        "bytes 4-9/*",
        "bytes 4-9/9",
        "bytes 4-9/11",
        "bytes 4-9/0",
        "bytes 4-9/10, 4-9/10",
    ] {
        assert_eq!(range_total(header, 4, 6, WINDOW), Err(BAD_RANGE));
    }
    assert_eq!(range_total("bytes 4-9/10", 4, 5, WINDOW), Err(BAD_RANGE));
    assert_eq!(
        range_total("bytes 0-10485759/134217729", 0, WINDOW, WINDOW),
        Err(BAD_RANGE)
    );
}

#[test]
fn signed_family_can_only_narrow_pinned_peers() {
    let v4 = "192.0.2.1:443".parse().unwrap();
    let v6 = "[2001:db8::1]:443".parse().unwrap();
    for (query, expected) in [
        ("ip=192.0.2.5", vec![v4]),
        ("ip=2001%3Adb8%3A%3A2", vec![v6]),
        ("ip=bad", vec![v4, v6]),
        ("ip=192.0.2.5&ip=192.0.2.5", vec![v4, v6]),
        ("id=1", vec![v4, v6]),
    ] {
        let url = Url::parse(&format!("https://example.test/?{query}")).unwrap();
        let mut peers = vec![v4, v6];
        match_family(&url, &mut peers);
        assert_eq!(peers, expected);
    }
}

// Exercise the real HTTP reader, including interrupted transfers. Only
// this test module can inject a loopback source instead of signed HTTPS.
async fn fixture() -> (TcpListener, Source) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let source = Source {
        url: Url::parse(&format!("http://{addr}/audio")).unwrap(),
        peers: vec![addr],
        client: api::https().unwrap().https_only(false).build().unwrap(),
    };
    (listener, source)
}

async fn read_request(socket: &mut TcpStream) -> String {
    let mut reader = BufReader::new(socket);
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut request).await.unwrap() > 0);
    }
    let request = request.to_ascii_lowercase();
    assert!(request.contains("accept-encoding: identity\r\n"));
    assert!(!request.contains("authorization:") && !request.contains("cookie:"));
    request
}

#[tokio::test(start_paused = true)]
async fn retry_budget_is_shared_and_never_retries_rate_limits() {
    let mut budget = Retries::default();
    let failure = Retry("early_eof", "short");
    let limit = Stop("rate_limited", "busy");
    assert_eq!(budget.retry(limit).await, Err(limit));
    for _ in 0..3 {
        budget.retry(failure).await.unwrap();
    }
    assert_eq!(budget.retry(failure).await, Err(failure));
}

#[test]
fn ten_second_estimate_caps_short_large_and_ambiguous_hints() {
    for (query, expected) in [
        ("clen=4800000&dur=240", 200_000),
        ("clen=1680001&dur=120", 140_001),
        ("clen=45000&dur=5", 45_000),
        ("clen=6000000&dur=60", MAX_PREFIX),
        ("clen=500&clen=800&dur=10", 200_000),
        ("clen=4800000&dur=0", 200_000),
        ("dur=40", 200_000),
    ] {
        let url = Url::parse(&format!("https://example.test/?{query}")).unwrap();
        assert_eq!(prefix_size(&url), expected);
    }
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn preload_is_one_range_and_playback_continues_from_its_end() {
    let (listener, mut source) = fixture().await;
    source.url.set_query(Some("clen=15&dur=30"));
    let server = async {
        for (start, end, body) in [(0, 4, "abcde"), (5, 14, "fghijklmno")] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_request(&mut socket).await;
            assert!(request.contains(&format!("range: bytes={start}-{end}\r\n")));
            assert_eq!(request.contains("if-range: \"a\"\r\n"), start != 0);
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Type: audio/webm\r\nContent-Range: bytes {start}-{end}/15\r\nContent-Length: {}\r\nETag: \"a\"\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
    };
    let client = async {
        use super::super::{Streams, TrackId};
        use zeroize::Zeroizing;
        let mut streams = Streams::default();
        let current = streams.take(&TrackId::parse("aZ03x-_9876".into()).unwrap());
        let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
        let url = Url::parse("https://rr1.example.googlevideo.com/videoplayback?expire=9999999999")
            .unwrap();
        current
            .links
            .lock()
            .await
            .remember(next.clone(), &url, Zeroizing::new(url.to_string()));
        streams.prepare(Some(next.clone()));
        current.complete.send_replace(true);
        streams
            .advance_with(move |requested| async move {
                assert_eq!(requested, url);
                source.preload().await.ok()
            })
            .await;
        streams.advance().await;
        let stream = streams.take(&next).stream.unwrap();
        assert!(streams.take(&next).stream.is_none());
        let (track, writer) = stream.buffer().unwrap();
        assert_eq!(&*track.bytes.borrow(), b"abcde");
        let mut progress = Vec::new();
        stream
            .fill(writer, &mut Retries::default(), |p| progress.push(p))
            .await
            .unwrap();
        assert_eq!(progress, [33, 100]);
        assert_eq!(&*track.bytes.borrow(), b"abcdefghijklmno");
    };
    timeout(Duration::from_secs(3), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn preload_abandons_an_ignored_range_without_waiting_for_the_body() {
    let (listener, mut source) = fixture().await;
    source.url.set_query(Some("clen=15&dur=30"));
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        assert!(
            read_request(&mut socket)
                .await
                .contains("range: bytes=0-4\r\n")
        );
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: 15\r\n\r\n")
            .await
            .unwrap();
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = server => unreachable!(),
        result = timeout(Duration::from_secs(2), source.preload()) => assert!(matches!(result, Ok(Err(BAD_RANGE)))),
    }
}

async fn interrupted(second: &str) -> Result<Vec<u8>, Error> {
    let (listener, source) = fixture().await;
    let server = async {
        let first = "206 Partial Content\r\nContent-Range: bytes 0-9/10\r\nContent-Length: 10\r\nETag: \"a\"\r\n\r\nabcd";
        let mut responses = vec![first, second];
        if second.ends_with("ef") {
            responses.push("503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
            responses.push("206 Partial Content\r\nContent-Range: bytes 6-9/10\r\nContent-Length: 4\r\nETag: \"a\"\r\n\r\nghij");
        }
        for (index, response) in responses.into_iter().enumerate() {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_request(&mut socket).await;
            if index == 0 {
                assert!(request.contains("range: bytes=0-10485759\r\n"));
                assert!(!request.contains("if-range:"));
            } else {
                assert!(request.contains(if index == 1 {
                    "range: bytes=4-9\r\n"
                } else {
                    "range: bytes=6-9\r\n"
                }));
                assert!(request.contains("if-range: \"a\"\r\n"));
            }
            let (status, rest) = response.split_once("\r\n").unwrap();
            let reply = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: audio/webm\r\n{rest}"
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
    };
    let client = async {
        let stream = source.open().await.unwrap();
        let mut resumed = Retries::default();
        let mut progress = Vec::new();
        let (track, writer) = stream.buffer().unwrap();
        let result = stream
            .fill(writer, &mut resumed, |p| progress.push(p))
            .await;
        assert!(resumed.0 > 0);
        assert!(progress.starts_with(&[0, 40]));
        assert_eq!(progress.last() == Some(&100), result.is_ok());
        result.map(|()| track.bytes.borrow().clone())
    };
    timeout(Duration::from_secs(4), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap()
    .1
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn redirect_discards_the_response_and_spends_only_one_fresh_resolution() {
    let (listener, source) = fixture().await;
    let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = destination.local_addr().unwrap();
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        read_request(&mut socket).await;
        let reply = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{address}/other\r\nContent-Length: 0\r\n\r\n"
        );
        socket.write_all(reply.as_bytes()).await.unwrap();
    };
    let (_, result) = tokio::select! {
        _ = destination.accept() => panic!("followed a media redirect"),
        result = timeout(Duration::from_secs(2), async { tokio::join!(server, source.open()) }) => result.unwrap(),
    };
    let mut recovery = super::super::Recovery::default();
    assert_eq!(recovery.refresh(result.err().unwrap()), Ok(()));
    let result = interrupted(
        "307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 6\r\n\r\nstuvwx",
    )
    .await;
    assert_eq!(
        recovery.refresh(result.unwrap_err()),
        Err(("link_moved", "Audio link moved. Retry track"))
    );
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn disconnect_resumes_at_first_missing_byte() {
    let result = interrupted(concat!(
        "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\n",
        "Content-Length: 6\r\nETag: \"a\"\r\n\r\nefghij"
    ))
    .await;
    assert_eq!(result.unwrap(), b"abcdefghij");
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn refuses_duplicate_or_changed_audio_and_bounds_retries() {
    let result = interrupted("206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"a\"\r\n\r\nef").await;
    assert_eq!(result.unwrap(), b"abcdefghij");
    for (response, expected) in [
        (
            "200 OK\r\nContent-Length: 10\r\n\r\nabcdefghij",
            Refresh("range_ignored", "Audio source needs restarting"),
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"b\"\r\n\r\nefghij",
            Refresh("source_changed", "Audio source changed"),
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 3-9/10\r\nContent-Length: 7\r\n\r\ndefghij",
            BAD_RANGE,
        ),
        (
            "403 Forbidden\r\nContent-Length: 0\r\n\r\n",
            Refresh("link_denied", "Audio link denied or expired"),
        ),
        (
            "429 Too Many Requests\r\nContent-Length: 0\r\n\r\n",
            Stop("rate_limited", "Audio rate limited. Try later"),
        ),
    ] {
        let result = interrupted(response).await;
        assert_eq!(result, Err(expected));
    }
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn next_window_reuses_connection_and_finishes_at_total_length() {
    let (listener, source) = fixture().await;
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        for (start, end) in [(0, WINDOW - 1), (WINDOW, WINDOW + 4)] {
            let request = read_request(&mut socket).await;
            assert!(request.contains(&format!("range: bytes={start}-{end}\r\n")));
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\n\r\n",
                WINDOW + 5,
                end - start + 1
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
            if start == 0 {
                let block = [0; 16 * 1024];
                for _ in 0..WINDOW / block.len() as u64 {
                    socket.write_all(&block).await.unwrap();
                }
            } else {
                socket.write_all(b"final").await.unwrap();
            }
        }
    };
    let client = async {
        let stream = source.open().await.unwrap();
        let mut resumed = Retries::default();
        let (track, writer) = stream.buffer().unwrap();
        // Leave the decoder idle while both ranges arrive.
        stream.fill(writer, &mut resumed, |_| {}).await.unwrap();
        assert_eq!(track.format, "mov");
        assert_eq!(resumed.0, 0);
        let bytes = track.bytes.borrow();
        let (head, tail) = bytes.split_at(WINDOW as usize);
        assert!(head.iter().all(|byte| *byte == 0));
        assert_eq!(tail, b"final");
    };
    timeout(Duration::from_secs(8), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn plays_before_last_byte_and_resumes_after_disconnect() {
    for (container, codec) in [("webm", "libopus"), ("mp4", "aac")] {
        playback_case(container, codec, Scenario::Resume).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn drains_partial_audio_without_advancing_on_rate_limit() {
    playback_case("webm", "libopus", Scenario::RateLimit).await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn plays_from_preloaded_bytes_before_the_continuation_arrives() {
    for (container, codec) in [("webm", "libopus"), ("mp4", "aac")] {
        playback_case(container, codec, Scenario::Preloaded).await;
    }
}

#[cfg(target_os = "linux")]
enum Scenario {
    Resume,
    RateLimit,
    Preloaded,
}

#[cfg(target_os = "linux")]
async fn playback_case(container: &str, codec: &str, scenario: Scenario) {
    use super::super::{Backend, Player, Status, Update, play_stream, tests::tone};
    let preloaded = matches!(scenario, Scenario::Preloaded);
    let resume = !matches!(scenario, Scenario::RateLimit);
    let bytes = tone(container, codec, if preloaded { "12" } else { "10" });
    let (listener, mut source) = fixture().await;
    let size = bytes.len();
    let split = if preloaded {
        source.url.set_query(Some(&format!("clen={size}&dur=12")));
        (size * 10).div_ceil(12)
    } else {
        size / 2
    };
    let mut backend = Backend::spawn(true).await.unwrap();
    backend.init().await.unwrap();
    let intent = Player::local(&[1], true).intent();
    let (_tx, mut commands) = watch::channel(intent);
    let (events, mut rx) = watch::channel(Update {
        status: Status::Loading,
        ..backend.update(intent)
    });
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        let header = if preloaded {
            assert!(request.contains(&format!("range: bytes=0-{}\r\n", split - 1)));
            format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/{container}\r\nContent-Range: bytes 0-{}/{size}\r\nContent-Length: {split}\r\nConnection: close\r\n\r\n",
                split - 1
            )
        } else {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/{container}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
        };
        socket.write_all(header.as_bytes()).await.unwrap();
        let (start, end) = bytes.split_at(split);
        socket.write_all(start).await.unwrap();
        // Withhold the tail until actual playback has advanced.
        rx.wait_for(|u| u.status == Status::Playing && u.seconds >= 1)
            .await
            .unwrap();
        drop(socket);
        let (mut socket, _) = listener.accept().await.unwrap();
        drop(listener);
        let request = read_request(&mut socket).await;
        assert!(request.contains(&format!("range: bytes={}-{}\r\n", start.len(), size - 1)));
        if resume {
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/{container}\r\nContent-Range: bytes {}-{}/{size}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                start.len(),
                size - 1,
                end.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(end).await.unwrap();
        } else {
            socket
                .write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        }
    };
    let client = async {
        let stream = if preloaded {
            source.preload().await
        } else {
            source.open().await
        }
        .unwrap();
        let mut retries = Retries::default();
        let (complete, done) = watch::channel(false);
        let result = play_stream(
            &mut backend,
            stream,
            &mut retries,
            &mut commands,
            &events,
            &complete,
        )
        .await;
        assert_eq!(*done.borrow(), resume);
        assert_eq!(retries.0, u8::from(!preloaded));
        let last = *events.borrow();
        if resume {
            result.unwrap();
            assert_eq!(last.status, Status::Ended);
        } else {
            assert!(matches!(result, Err(Stop("rate_limited", _))));
            assert_ne!(last.status, Status::Ended);
            assert!(last.seconds >= 3, "{last:?}");
        }
    };
    let result = timeout(Duration::from_secs(16), async {
        tokio::join!(server, client)
    })
    .await;
    backend.close().await.unwrap();
    result.unwrap();
}

#[cfg(target_os = "linux")]
mod measurements;

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires host ffmpeg and silent mpv, generates audio in memory"]
async fn clean_end_hands_off_one_decoder_across_formats_and_skip_reaps_it() {
    use super::super::{Active, Player, Status, Streams, TrackId, tests::tone};
    let mut player = Player::local(&[1, 2, 3], true);
    let mut streams = Streams::default();
    let mut decoder = None;
    let mut pid = None;
    for (container, codec, format, length) in [
        ("webm", "libopus", "matroska", "0.9"),
        ("mp4", "aac", "mov", "1.3"),
        ("webm", "libopus", "matroska", "8"),
    ] {
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut prepared = streams.take(&id);
        let prefix = tone(container, codec, length);
        let url = Url::parse("https://example.invalid/audio").unwrap();
        prepared.stream = Some(Stream {
            source: Source {
                url: url.clone(),
                peers: vec![],
                client: api::https().unwrap().build().unwrap(),
            },
            audio: Audio {
                format,
                total: prefix.len() as u64,
                etag: None,
            },
            first: None,
            prefix,
        });
        prepared.lookup = Some(Box::pin(async move { Ok(Some(url)) }));
        let intent = player.intent();
        let mut active = Active::start_prepared(id, intent, decoder.take(), prepared);
        let mut played = false;
        loop {
            let update = timeout(Duration::from_secs(5), active.update())
                .await
                .unwrap();
            assert_eq!(update.generation, intent.generation);
            player.apply(update);
            match update.status {
                Status::Failed(message) => panic!("{message}"),
                Status::Playing if length == "8" => {
                    assert!(active.finish().await.unwrap().is_none());
                    assert!(!std::path::Path::new(&format!("/proc/{}", pid.unwrap())).exists());
                    return;
                }
                Status::Playing => played = true,
                Status::Ended => {
                    assert!(played);
                    let backend = active.finish().await.unwrap().unwrap();
                    assert_eq!(*pid.get_or_insert(backend.pid()), backend.pid());
                    decoder = Some(backend);
                    break;
                }
                _ => {}
            }
        }
    }
    panic!("last song should have been skipped");
}
