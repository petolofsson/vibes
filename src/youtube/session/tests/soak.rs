//! Exercise the real session, scheduler and decoder without credentials or network services.
use super::*;
use std::{cell::Cell, fs::File, os::unix::fs::FileExt, process::Command, sync::LazyLock};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use url::Url;

const TRACKS: usize = 40;

fn playlist() -> Fake {
    static PAGE: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let items: Vec<_> = (0..TRACKS)
            .map(|i| {
                serde_json::json!({
                    "snippet": {
                        "title": format!("Sample {i:02}"),
                        "resourceId": {"kind":"youtube#video","videoId":format!("sample{i:05}")}
                    }
                })
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({"items":items})).unwrap()
    });
    let mut account = songs(0);
    account.replies[1].2 = Ok(&PAGE);
    account
}

// Keep the fixture out of the measured heap. Only a generated tone ever
// reaches this anonymous temporary file. The player still reads HTTP ranges.
fn fixture(seconds: u64) -> File {
    let file = tempfile::tempfile().unwrap();
    let status = Command::new("/usr/bin/ffmpeg")
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=120",
            "-t",
            &seconds.to_string(),
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
            "-vbr",
            "off",
            "-f",
            "webm",
            "pipe:1",
        ])
        .stdout(file.try_clone().unwrap())
        .status()
        .unwrap();
    assert!(status.success());
    file
}

enum Network<'a> {
    Disconnect,
    Delay(Duration, &'a Cell<usize>),
}

async fn serve(listener: TcpListener, file: File, size: usize, network: Network<'_>) {
    let mut buffer = vec![0; 32768];
    let mut requests = 0;
    let cut = (size / 4).min(512 * 1024);
    loop {
        let (socket, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(socket);
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            assert!(header.len() < 4096 && reader.read_line(&mut header).await.unwrap() > 0);
        }
        let range = header
            .lines()
            .find_map(|s| s.strip_prefix("range: bytes="))
            .unwrap();
        let (first, last) = range.split_once('-').unwrap();
        let mut start = first.parse::<usize>().unwrap();
        let end = (last.parse::<usize>().unwrap() + 1).min(size);
        requests += 1;
        let mut socket = reader.into_inner();
        // Truncate the initial transfer and reject the first resume. Both
        // subsequent requests must start at the exact same missing byte.
        if let Network::Delay(delay, openings) = network {
            if start == 0 {
                openings.set(openings.get() + 1);
            }
            tokio::time::sleep(delay).await;
        } else if requests == 2 || requests == 3 {
            assert_eq!(start, cut);
            if requests == 2 {
                socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
                continue;
            }
            println!("resumed_at={cut}");
        }
        let response = format!(
            "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Type: audio/webm\r\nContent-Range: bytes {start}-{}/{size}\r\nContent-Length: {}\r\n\r\n",
            end - 1,
            end - start
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        let stop = if matches!(network, Network::Disconnect) && requests == 1 {
            cut
        } else {
            end
        };
        while start < stop {
            let count = buffer.len().min(stop - start);
            file.read_exact_at(&mut buffer[..count], start as u64)
                .unwrap();
            socket.write_all(&buffer[..count]).await.unwrap();
            start += count;
        }
    }
}

#[tokio::test]
#[ignore = "Linux release session measurement with loopback HTTP, ffmpeg and silent mpv"]
async fn measure_session() {
    let parameter = |key, default| {
        std::env::var(key)
            .map(|s| s.parse::<u64>().unwrap())
            .unwrap_or(default)
    };
    let seconds = parameter("VIBES_TEST_TRACK_SECONDS", 20);
    let duration = parameter("VIBES_TEST_SESSION_SECONDS", 65);
    assert!((10..=1800).contains(&seconds) && (15..=28800).contains(&duration));
    let fds = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let baseline = fds();
    let file = fixture(seconds);
    let size = file.metadata().unwrap().len() as usize;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let url = Url::parse(&format!(
        "http://{addr}/audio?clen={size}&dur={seconds}&expire=4102444800"
    ))
    .unwrap();
    let config = Config::parse("schema_version=1\n[keys]\nrepeat='F3'").unwrap();
    let mut account = playlist();
    let mut ui = timed_prompt(
        &config,
        [
            (0, Enter),
            (0, Char(' ')),
            (10, F(3)),
            (250, Char('?')),
            (500, Esc),
            (0, Char('/')),
            (0, Char('s')),
            (0, Esc),
            (0, Char('z')),
            (0, Char('z')),
            (duration * 1000, KeyCode::Null),
        ],
    );
    ui.authorized_audio = true;
    ui.prepare_allowed = parameter("VIBES_TEST_INTROS", 1) != 0;
    let mut external = FakePlayer(Status::Opened, vec![]);
    let start = Instant::now();
    let mut count = 0;
    let mut peak = 0;
    let mut decoder = None;
    let mut last_start = start;
    let mut warm_fds = None;
    println!(
        "seconds={seconds} size={size} duration={duration} prepare={}",
        ui.prepare_allowed
    );
    let result = tokio::select! {
        () = serve(listener, file, size, Network::Disconnect) => unreachable!(),
        exit = ui.play_session(&mut account, &mut external, |streams, track, intent, handoff| {
            assert_eq!(track.as_str(), format!("sample{:05}", count % TRACKS));
            let open = fds();
            if count > 0 {
                let pid = handoff.decoder_pid().expect("missing decoder at natural end");
                assert_eq!(*decoder.get_or_insert(pid), pid);
                assert!(last_start.elapsed().as_secs().abs_diff(seconds) <= 2);
                if count >= 2 {
                    assert_eq!(*warm_fds.get_or_insert(open), open);
                }
            }
            last_start = Instant::now();
            let ready = streams.use_fixture(&url);
            assert!(ready <= 8 * 1024 * 1024);
            peak = peak.max(ready);
            count += 1;
            println!("start={count} elapsed_ms={} intros={ready} fds={open}", start.elapsed().as_millis());
            Active::start(streams, track, intent, handoff)
        }) => exit.unwrap(),
    };
    let elapsed = last_start.elapsed().as_secs();
    let progress = ui.active.as_ref().map(|active| *active.observer().borrow());
    ui.stop_audio().await.unwrap();
    assert!(start.elapsed().as_secs() >= duration);
    if elapsed >= 3 && elapsed + 2 < seconds {
        let update = progress.expect("playback stopped before exit");
        assert_eq!(update.status, vibes::playback::Status::Playing);
        assert!(
            u64::from(update.seconds).abs_diff(elapsed) <= 2,
            "{update:?}"
        );
        println!("playing_at={}", update.seconds);
    }
    assert_eq!(result, Exit::Close);
    assert!(account.replies.is_empty() && external.1.is_empty());
    if duration >= seconds + 3 {
        assert!(count >= 2);
        assert_eq!(peak > 0, ui.prepare_allowed);
    }
    assert!(
        last_start.elapsed().as_secs() <= seconds + 2,
        "playback stalled"
    );
    if let Some(pid) = decoder {
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    }
    assert_eq!(fds(), baseline);
    assert!(rendered(ui.screen.backend()).contains("Sample"));
    println!("closed_after_ms={}", start.elapsed().as_millis());
}

#[tokio::test]
#[ignore = "Linux player controls, delayed loopback HTTP, ffmpeg and silent mpv"]
async fn measure_session_switches() {
    use tokio::{
        sync::mpsc::unbounded_channel,
        time::{sleep, timeout},
    };
    use vibes::playback::Status as Playback;

    let file = fixture(20);
    let size = file.metadata().unwrap().len() as usize;
    let config = Config::parse("schema_version=1").unwrap();
    // Pair each early skip with the same input and no speculative work.
    for prepare in [false, true].into_iter().cycle().take(10) {
        let openings = Cell::new(0);
        let network = Network::Delay(Duration::from_millis(100), &openings);
        let openings = &openings;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = Url::parse(&format!(
            "http://{addr}/audio?clen={size}&dur=20&expire=4102444800"
        ))
        .unwrap();
        let (keys, input) = unbounded_channel::<KeyCode>();
        let events = stream::unfold(input, |mut input| async move {
            let code = input.recv().await?;
            Some((Ok(Event::Key(KeyEvent::from(code))), input))
        });
        let mut ui = prompt_with_events(&config, Box::pin(events));
        ui.authorized_audio = true;
        ui.prepare_allowed = prepare;
        let mut account = playlist();
        let mut external = FakePlayer(Status::Opened, vec![]);
        let (starts, mut started) = unbounded_channel();
        let session = ui.play_session(
            &mut account,
            &mut external,
            |streams, track, intent, handoff| {
                streams.use_fixture(&url);
                let ready = streams.has_intro(&track);
                let active = Active::start(streams, track.clone(), intent, handoff);
                starts.send((track, ready, active.observer())).unwrap();
                active
            },
        );
        let control = async move {
            keys.send(Enter).unwrap();
            for (index, case, key, delay) in [
                (0, "cold", ' ', 50),
                (1, "skip", 'E', 100),
                (2, "prepared", 'E', 1100),
            ] {
                sleep(Duration::from_millis(delay)).await;
                if index == 1 {
                    assert_eq!(openings.get(), if prepare { 2 } else { 1 });
                }
                let start = Instant::now();
                keys.send(Char(key)).unwrap();
                let (track, ready, mut updates) = started.recv().await.unwrap();
                assert_eq!(track.as_str(), format!("sample{index:05}"));
                if index != 1 {
                    assert_eq!(ready, index == 2);
                }
                let mut current = *updates
                    .wait_for(|u| {
                        matches!(
                            u.status,
                            Playback::Playing | Playback::Failed(_) | Playback::Ended
                        )
                    })
                    .await
                    .unwrap();
                assert_eq!(current.status, Playback::Playing);
                let elapsed = start.elapsed().as_micros();
                if index == 1 {
                    assert_eq!(openings.get(), 2, "duplicate opening range on skip");
                }
                if !prepare {
                    if index == 1 {
                        println!("case=uncached playing_us={elapsed}");
                        break;
                    }
                    continue;
                }
                println!("case={case} playing_us={elapsed}");
                if index == 2 {
                    for (case, key, seconds) in [("forward", 'D', 5), ("back", 'A', 0)] {
                        sleep(Duration::from_millis(100)).await;
                        let start = Instant::now();
                        keys.send(Char(key)).unwrap();
                        current = *updates.wait_for(|u| u.seek != current.seek).await.unwrap();
                        assert_eq!(current.status, Playback::Playing);
                        assert!(current.seconds.abs_diff(seconds) <= 1);
                        println!("case={case} playing_us={}", start.elapsed().as_micros());
                    }
                }
            }
        };
        let trial = async {
            tokio::select! {
                () = serve(listener, file.try_clone().unwrap(), size, network) => unreachable!(),
                result = async { tokio::join!(session, control) } => result.0.unwrap(),
            }
        };
        assert_eq!(
            timeout(Duration::from_secs(15), trial).await.unwrap(),
            Exit::Close
        );
        ui.stop_audio().await.unwrap();
        assert!(account.replies.is_empty() && external.1.is_empty());
    }
}
