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
        assert!(matches!(
            check_status(code, &url),
            Err(Refresh(..) | Denied(..))
        ));
    }
    for code in [408, 500, 502, 503, 504] {
        assert!(matches!(check_status(code, &url), Err(Retry(..))));
    }
    for code in [204, 300, 304, 305, 306, 399, 400, 401, 404, 416, 429, 501] {
        assert!(matches!(check_status(code, &url), Err(Stop(..))));
    }
}

#[test]
fn rejected_or_redirected_audio_prefers_another_encoding_on_the_first_refresh() {
    use super::super::Recovery;
    for (mime, preferred) in [
        ("audio%2Fwebm", Preferred::M4a),
        ("audio%2Fmp4", Preferred::Webm),
        ("", Preferred::M4a),
    ] {
        let url = Url::parse(&format!("https://example.invalid/audio?mime={mime}")).unwrap();
        for status in [301, 302, 303, 307, 308, 403, 410] {
            let failure = check_status(status, &url).unwrap_err();
            let mut recovery = Recovery::default();
            assert_eq!(recovery.refresh(failure), Ok(preferred));
            assert_eq!(recovery.refresh(failure), Err(failure.details()));
        }
    }
    for (saver, quality) in [(true, "worstaudio"), (false, "bestaudio")] {
        let webm = format!("{quality}[protocol=https][ext=webm]");
        let m4a = format!("{quality}[protocol=https][ext=m4a]");
        assert!(
            Preferred::Webm
                .selector(saver, "")
                .starts_with(&format!("{webm}/{m4a}/"))
        );
        assert!(
            Preferred::M4a
                .selector(saver, "")
                .starts_with(&format!("{m4a}/{webm}/"))
        );
    }
    let url = Url::parse("https://example.invalid/audio?expire=1").unwrap();
    for status in [403, 410, 503] {
        let failure = check_status(status, &url).unwrap_err();
        let mut recovery = Recovery::default();
        assert_eq!(recovery.refresh(failure), Ok(Preferred::Webm));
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

#[test]
fn double_denial_reports_only_whether_the_format_changed() {
    use super::super::Recovery;
    for (second, code) in [
        (Some(251), "denied_same_format"),
        (Some(140), "denied_both_formats"),
        (None, "link_denied"),
    ] {
        let mut recovery = Recovery::default();
        recovery.refresh(Denied(Preferred::M4a, Some(251))).unwrap();
        assert_eq!(
            recovery.refresh(Denied(Preferred::Webm, second)),
            Err((code, "Audio link denied (403)"))
        );
    }
}

#[tokio::test(start_paused = true)]
async fn only_recent_unambiguous_denials_affect_the_same_song() {
    use super::super::{TrackId, streams::Links};
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let other = TrackId::parse("bZ03x-_9876".into()).unwrap();
    let mut links = Links::default();
    let failure = |code, query: &str| {
        let url = Url::parse(&format!("https://example.invalid/audio?{query}")).unwrap();
        check_status(code, &url).unwrap_err()
    };
    for query in [
        "itag=",
        "itag=0",
        "itag=65536",
        "itag=251&%69tag=140",
        "itag=251%27%5D",
    ] {
        assert_eq!(failure(403, query), Denied(Preferred::M4a, None));
    }
    links.reject(&id, failure(403, "expire=1&itag=251"));
    links.reject(&id, failure(429, "itag=251"));
    assert_eq!(
        links.selector(&id, Preferred::Webm),
        Preferred::Webm.selector(false, "")
    );
    for tag in [249, 251, 140, 140] {
        links.reject(&id, failure(403, &format!("itag={tag}")));
    }
    for saver in [false, true] {
        links.saver = saver;
        let base = Preferred::Webm.selector(saver, "");
        assert_eq!(links.selector(&other, Preferred::Webm), base);
        let selector = links.selector(&id, Preferred::Webm);
        assert!(selector.ends_with(&base));
        assert!(!selector.contains("249"));
        assert_eq!(selector.matches("^251(-|$)").count(), 4);
        assert_eq!(selector.matches("^140(-|$)").count(), 4);
    }
    tokio::time::advance(Duration::from_secs(300)).await;
    assert_eq!(
        links.selector(&id, Preferred::Webm),
        Preferred::Webm.selector(true, "")
    );
}

// Only test builds can connect to a loopback fixture instead of signed HTTPS.
async fn fixture() -> (TcpListener, Source) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let url = Url::parse(&format!("http://{addr}/audio")).unwrap();
    let source = Source::connect(url).await.unwrap();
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
    assert!(
        !request.contains("authorization:")
            && !request.contains("cookie:")
            && !request.contains("referer:")
    );
    request
}

#[tokio::test(start_paused = true)]
async fn retry_budget_is_shared_and_never_retries_rate_limits() {
    let mut budget = Retries::default();
    let failure = Retry("early_eof", "short");
    let limit = Stop("rate_limited", "busy");
    assert_eq!(budget.retry(limit).await, Err(limit));
    for delay in [250, 1_000, 4_000] {
        let start = tokio::time::Instant::now();
        budget.retry(failure).await.unwrap();
        assert!((delay..=delay + 256).contains(&start.elapsed().as_millis()));
    }
    assert_eq!(budget.retry(failure).await, Err(failure));
}

#[test]
fn fifteen_second_estimate_caps_short_large_and_ambiguous_hints() {
    for (query, expected) in [
        ("clen=4800000&dur=240", 300_000),
        ("clen=1680001&dur=120", 210_001),
        ("clen=45000&dur=5", 45_000),
        ("clen=6000000&dur=60", MAX_PREFIX),
        ("clen=500&clen=800&dur=10", 300_000),
        ("clen=4800000&dur=0", 300_000),
        ("dur=40", 300_000),
    ] {
        let url = Url::parse(&format!("https://example.test/?{query}")).unwrap();
        assert_eq!(prefix_size(&url), expected);
    }
}

#[tokio::test]
async fn promoting_a_complete_intro_reuses_its_allocation_and_closes_the_writer() {
    let url = Url::parse("https://example.invalid/audio").unwrap();
    let stream = Stream::cached_intro(url, MAX_PREFIX as usize);
    let allocation = stream.prefix.as_ptr();
    let (mut track, download) = stream.buffer().unwrap();
    assert_eq!(track.bytes.borrow().as_ptr(), allocation);
    assert_eq!(track.bytes.borrow().len(), MAX_PREFIX as usize);
    download
        .fill(&mut Retries::default(), |percent| assert_eq!(percent, 100))
        .await
        .unwrap();
    assert!(track.bytes.changed().await.is_err());
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn preload_is_one_range_and_playback_continues_from_its_end() {
    let (listener, mut source) = fixture().await;
    source.url.set_query(Some("clen=15&dur=45"));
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
            .advance_with(move |requested, promote| async move {
                assert_eq!(requested, url);
                source.preload(promote).await
            })
            .await;
        streams.advance().await;
        let stream = streams.take(&next).stream.unwrap();
        assert!(streams.take(&next).stream.is_none());
        let (track, download) = stream.buffer().unwrap();
        assert_eq!(&*track.bytes.borrow(), b"abcde");
        let mut progress = Vec::new();
        download
            .fill(&mut Retries::default(), |p| progress.push(p))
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
    source.url.set_query(Some("clen=15&dur=45"));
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
        result = timeout(Duration::from_secs(2), source.preload(std::future::pending::<()>())) => assert!(matches!(result, Ok(Err(BAD_RANGE)))),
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
        let (track, download) = stream.buffer().unwrap();
        let result = download.fill(&mut resumed, |p| progress.push(p)).await;
        assert!(resumed.attempts > 0);
        assert!(progress.starts_with(&[0, 40]));
        assert_eq!(progress.last() == Some(&100), result.is_ok());
        result.map(|()| track.bytes.borrow().clone())
    };
    timeout(Duration::from_secs(8), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap()
    .1
}

const ORIGINAL: &str = "https://a.googlevideo.com/videoplayback?id=abc&itag=251&expire=9999999999&mime=audio%2Fwebm&clen=4&lmt=10&dur=1&route=one";

#[test]
fn media_redirect_requires_one_canonical_matching_representation() {
    let url = Url::parse(ORIGINAL).unwrap();
    let valid = ORIGINAL
        .replace("a.googlevideo", "b.googlevideo")
        .replace("route=one", "route=two");
    let mut headers = reqwest::header::HeaderMap::new();
    assert!(redirect_target(&url, &headers).is_none());
    headers.insert(LOCATION, valid.parse().unwrap());
    assert_eq!(redirect_target(&url, &headers).unwrap().as_str(), valid);
    headers.append(LOCATION, valid.parse().unwrap());
    assert!(redirect_target(&url, &headers).is_none());
    for bad in [
        ORIGINAL.to_owned(),
        "/videoplayback?id=abc".to_owned(),
        valid.replace("https:", "http:"),
        valid.replace("b.googlevideo.com", "127.0.0.1"),
        valid.replace(".com/", ".com.example/"),
        valid.replace(".com/", ".com:443/"),
        valid.replace("//b.", "//user@b."),
        valid.replace("videoplayback", "other"),
        valid.replace("abc", "xyz"),
        valid.replace("id=abc&", ""),
        valid.replace("251", "140"),
        valid.replace("webm", "mp4"),
        valid.replace("clen=4", "clen=3"),
        valid.replace("lmt=10", "lmt=11"),
        valid.replace("dur=1", "dur=2"),
        valid.replace("9999999999", "1"),
        format!("{valid}&%69d=abc"),
        format!("{valid}&expire=9999999999"),
        format!("{valid}#fragment"),
        format!("{valid}{}", "a".repeat(super::super::MAX_LINK)),
    ] {
        headers.insert(LOCATION, bad.parse().unwrap());
        assert!(redirect_target(&url, &headers).is_none());
    }
    for missing in ["id=abc&", "itag=251&", "expire=9999999999&"] {
        let url = Url::parse(&ORIGINAL.replace(missing, "")).unwrap();
        headers.insert(LOCATION, valid.replace(missing, "").parse().unwrap());
        assert!(redirect_target(&url, &headers).is_none());
    }
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn one_verified_move_restarts_at_zero_and_cannot_chain_or_reset_on_refresh() {
    for chain in [false, true] {
        let original = Url::parse(ORIGINAL).unwrap();
        let target = ORIGINAL.replace("a.googlevideo", "b.googlevideo");
        let (listener, local) = fixture().await;
        let server = async {
            for n in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                assert!(request.contains("range: bytes=0-"));
                let reply = if n == 1 && !chain {
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: audio/webm\r\nContent-Length: 4\r\n\r\ngood".to_owned()
                } else {
                    let location = if n == 1 { ORIGINAL } else { target.as_str() };
                    format!(
                        "HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: {location}\r\nContent-Length: 4\r\n\r\njunk"
                    )
                };
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        };
        let calls = std::cell::Cell::new(0);
        let connect = async |destination: Url| {
            let n = calls.get();
            assert_eq!(destination.as_str(), [ORIGINAL, &target, ORIGINAL][n]);
            calls.set(n + 1);
            Ok(Source {
                url: local.url.clone(),
                peers: local.peers.clone(),
                client: local.client.clone(),
            })
        };
        let client = async {
            let mut retries = Retries::default();
            let first = open_with(original.clone(), &mut retries, &connect).await;
            if chain {
                assert_eq!(first.err().unwrap().details().0, "link_moved");
            } else {
                let stream = first.unwrap();
                let (track, download) = stream.buffer().unwrap();
                download.fill(&mut retries, |_| {}).await.unwrap();
                assert_eq!(*track.bytes.borrow(), b"good");
            }
            assert!(retries.redirected);
            assert_eq!(retries.attempts, 0);
            let second = open_with(original, &mut retries, &connect).await;
            assert_eq!(second.err().unwrap().details().0, "link_moved");
            assert_eq!(calls.get(), 3);
        };
        timeout(Duration::from_secs(3), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn unverified_redirect_discards_the_response_and_spends_only_one_fresh_resolution() {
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
    recovery.refresh(result.err().unwrap()).unwrap();
    let result = interrupted(
        "307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 6\r\n\r\nstuvwx",
    )
    .await;
    assert_eq!(
        recovery.refresh(result.unwrap_err()),
        Err(("link_moved", "Audio redirected. Try another track"))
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
            Refresh(
                "range_ignored",
                "Audio source needs restarting",
                Preferred::Webm,
            ),
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"b\"\r\n\r\nefghij",
            Refresh("source_changed", "Audio source changed", Preferred::Webm),
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 3-9/10\r\nContent-Length: 7\r\n\r\ndefghij",
            BAD_RANGE,
        ),
        (
            "403 Forbidden\r\nContent-Length: 0\r\n\r\n",
            Denied(Preferred::M4a, None),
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
        let (track, download) = stream.buffer().unwrap();
        // Leave the decoder idle while both ranges arrive.
        download.fill(&mut resumed, |_| {}).await.unwrap();
        assert_eq!(track.format, "mov");
        assert_eq!(resumed.attempts, 0);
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
async fn resumes_after_buffer_runs_out_during_two_server_failures() {
    playback_case("webm", "libopus", Scenario::Outage).await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn fresh_mp4_resumes_a_redirected_webm_without_skipping_the_queue_entry() {
    use super::super::{
        Player, Recovery, Status, Update, close_decoder, play_stream, ready_stream, tests::tone,
    };
    let webm = tone("webm", "libopus", "6");
    let mp4 = tone("mp4", "aac", "6");
    let (listener, source) = fixture().await;
    let (replacement, next) = fixture().await;
    let split = webm.len() / 2;
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        assert!(
            read_request(&mut socket)
                .await
                .contains(&format!("range: bytes={split}-"))
        );
        socket
            .write_all(b"HTTP/1.1 302 Found\r\nLocation: /wrong\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        let (mut socket, _) = replacement.accept().await.unwrap();
        assert!(read_request(&mut socket).await.contains("range: bytes=0-"));
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\n\r\n",
            mp4.len()
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        socket.write_all(&mp4).await.unwrap();
    };
    let client = async {
        let mut player = Player::local(&[1, 2], true);
        let intent = player.intent();
        let (_tx, mut commands) = watch::channel(intent);
        let mut slot = None;
        let mut recovery = Recovery::default();
        let stream = Stream {
            source,
            first: None,
            prefix: webm[..split].to_vec(),
            audio: Audio {
                format: "matroska",
                total: webm.len() as u64,
                etag: None,
            },
        };
        let (backend, stream) = ready_stream(&mut slot, async { Ok(stream) }).await.unwrap();
        let (events, mut rx) = watch::channel(Update {
            status: Status::Loading,
            ..backend.update(intent)
        });
        let (full, ready) = watch::channel(false);
        let error = play_stream(
            backend,
            stream,
            &mut recovery.retries,
            &mut commands,
            &events,
            &full,
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.details().0, "link_moved");
        assert_eq!(recovery.refresh(error), Ok(Preferred::M4a));
        assert!(!*ready.borrow());
        close_decoder(&mut slot).await.unwrap();
        events.send_modify(|o| o.status = Status::Recovering);
        player.apply(*events.borrow());
        let at = player.intent().seconds;
        assert!(at >= 1);
        assert_eq!(player.current(), 0);
        let (backend, stream) = ready_stream(&mut slot, next.open()).await.unwrap();
        let resumed = async {
            let update = *rx.wait_for(|u| u.status == Status::Playing).await.unwrap();
            assert!(update.seconds >= at, "{update:?} after {at}");
        };
        let ((), result) = tokio::join!(
            resumed,
            play_stream(
                backend,
                stream,
                &mut recovery.retries,
                &mut commands,
                &events,
                &full,
                None
            )
        );
        result.unwrap();
        assert!(*ready.borrow());
        assert_eq!(events.borrow().status, Status::Ended);
        player.apply(*events.borrow());
        assert_eq!(player.current(), 1);
        close_decoder(&mut slot).await.unwrap();
    };
    timeout(Duration::from_secs(16), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap();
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
async fn partial_preload(source: Source) -> Stream {
    use super::super::{Streams, TrackId};
    use tokio::sync::oneshot;
    use zeroize::Zeroizing;

    let mut streams = Streams::default();
    let current = streams.take(&TrackId::parse("aZ03x-_9876".into()).unwrap());
    let next = TrackId::parse("bZ03x-_9876".into()).unwrap();
    let url =
        Url::parse("https://rr1.example.googlevideo.com/videoplayback?expire=9999999999").unwrap();
    current
        .links
        .lock()
        .await
        .remember(next.clone(), &url, Zeroizing::new(url.to_string()));
    streams.schedule(Some(&next), 1, 0, 100);
    current.complete.send_replace(true);
    let (started, reading) = oneshot::channel();
    streams
        .advance_with(move |requested, promote| async move {
            assert_eq!(requested, url);
            source
                .preload(async {
                    started.send(()).unwrap();
                    promote.await.unwrap();
                })
                .await
        })
        .await;
    tokio::select! {
        _ = streams.advance() => panic!("prefix should still be arriving"),
        result = reading => result.unwrap(),
    }
    let stream = streams.take_at_end(&next).stream.unwrap();
    assert!(stream.first.is_some());
    stream
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn natural_end_plays_a_partial_prefix_while_the_same_response_is_still_open() {
    for (container, codec) in [("webm", "libopus"), ("mp4", "aac")] {
        playback_case(container, codec, Scenario::Partial).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn fully_loaded_song_pauses_seeks_and_finishes_after_server_shutdown() {
    for (container, codec) in [("webm", "libopus"), ("mp4", "aac")] {
        playback_case(container, codec, Scenario::Offline).await;
    }
}

#[cfg(target_os = "linux")]
enum Scenario {
    Resume,
    Outage,
    Offline,
    RateLimit,
    Preloaded,
    Partial,
}

#[cfg(target_os = "linux")]
async fn playback_case(container: &str, codec: &str, scenario: Scenario) {
    use super::super::{Backend, Player, Status, Update, play_stream, tests::tone};
    let partial = matches!(scenario, Scenario::Partial);
    let preloaded = partial || matches!(scenario, Scenario::Preloaded);
    let outage = matches!(scenario, Scenario::Outage);
    let offline = matches!(scenario, Scenario::Offline);
    let resume = !matches!(scenario, Scenario::RateLimit);
    let bytes = tone(container, codec, if preloaded { "18" } else { "10" });
    let (listener, mut source) = fixture().await;
    let size = bytes.len();
    let split = if preloaded {
        source.url.set_query(Some(&format!("clen={size}&dur=18")));
        (size * 15).div_ceil(18)
    } else if offline {
        size
    } else if outage {
        // Stop just before the fifth second of the constant-bitrate WebM.
        size * 46 / 100
    } else {
        size / 2
    };
    let mut backend = Backend::spawn(true).await.unwrap();
    backend.init().await.unwrap();
    let mut player = Player::local(&[1, 2, 3], true);
    let intent = player.intent();
    let (tx, mut commands) = watch::channel(intent);
    let (complete, mut done) = watch::channel(false);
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
        let sent = if partial {
            start.len() / 2
        } else {
            start.len()
        };
        socket.write_all(&start[..sent]).await.unwrap();
        // Withhold the tail until actual playback has advanced.
        rx.wait_for(|u| u.status == Status::Playing && u.seconds >= 1)
            .await
            .unwrap();
        socket.write_all(&start[sent..]).await.unwrap();
        drop(socket);
        if offline {
            done.wait_for(|ready| *ready).await.unwrap();
            drop(listener);
            player.apply(*rx.borrow());
            player.toggle();
            tx.send_replace(player.intent());
            player.apply(*rx.wait_for(|u| u.status == Status::Paused).await.unwrap());
            player.seek_stream(6);
            tx.send_replace(player.intent());
            let ack = *rx.wait_for(|u| u.seek == intent.seek + 1).await.unwrap();
            assert_eq!((ack.status, ack.seconds), (Status::Paused, 6));
            player.apply(ack);
            player.toggle();
            tx.send_replace(player.intent());
            rx.wait_for(|u| u.status == Status::Playing && u.seconds >= 7)
                .await
                .unwrap();
            return;
        }
        if matches!(scenario, Scenario::Resume) {
            // Leave the resumed request unanswered. The original buffered
            // audio alone must keep the playback clock advancing in real time.
            let lost = tokio::time::Instant::now();
            timeout(Duration::from_millis(2600), async {
                loop {
                    rx.changed().await.unwrap();
                    let update = *rx.borrow_and_update();
                    assert_eq!(update.status, Status::Playing);
                    if update.seconds >= 3 {
                        break;
                    }
                }
            })
            .await
            .expect("playback waited for the connection despite buffered audio");
            eprintln!(
                "{container} buffered_1_to_3_us={}",
                lost.elapsed().as_micros()
            );
        }
        let range = format!("range: bytes={}-{}\r\n", start.len(), size - 1);
        if outage {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                assert!(read_request(&mut socket).await.contains(&range));
                socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await.unwrap();
            }
        }
        let (mut socket, _) = listener.accept().await.unwrap();
        drop(listener);
        let request = read_request(&mut socket).await;
        assert!(request.contains(&range));
        if resume {
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/{container}\r\nContent-Range: bytes {}-{}/{size}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                start.len(),
                size - 1,
                end.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            if outage {
                // After a real underrun, supply less than one second of
                // playable audio and withhold the rest until mpv uses it.
                assert!(rx.borrow().seconds < 5);
                let (refill, rest) = end.split_at(size * 8 / 100);
                let resumed = tokio::time::Instant::now();
                socket.write_all(refill).await.unwrap();
                timeout(
                    Duration::from_millis(1500),
                    rx.wait_for(|u| u.status == Status::Playing && u.seconds >= 5),
                )
                .await
                .expect("decoder waited for a larger refill")
                .unwrap();
                eprintln!("refill_to_5_us={}", resumed.elapsed().as_micros());
                socket.write_all(rest).await.unwrap();
            } else {
                socket.write_all(end).await.unwrap();
            }
        } else {
            socket
                .write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        }
    };
    let client = async {
        let stream = if partial {
            Ok(partial_preload(source).await)
        } else if preloaded {
            source.preload(std::future::pending::<()>()).await
        } else {
            source.open().await
        }
        .unwrap();
        let mut retries = Retries::default();
        let result = play_stream(
            &mut backend,
            stream,
            &mut retries,
            &mut commands,
            &events,
            &complete,
            None,
        )
        .await;
        assert_eq!(*complete.borrow(), resume);
        assert_eq!(
            retries.attempts,
            if outage {
                3
            } else {
                u8::from(!preloaded && !offline)
            }
        );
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
    let result = timeout(Duration::from_secs(24), async {
        tokio::join!(server, client)
    })
    .await;
    backend.close().await.unwrap();
    result.unwrap();
    player.apply(*events.borrow());
    assert_eq!(player.current(), usize::from(resume));
}

#[cfg(target_os = "linux")]
mod measurements;

#[cfg(target_os = "linux")]
#[derive(PartialEq)]
enum RecoveryCase {
    FirstRetry,
    FinalRetry,
    PauseAndSeek,
    Exhausted,
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn mid_song_single_denial_resumes_on_the_first_retry() {
    mid_song_denials(RecoveryCase::FirstRetry).await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn mid_song_double_denial_automatically_resumes_the_same_entry() {
    mid_song_denials(RecoveryCase::FinalRetry).await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn mid_song_double_denial_honors_pause_and_seek_during_recovery() {
    mid_song_denials(RecoveryCase::PauseAndSeek).await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn mid_song_final_denial_stops_on_the_same_entry_until_manual_retry() {
    mid_song_denials(RecoveryCase::Exhausted).await;
}

#[cfg(target_os = "linux")]
async fn mid_song_denials(case: RecoveryCase) {
    use super::super::{Active, Handoff, Player, Status, Streams, TrackId, tests::tone};
    use crate::diagnostics::log;
    const DENIED: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n";
    if std::env::var_os("VIBES_TEST_TIMING_CHILD").is_some() {
        enable_test_timings();
    }
    let (listener, mut source) = fixture().await;
    let mut streams = Streams::default();
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    // Retrying by track ID would select the wrong occurrence.
    let mut player = Player::local(&[1, 2, 1, 3], true);
    player.play(2);
    let intent = player.intent();
    let queue = player.queue().to_vec();
    let audio = tone("webm", "libopus", "8");
    let split = audio.len() / 2;
    let mut next = source.url.clone();
    next.set_query(Some("itag=140"));
    streams.use_fixture(&next);
    source.url.set_query(Some("itag=251&dur=8"));
    let first = source.url.clone();
    let mut prepared = streams.take(&id);
    prepared.lookup = Some(Box::pin(async move { Ok(Some(first)) }));
    prepared.stream = Some(Stream {
        source,
        first: None,
        prefix: audio[..split].to_vec(),
        audio: Audio {
            format: "matroska",
            total: audio.len() as u64,
            etag: None,
        },
    });
    let mut active = Active::start_prepared(id, intent, Handoff::default(), prepared);
    let mut updates = active.observer();
    let result = timeout(Duration::from_secs(18), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        assert!(request.contains(&format!("range: bytes={split}-")));
        assert!(request.contains("itag=251"));
        // A saved position alone must never enable the final retry.
        updates
            .wait_for(|u| u.status == Status::Playing && u.seconds > 0)
            .await
            .unwrap();
        socket.write_all(DENIED).await.unwrap();
        let recovery = *updates
            .wait_for(|u| u.status == Status::Recovering)
            .await
            .unwrap();
        // A stream can lose its link before a duration is available to the UI.
        let mut visible = recovery;
        if case == RecoveryCase::PauseAndSeek {
            visible.duration = 0;
        }
        player.apply(visible);
        assert!(player.seconds > 0);

        let (mut retry, _) = listener.accept().await.unwrap();
        let request = read_request(&mut retry).await;
        assert!(request.contains("itag=140") && request.contains("range: bytes=0-"));
        if case != RecoveryCase::FirstRetry {
            next.set_query(Some("itag=250"));
            streams.use_fixture(&next);
            let denied_at = tokio::time::Instant::now();
            retry.write_all(DENIED).await.unwrap();
            (retry, _) = listener.accept().await.unwrap();
            assert!(denied_at.elapsed() >= Duration::from_secs(2));
            let request = read_request(&mut retry).await;
            assert!(request.contains("itag=250") && request.contains("range: bytes=0-"));
        }
        if case == RecoveryCase::Exhausted {
            retry.write_all(DENIED).await.unwrap();
            let failed = *updates
                .wait_for(|u| u.status != Status::Recovering)
                .await
                .unwrap();
            assert_eq!(failed.status, Status::Failed("Audio link denied (403)"));
            assert!(!active.unavailable());
            player.apply(failed);
            assert_eq!(player.seconds, recovery.seconds);
            player.toggle();
            assert_ne!(player.intent().generation, intent.generation);
            assert_eq!(player.intent().seconds, recovery.seconds);
            assert_eq!(player.current(), 2);
            assert_eq!(player.queue(), queue);
            return;
        }
        if case == RecoveryCase::PauseAndSeek {
            player.toggle();
            player.seek_stream(1);
            active.send(player.intent());
            assert_ne!(player.intent().seek, recovery.seek);
        }
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\n\r\n",
            audio.len()
        );
        retry.write_all(header.as_bytes()).await.unwrap();
        retry.write_all(&audio).await.unwrap();
        let resumed = *updates
            .wait_for(|u| u.status != Status::Recovering)
            .await
            .unwrap();
        if case == RecoveryCase::PauseAndSeek {
            assert_eq!(resumed.status, Status::Paused);
            assert_eq!(resumed.seconds, 1);
        } else {
            assert_eq!(resumed.status, Status::Playing);
            assert_eq!(resumed.seconds, recovery.seconds);
        }
        assert_eq!(resumed.seek, player.intent().seek);
        assert_eq!(resumed.generation, intent.generation);
        player.apply(resumed);
        assert_eq!(player.current(), 2);
        assert_eq!(player.queue(), queue);
        if case == RecoveryCase::PauseAndSeek {
            player.toggle();
            active.send(player.intent());
        }
        updates
            .wait_for(|u| u.status == Status::Playing && u.seconds > resumed.seconds)
            .await
            .unwrap();
    })
    .await;
    active.close().await.unwrap();
    log::flush();
    result.unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn two_denials_stop_until_retry_and_preserve_the_queue_and_position() {
    use super::super::{Active, Handoff, Player, Status, Streams, TrackId, tests::tone};
    let (listener, source) = fixture().await;
    let mut streams = Streams::default();
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let mut player = Player::local(&[1, 2], true);
    let mut intent = player.intent();
    intent.seconds = 2;
    let mut first = source.url.clone();
    first.set_query(Some("itag=251&mime=audio%2Fwebm"));
    let mut second = source.url.clone();
    second.set_query(Some("itag=140&mime=audio%2Fmp4&expire=9999999999"));
    streams.use_fixture(&second);
    let mut prepared = streams.take(&id);
    let links = prepared.links.clone();
    prepared.lookup = Some(Box::pin(async move { Ok(Some(first)) }));
    let mut active = Active::start_prepared(id.clone(), intent, Handoff::default(), prepared);
    timeout(Duration::from_secs(8), async {
        for tag in [251, 140] {
            let (mut socket, _) = listener.accept().await.unwrap();
            assert!(
                read_request(&mut socket)
                    .await
                    .contains(&format!("itag={tag}"))
            );
            socket
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        }
        loop {
            let update = active.update().await;
            player.apply(update);
            if let Status::Failed(message) = update.status {
                assert_eq!(message, "Audio link denied (403)");
                break;
            }
        }
    })
    .await
    .unwrap();
    active.close().await.unwrap();
    assert_eq!((player.current(), player.queue().len()), (0, 2));
    assert!(links.lock().await.get(&id).is_none());
    let selector = links.lock().await.selector(&id, Preferred::Webm);
    assert!(selector.contains("^251(-|$)") && selector.contains("^140(-|$)"));

    player.toggle();
    let intent = player.intent();
    assert_eq!(intent.seconds, 2);
    let mut third = source.url;
    third.set_query(Some("itag=250"));
    streams.use_fixture(&third);
    let prepared = streams.take(&id);
    let audio = tone("webm", "libopus", "8");
    let mut retry = Active::start_prepared(id, intent, Handoff::default(), prepared);
    timeout(Duration::from_secs(8), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        assert!(read_request(&mut socket).await.contains("itag=250"));
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\n\r\n",
            audio.len()
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        socket.write_all(&audio).await.unwrap();
        playing(&mut retry, intent.generation).await;
    })
    .await
    .unwrap();
    retry.close().await.unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "isolated player log with loopback HTTP, ffmpeg and silent mpv"]
async fn timing_log_distinguishes_a_failed_switch_from_a_successful_seek() {
    use super::super::{Active, Handoff, Player, Status, Streams, TrackId, tests::tone};
    use crate::diagnostics::log;
    use vibes::config::Config;

    // Logger configuration and its writer are process-wide. Only enable
    // timing in a child with private, disposable state.
    if std::env::var_os("VIBES_TEST_TIMING_CHILD").is_none() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("XDG_STATE_HOME", &root)
            .env("HOME", &root)
            .env("VIBES_TEST_TIMING_CHILD", "1")
            .args([
                "--ignored",
                "--exact",
                std::thread::current().name().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());
        let text = std::fs::read_to_string(root.join("vibes/vibes.log")).unwrap();
        assert!(!text.contains("CANARY") && !text.contains("127.0.0.1") && !text.contains('/'));
        let codes: Vec<_> = text
            .lines()
            .map(|line| {
                let (_, rest) = line.split_once(" component=stream code=").unwrap();
                rest.split_once(" version=").unwrap().0
            })
            .collect();
        assert_eq!(
            &codes[..7],
            [
                "start",
                "intro_ready",
                "decoder_ready",
                "playing",
                "seek",
                "playing",
                "switch"
            ]
        );
        assert!(matches!(
            &codes[7..9],
            ["lookup_ready", "previous_stopped"] | ["previous_stopped", "lookup_ready"]
        ));
        assert_eq!(&codes[9..], ["link_ready", "rate_limited"]);
        assert!(text.contains("ERROR component=stream code=rate_limited "));
        return;
    }

    log::configure(Config::default().logging);
    log::timing("disabled");
    enable_test_timings();
    let mut streams = Streams::default();
    let id = TrackId::parse("CANARY12345".into()).unwrap();
    let intent = Player::local(&[1, 2], true).intent();
    let prepared = complete_track(&mut streams, &id, tone("webm", "libopus", "8"), "matroska");
    let mut active = Active::start_prepared(id.clone(), intent, Handoff::default(), prepared);
    playing(&mut active, intent.generation).await;
    let seek = intent.seek + 1;
    active.send(vibes::playback::Intent {
        seek,
        seconds: 2,
        ..intent
    });
    timeout(Duration::from_secs(5), async {
        while active.update().await.seek != seek {}
    })
    .await
    .unwrap();

    let (listener, mut source) = fixture().await;
    source.url.set_query(Some("private=CANARY"));
    let mut prepared = streams.take(&id);
    prepared.lookup = Some(Box::pin(async move { Ok(Some(source.url)) }));
    let mut next = Active::start_prepared(id, intent, active.replace().await, prepared);
    timeout(Duration::from_secs(5), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        read_request(&mut socket).await;
        socket
            .write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        assert!(matches!(next.update().await.status, Status::Failed(_)));
    })
    .await
    .unwrap();
    next.close().await.unwrap();
    log::flush();
}

#[cfg(target_os = "linux")]
fn enable_test_timings() {
    crate::diagnostics::log::configure(
        vibes::config::Config::parse(include_str!("../../../../examples/playback-timing.toml"))
            .unwrap()
            .logging,
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires host ffmpeg and silent mpv"]
async fn switch_reaps_a_decoder_with_a_pending_reply_before_replacement() {
    use super::super::{Active, Backend, Handoff, Player, Streams, TrackId, tests::tone};
    let mut previous = Backend::spawn(true).await.unwrap();
    previous.init().await.unwrap();
    let child = std::path::PathBuf::from(format!("/proc/{}", previous.pid()));
    // Simulate cancellation after writing a control but before its reply.
    previous.leave_reply_pending().await.unwrap();
    let handoff = Handoff {
        decoder: None,
        closing: Some(tokio::spawn(async move { Some(previous) })),
    };
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let prepared = complete_track(
        &mut Streams::default(),
        &id,
        tone("webm", "libopus", "8"),
        "matroska",
    );
    let intent = Player::local(&[1], true).intent();
    let mut active = Active::start_prepared(id, intent, handoff, prepared);
    playing(&mut active, intent.generation).await;
    assert!(!child.exists());
    active.close().await.unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires host ffmpeg and silent mpv, generates audio in memory"]
async fn clean_end_hands_off_one_decoder_across_formats_and_skip_reaps_it() {
    use super::super::{Active, Handoff, Player, Status, Streams, TrackId, tests::tone};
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
        let prepared = complete_track(&mut streams, &id, tone(container, codec, length), format);
        let intent = player.intent();
        let mut active =
            Active::start_prepared(id, intent, Handoff::from_decoder(decoder.take()), prepared);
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

#[cfg(target_os = "linux")]
fn complete_track(
    streams: &mut super::super::Streams,
    id: &super::super::TrackId,
    prefix: Vec<u8>,
    format: &'static str,
) -> super::super::Preparation {
    let mut prepared = streams.take(id);
    let url = Url::parse("https://example.invalid/audio").unwrap();
    prepared.stream = Some(Stream {
        source: Source {
            url: url.clone(),
            peers: vec![],
            client: None, // A complete song needs no media connection.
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
    prepared
}

#[cfg(target_os = "linux")]
async fn playing(active: &mut super::super::Active, generation: u64) {
    use super::super::Status;
    timeout(Duration::from_secs(5), async {
        loop {
            let update = active.update().await;
            assert_eq!(update.generation, generation);
            match update.status {
                Status::Playing => break,
                Status::Loading | Status::Buffering(_) => (),
                status => panic!("unexpected {status:?}"),
            }
        }
    })
    .await
    .unwrap();
}

#[test]
fn combined_audio_requires_matching_media_headers() {
    for (typ, demux) in [("video/webm", "matroska"), ("video/mp4", "mov")] {
        let link =
            |query: &str| Url::parse(&format!("https://example.invalid/audio?{query}")).unwrap();
        let url = link(&format!("mime={typ}"));
        assert_eq!(media_format(&url, typ), Some(demux));
        assert_eq!(media_format(&url, "audio/webm"), None);
        assert_eq!(media_format(&link(""), typ), None);
        assert_eq!(
            media_format(&link(&format!("mime={typ}&%6dime={typ}")), typ),
            None
        );
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP, ffmpeg and silent mpv"]
async fn combined_mp4_plays_audio_without_saving_video() {
    use super::super::{Active, Handoff, Player, Streams, TrackId};
    use crate::youtube::cache;
    let media = std::process::Command::new("/usr/bin/ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:r=5",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
            "-t",
            "3",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-movflags",
            "frag_keyframe+empty_moov",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(media.status.success());
    let home = tempfile::tempdir().unwrap();
    let path = home
        .path()
        .canonicalize()
        .unwrap()
        .join("youtube/playlists-v1.json");
    let cache = cache::Cache::open(&path, cache::owner("client", "channel")).unwrap();
    let (listener, mut source) = fixture().await;
    source.url.set_query(Some("mime=video%2Fmp4"));
    let mut streams = Streams::default();
    streams.cache = cache.audio().await;
    streams.use_fixture(&source.url);
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let entry = streams.cache.as_ref().unwrap().entry(&id, false);
    let intent = Player::local(&[1], true).intent();
    let mut active = Active::start(&mut streams, id, intent, Handoff::default());
    timeout(Duration::from_secs(8), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        read_request(&mut socket).await;
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\n\r\n",
            media.stdout.len()
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        socket.write_all(&media.stdout).await.unwrap();
        playing(&mut active, intent.generation).await;
    })
    .await
    .unwrap();
    active.close().await.unwrap();
    assert!(entry.position().is_none());
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires ffmpeg and silent mpv"]
async fn saved_audio_plays_without_resolver_or_media_connection() {
    use super::super::{Active, Handoff, Player, Streams, TrackId, tests::tone};
    use crate::youtube::cache;
    let home = tempfile::tempdir().unwrap();
    let path = home
        .path()
        .canonicalize()
        .unwrap()
        .join("youtube/playlists-v1.json");
    let cache = cache::Cache::open(&path, cache::owner("client", "channel")).unwrap();
    let mut streams = Streams::default();
    streams.cache = cache.audio().await;
    let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
    let entry = streams.cache.as_ref().unwrap().entry(&id, false);
    let intent = Player::local(&[1], true).intent();
    let prepared = complete_track(&mut streams, &id, tone("webm", "libopus", "4"), "matroska");
    let mut active = Active::start_prepared(id.clone(), intent, Handoff::default(), prepared);
    playing(&mut active, intent.generation).await;
    timeout(Duration::from_secs(3), async {
        while entry.position().is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    active.close().await.unwrap();
    for _ in 0..5 {
        let mut prepared = streams.take(&id);
        prepared.lookup = Some(Box::pin(async { panic!("cache hit attempted a lookup") }));
        let start = std::time::Instant::now();
        let mut active = Active::start_prepared(id.clone(), intent, Handoff::default(), prepared);
        playing(&mut active, intent.generation).await;
        println!("saved_us={}", start.elapsed().as_micros());
        active.close().await.unwrap();
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires loopback HTTP and silent mpv"]
async fn only_an_unavailable_start_marks_the_track_skippable() {
    use super::super::{Active, Handoff, Player, Status, Streams, TrackId};
    for (status, attempts, skippable) in [(403, 2, true), (429, 1, false)] {
        let (listener, source) = fixture().await;
        let mut streams = Streams::default();
        streams.use_fixture(&source.url);
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut active = Active::start(
            &mut streams,
            id,
            Player::local(&[1, 2], true).intent(),
            Handoff::default(),
        );
        timeout(Duration::from_secs(6), async {
            for _ in 0..attempts {
                let (mut socket, _) = listener.accept().await.unwrap();
                read_request(&mut socket).await;
                socket
                    .write_all(
                        format!("HTTP/1.1 {status} Error\r\nContent-Length: 0\r\n\r\n").as_bytes(),
                    )
                    .await
                    .unwrap();
            }
            while !matches!(active.update().await.status, Status::Failed(_)) {}
        })
        .await
        .unwrap();
        assert_eq!(active.unavailable(), skippable);
        active.close().await.unwrap();
    }
}
