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
        socket.write_all(part).await.unwrap();
    }
}

async fn transition(intro: &[u8], next: &[u8], preload: bool, reuse: bool) -> Duration {
    let (listener, mut source) = fixture().await;
    source
        .url
        .set_query(Some(&format!("clen={}&dur=12", next.len())));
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
        let prepared = if preload {
            Some(source.take().unwrap().preload().await.unwrap())
        } else {
            None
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
                &full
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
            result = play_stream(backend, stream, &mut retries, &mut commands, &events, &full) => panic!("early exit {result:?}"),
            result = rx.wait_for(|u| u.generation == next.generation && u.status == Status::Playing) => {
                result.unwrap();
                start.elapsed()
            }
        };
        print!("intro_us={} ", start.duration_since(playing).as_micros());
        slot.unwrap().close().await.unwrap();
        elapsed
    };
    tokio::select! {
        _ = serve(first, intro, Duration::ZERO) => unreachable!(),
        _ = serve(listener, next, Duration::from_millis(150)) => unreachable!(),
        elapsed = timeout(Duration::from_secs(8), client) => elapsed.unwrap(),
    }
}

#[tokio::test]
#[ignore = "release measurement with generated audio, loopback and silent mpv"]
async fn measure_transitions() {
    let intro = tone("webm", "libopus", "0.75");
    let next = tone("webm", "libopus", "12");
    for _ in 0..5 {
        for (preload, reuse) in [(false, false), (true, false), (false, true), (true, true)] {
            let elapsed = transition(&intro, &next, preload, reuse).await;
            println!(
                "preload={preload} reuse={reuse} transition_us={}",
                elapsed.as_micros()
            );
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
            result = play_stream(backend, stream, &mut retries, &mut commands, &events, &full) => panic!("early exit {result:?}"),
            (peak, started) = sample => println!("bytes={} baseline_kib={baseline} peak_core_delta_kib={} peak_mpv_kib={} peak_combined_delta_kib={} playing_ms={} elapsed_ms={}", bytes.len(), peak.0, peak.1, peak.2, started.as_millis(), start.elapsed().as_millis()),
        }
        slot.unwrap().close().await.unwrap();
    };
    tokio::select! {
        _ = serve(listener, &bytes, Duration::from_millis(150)) => unreachable!(),
        result = timeout(Duration::from_secs(12), client) => result.unwrap(),
    }
}
