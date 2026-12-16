use super::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    net::{TcpListener, TcpStream, unix::pipe},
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
    assert_eq!(range_total("bytes 0-9/10", 0, 10), Ok(10));
    assert_eq!(range_total("bytes 4-9/10", 4, 6), Ok(10));
    assert_eq!(
        range_total("bytes 0-10485759/10485765", 0, WINDOW),
        Ok(WINDOW + 5)
    );
    assert_eq!(
        range_total("bytes 10485760-10485764/10485765", WINDOW, 5),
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
        assert_eq!(range_total(header, 4, 6), Err(BAD_RANGE));
    }
    assert_eq!(range_total("bytes 4-9/10", 4, 5), Err(BAD_RANGE));
    assert_eq!(
        range_total("bytes 0-10485759/134217729", 0, WINDOW),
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

// Exercise the real HTTP reader and the same Unix pipe used by mpv. Only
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

async fn interrupted(second: &str) -> (Result<(), Error>, Vec<u8>) {
    let (listener, source) = fixture().await;
    let server = async {
        let first = "206 Partial Content\r\nContent-Range: bytes 0-9/10\r\nContent-Length: 10\r\nETag: \"a\"\r\n\r\nabcd";
        for (index, response) in [first, second].into_iter().enumerate() {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_request(&mut socket).await;
            if index == 0 {
                assert!(request.contains("range: bytes=0-10485759\r\n"));
                assert!(!request.contains("if-range:"));
            } else {
                assert!(request.contains("range: bytes=4-9\r\n"));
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
        let (writer, mut reader) = pipe::pipe().unwrap();
        let mut resumed = false;
        let result = stream.feed(writer, &mut resumed).await;
        assert!(resumed);
        let mut bytes = vec![];
        reader.read_to_end(&mut bytes).await.unwrap();
        (result, bytes)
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
    let (result, bytes) = interrupted(
        "307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 6\r\n\r\nstuvwx",
    )
    .await;
    assert_eq!(bytes, b"abcd");
    assert_eq!(
        recovery.refresh(result.unwrap_err()),
        Err(("link_moved", "Audio link moved. Retry track"))
    );
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn disconnect_resumes_at_first_missing_byte_on_same_pipe() {
    let (result, bytes) = interrupted(concat!(
        "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\n",
        "Content-Length: 6\r\nETag: \"a\"\r\n\r\nefghij"
    ))
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(bytes, b"abcdefghij");
}

#[tokio::test]
#[ignore = "requires loopback HTTP"]
async fn refuses_duplicate_or_changed_audio_and_bounds_retries() {
    for (response, expected, body) in [
        (
            "200 OK\r\nContent-Length: 10\r\n\r\nabcdefghij",
            Refresh("range_ignored", "Audio source needs restarting"),
            "abcd",
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"b\"\r\n\r\nefghij",
            Refresh("source_changed", "Audio source changed"),
            "abcd",
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 3-9/10\r\nContent-Length: 7\r\n\r\ndefghij",
            BAD_RANGE,
            "abcd",
        ),
        (
            "403 Forbidden\r\nContent-Length: 0\r\n\r\n",
            Refresh("link_denied", "Audio link denied or expired"),
            "abcd",
        ),
        (
            "429 Too Many Requests\r\nContent-Length: 0\r\n\r\n",
            Stop("rate_limited", "Audio rate limited. Try later"),
            "abcd",
        ),
        (
            "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"a\"\r\n\r\nef",
            Retry("connection_lost", "Audio connection lost"),
            "abcdef",
        ),
    ] {
        let (result, bytes) = interrupted(response).await;
        assert_eq!(result, Err(expected));
        assert_eq!(bytes, body.as_bytes());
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
    let (writer, reader) = pipe::pipe().unwrap();
    let client = async {
        let stream = source.open().await.unwrap();
        assert_eq!(stream.format(), "mov");
        let mut resumed = false;
        stream.feed(writer, &mut resumed).await.unwrap();
        assert!(!resumed);
    };
    let consume = async {
        let mut head = reader.take(WINDOW);
        let count = tokio::io::copy(&mut head, &mut tokio::io::sink())
            .await
            .unwrap();
        assert_eq!(count, WINDOW);
        let mut tail = vec![];
        head.into_inner().read_to_end(&mut tail).await.unwrap();
        assert_eq!(tail, b"final");
    };
    timeout(Duration::from_secs(8), async {
        tokio::join!(server, client, consume)
    })
    .await
    .unwrap();
}
