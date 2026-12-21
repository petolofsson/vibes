//! Run each measurement in its own release test process, with --ignored --nocapture.
use super::super::super::{
    Backend, Player, Status, Update, play_stream, ready_stream, tests::tone,
};
use super::*;
use std::time::Instant;

async fn decoder() -> Backend {
    let mut backend = Backend::spawn(true).await.unwrap();
    backend.init().await.unwrap();
    backend
}

// One request per connection. Delay the headers to distinguish network time
// from process startup. The generated track stays in the server's allocation.
async fn serve(listener: TcpListener, bytes: &[u8], delay: Duration) {
    serve_ranges(listener, bytes, delay, false).await;
}

async fn serve_ranges(listener: TcpListener, bytes: &[u8], delay: Duration, stall: bool) {
    loop {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        let range = request
            .lines()
            .find_map(|s| s.strip_prefix("range: bytes="))
            .unwrap();
        let (start, end) = range.split_once('-').unwrap();
        let start = start.parse::<usize>().unwrap();
        let end = end.parse::<usize>().unwrap().min(bytes.len() - 1);
        let part = &bytes[start..=end];
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Type: audio/webm\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\n\r\n",
            bytes.len(),
            part.len()
        );
        sleep(delay).await;
        socket.write_all(header.as_bytes()).await.unwrap();
        if stall {
            socket.write_all(&part[..part.len() / 2]).await.unwrap();
            std::future::pending::<()>().await;
        }
        socket.write_all(part).await.unwrap();
    }
}

#[derive(Clone, Copy, Debug)]
enum Opening {
    Cold,
    Ready,
    SlowCold,
    Partial,
}

async fn transition(intro: &[u8], next: &[u8], opening: Opening, reuse: bool) -> Duration {
    let (listener, mut source) = fixture().await;
    source
        .url
        .set_query(Some(&format!("clen={}&dur=18", next.len())));
    let (first, short) = fixture().await;
    let client = async {
        let mut backend = decoder().await;
        let mut player = Player::local(&[1, 2], true);
        let intent = player.intent();
        let (_tx, mut commands) = watch::channel(intent);
        let (events, mut rx) = watch::channel(Update {
            status: Status::Loading,
            ..backend.update(intent)
        });
        let (full, _) = watch::channel(false);
        let mut retries = Retries::default();
        let mut source = Some(source);
        let prepared = match opening {
            Opening::Partial => Some(partial_preload(source.take().unwrap()).await),
            Opening::Ready => Some(
                source
                    .take()
                    .unwrap()
                    .preload(std::future::pending::<()>())
                    .await
                    .unwrap(),
            ),
            Opening::Cold | Opening::SlowCold => None,
        };
        let short = short.open().await.unwrap();
        let first = async {
            rx.wait_for(|u| u.status == Status::Playing).await.unwrap();
            Instant::now()
        };
        let (playing, result) = tokio::join!(
            first,
            play_stream(
                &mut backend,
                short,
                &mut retries,
                &mut commands,
                &events,
                &full,
                None
            )
        );
        result.unwrap();
        let start = Instant::now();
        assert_eq!(events.borrow().status, Status::Ended);
        player.apply(*events.borrow());
        let next = player.intent();
        assert_ne!(intent.generation, next.generation);
        let (_tx, mut commands) = watch::channel(next);
        let open = async {
            match prepared {
                Some(stream) => Ok(stream),
                None => source.unwrap().open().await,
            }
        };
        let pid = backend.pid();
        let mut slot;
        let (backend, stream) = if reuse {
            slot = Some(backend);
            let pair = ready_stream(&mut slot, open).await.unwrap();
            assert_eq!(pair.0.pid(), pid);
            pair
        } else {
            // Previous behavior was sequential teardown, startup and request.
            backend.close().await.unwrap();
            slot = Some(decoder().await);
            (slot.as_mut().unwrap(), open.await.unwrap())
        };
        let elapsed = tokio::select! {
            result = play_stream(backend, stream, &mut retries, &mut commands, &events, &full, None) => panic!("early exit {result:?}"),
            result = rx.wait_for(|u| u.generation == next.generation && u.status == Status::Playing) => {
                result.unwrap();
                start.elapsed()
            }
        };
        print!("intro_us={} ", start.duration_since(playing).as_micros());
        slot.unwrap().close().await.unwrap();
        elapsed
    };
    let slow = matches!(opening, Opening::SlowCold | Opening::Partial);
    let delay = Duration::from_millis(if slow { 800 } else { 150 });
    tokio::select! {
        _ = serve(first, intro, Duration::ZERO) => unreachable!(),
        _ = serve_ranges(listener, next, delay, matches!(opening, Opening::Partial)) => unreachable!(),
        elapsed = timeout(Duration::from_secs(8), client) => elapsed.unwrap(),
    }
}

#[tokio::test]
#[ignore = "release measurement with generated audio, loopback and silent mpv"]
async fn measure_transitions() {
    let intro = tone("webm", "libopus", "0.75");
    let next = tone("webm", "libopus", "18");
    for _ in 0..5 {
        for (preload, reuse) in [(false, false), (true, false), (false, true), (true, true)] {
            let opening = if preload {
                Opening::Ready
            } else {
                Opening::Cold
            };
            let elapsed = transition(&intro, &next, opening, reuse).await;
            println!(
                "preload={preload} reuse={reuse} transition_us={}",
                elapsed.as_micros()
            );
        }
    }
}

#[tokio::test]
#[ignore = "release measurement with generated audio, loopback and silent mpv"]
async fn measure_slow_handoff() {
    let intro = tone("webm", "libopus", "0.75");
    let next = tone("webm", "libopus", "18");
    for _ in 0..5 {
        for opening in [Opening::SlowCold, Opening::Partial] {
            let elapsed = transition(&intro, &next, opening, true).await;
            println!("opening={opening:?} transition_us={}", elapsed.as_micros());
        }
    }
}

fn rss(pid: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

// Keep the fixture allocation constant. Exercise complete transfers, decoding,
// natural EOF, queue advance and the same mpv process across long tracks.
#[tokio::test]
#[ignore = "Linux release measurement with generated audio, loopback and silent mpv"]
async fn measure_long_queue() {
    let realtime = std::env::var("VIBES_TEST_REALTIME").as_deref() == Ok("1");
    let bytes = tone("webm", "libopus", "1800");
    let mut player = Player::local(&[1; 8], true);
    let mut slot = None;
    let mut decoder_pid = None;
    let core = std::process::id();
    let baseline = rss(core);
    let descriptors = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let initial_fds = descriptors();
    let mut warm = None;
    let start = Instant::now();
    println!(
        "realtime={realtime} baseline_kib={baseline} bytes={}",
        bytes.len()
    );
    for index in 0..8 {
        let track_start = Instant::now();
        assert_eq!(player.current(), index);
        let (listener, mut source) = fixture().await;
        source.url.set_query(Some("dur=1800"));
        let client = async {
            let (backend, stream) = ready_stream(&mut slot, source.open()).await.unwrap();
            let pid = backend.pid();
            assert_eq!(*decoder_pid.get_or_insert(pid), pid);
            let mut intent = player.intent();
            if !realtime {
                intent.seconds = 1798;
            }
            let (_tx, mut commands) = watch::channel(intent);
            let (events, rx) = watch::channel(Update {
                seconds: intent.seconds,
                status: Status::Loading,
                ..backend.update(intent)
            });
            let (full, ready) = watch::channel(false);
            let mut retries = Retries::default();
            let mut peak = (0, 0);
            let mut played = false;
            let mut ticks =
                tokio::time::interval(Duration::from_millis(if realtime { 500 } else { 20 }));
            let result = {
                let play = play_stream(
                    backend,
                    stream,
                    &mut retries,
                    &mut commands,
                    &events,
                    &full,
                    None,
                );
                tokio::pin!(play);
                loop {
                    tokio::select! {
                        result = &mut play => break result,
                        _ = ticks.tick() => {
                            peak.0 = peak.0.max(rss(core).saturating_sub(baseline));
                            peak.1 = peak.1.max(rss(pid));
                            played |= rx.borrow().status == Status::Playing;
                        }
                    }
                }
            };
            result.unwrap();
            assert!(played && *ready.borrow());
            assert_eq!(retries.attempts, 0);
            let end = *events.borrow();
            assert_eq!(end.status, Status::Ended);
            player.apply(end);
            peak
        };
        let limit = Duration::from_secs(if realtime { 1860 } else { 45 });
        let peak = tokio::select! {
            _ = serve(listener, &bytes, Duration::from_millis(50)) => unreachable!(),
            result = timeout(limit, client) => result.unwrap(),
        };
        if realtime {
            assert!(track_start.elapsed() >= Duration::from_secs(1798));
        }
        let after = rss(core).saturating_sub(baseline);
        let fds = descriptors();
        println!(
            "track={} peak_core_delta_kib={} peak_mpv_kib={} after_core_delta_kib={} fds={} elapsed_s={}",
            index + 1,
            peak.0,
            peak.1,
            after,
            fds,
            start.elapsed().as_secs()
        );
        // Catch a retained track or leaked descriptors, allowing for the
        // decoder and allocator to warm up on the first two songs.
        if index >= 1 {
            let (base, open) = *warm.get_or_insert((after, fds));
            assert_eq!(fds, open);
            assert!(after.saturating_sub(base) * 1024 < bytes.len() as u64);
        }
    }
    slot.unwrap().close().await.unwrap();
    assert_eq!(descriptors(), initial_fds);
    assert!(!std::path::Path::new(&format!("/proc/{}", decoder_pid.unwrap())).exists());
}

#[tokio::test]
#[ignore = "release measurement with a generated half-hour track, loopback and silent mpv"]
async fn measure_long_buffer() {
    let bytes = tone("webm", "libopus", "1800");
    let (listener, source) = fixture().await;
    let baseline = rss(std::process::id());
    let client = async {
        let start = Instant::now();
        let mut slot = None;
        let (backend, stream) = ready_stream(&mut slot, source.open()).await.unwrap();
        let pid = backend.pid();
        let intent = Player::local(&[1], true).intent();
        let (_tx, mut commands) = watch::channel(intent);
        let (events, mut rx) = watch::channel(Update {
            status: Status::Loading,
            ..backend.update(intent)
        });
        let (full, mut ready) = watch::channel(false);
        let mut retries = Retries::default();
        let sample = async {
            let mut peak = (0, 0, 0);
            let mut started = None;
            let mut ticks = tokio::time::interval(Duration::from_millis(10));
            loop {
                ticks.tick().await;
                let core = rss(std::process::id()).saturating_sub(baseline);
                let mpv = rss(pid);
                peak = (peak.0.max(core), peak.1.max(mpv), peak.2.max(core + mpv));
                let update = *rx.borrow_and_update();
                if update.status == Status::Playing {
                    started.get_or_insert_with(|| start.elapsed());
                }
                if *ready.borrow_and_update() && update.seconds >= 1 {
                    return (peak, started.unwrap());
                }
            }
        };
        tokio::select! {
            result = play_stream(backend, stream, &mut retries, &mut commands, &events, &full, None) => panic!("early exit {result:?}"),
            (peak, started) = sample => println!("bytes={} baseline_kib={baseline} peak_core_delta_kib={} peak_mpv_kib={} peak_combined_delta_kib={} playing_ms={} elapsed_ms={}", bytes.len(), peak.0, peak.1, peak.2, started.as_millis(), start.elapsed().as_millis()),
        }
        slot.unwrap().close().await.unwrap();
    };
    tokio::select! {
        _ = serve(listener, &bytes, Duration::from_millis(150)) => unreachable!(),
        result = timeout(Duration::from_secs(12), client) => result.unwrap(),
    }
}

#[tokio::test]
#[ignore = "release timing with ffmpeg, silent mpv and prepared audio"]
async fn measure_manual_switch() {
    use super::super::super::{Active, Handoff, Streams, TrackId};
    let webm = tone("webm", "libopus", "8");
    let mp4 = tone("mp4", "aac", "8");
    for reuse in [false, true].into_iter().cycle().take(10) {
        let mut streams = Streams::default();
        let mut intent = Player::local(&[1, 2], true).intent();
        let backend = decoder().await;
        let child = std::path::PathBuf::from(format!("/proc/{}", backend.pid()));
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let first = complete_track(&mut streams, &id, webm.clone(), "matroska");
        let mut active =
            Active::start_prepared(id, intent, Handoff::from_decoder(Some(backend)), first);
        playing(&mut active, intent.generation).await;
        let id = TrackId::parse("bZ03x-_9876".into()).unwrap();
        let next = complete_track(&mut streams, &id, mp4.clone(), "mov");
        intent.generation += 1;
        let start = Instant::now();
        let handoff = if reuse {
            active.replace().await
        } else {
            active.close().await.unwrap();
            Handoff::default()
        };
        let mut active = Active::start_prepared(id, intent, handoff, next);
        playing(&mut active, intent.generation).await;
        eprintln!("reuse={reuse} switch_us={}", start.elapsed().as_micros());
        assert_eq!(child.exists(), reuse);
        active.close().await.unwrap();
        assert!(!child.exists());
    }
}
