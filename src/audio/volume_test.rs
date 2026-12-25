//! Exercise the real control path without sending a signal to an audio device.
use super::*;
use std::fs;
use vibes::playback::Player;

#[tokio::test]
#[ignore = "requires system mpv and its PCM test output"]
async fn decoded_volume_transitions() -> io::Result<()> {
    timeout(Duration::from_secs(12), measure([80, 83, 77])).await?
}

#[tokio::test]
#[ignore = "requires system mpv and its PCM test output"]
async fn decoded_exact_low_percentages() -> io::Result<()> {
    timeout(Duration::from_secs(12), measure([10, 5, 2])).await?
}

async fn measure([first, second, third]: [u8; 3]) -> io::Result<()> {
    let dir = tempfile::tempdir_in(".")?;
    let input = dir.path().join("input.wav");
    let output = dir.path().canonicalize()?.join("out.pcm");
    // Constant half-scale PCM makes every change in gain measurable.
    let bytes = 48000_u32 * 2 * 6;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48000_u32.to_le_bytes());
    wav.extend(96000_u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    wav.extend([0, 64].repeat(48000 * 4));
    // Reverse the polarity at the seek target to distinguish post-seek audio.
    wav.extend([0, 192].repeat(48000 * 2));
    fs::write(&input, wav)?;

    let mut backend = Backend::start(true)?;
    backend.init().await?;
    for cmd in [
        json!(["set_property", "ao-pcm-file", output]),
        json!(["set_property", "ao-pcm-waveheader", false]),
        json!(["set_property", "audio-format", "float"]),
        json!(["set_property", "ao", "pcm"]),
        json!(["af", "add", "lavfi=[asetnsamples=n=480,arealtime]"]),
    ] {
        backend.rpc(cmd).await?;
    }
    let mut player = Player::local(&[1], true);
    player.set_volume(first);
    let initial = player.intent();
    backend.load(Media::open(&input)?, 0, initial).await?;
    backend.control(initial, None).await?;
    tokio::time::sleep(Duration::from_millis(450)).await;
    player.set_volume(second);
    let next = player.intent();
    backend.control(next, Some(initial)).await?;
    tokio::time::sleep(Duration::from_millis(450)).await;
    player.set_volume(third);
    let lower = player.intent();
    backend.control(lower, Some(next)).await?;
    tokio::time::sleep(Duration::from_millis(450)).await;
    let seek = Intent {
        seek: lower.seek + 1,
        seconds: 4,
        ..lower
    };
    backend.control(seek, Some(lower)).await?;
    while !backend.observed.ended {
        backend.event().await?;
    }
    backend.close().await?;
    let levels: Vec<_> = fs::read(output)?
        .chunks_exact(4)
        .map(|s| f64::from(f32::from_ne_bytes(s.try_into().expect("float sample"))) * 2.0)
        .collect();
    let mut start = 0;
    for intent in [initial, next, lower] {
        let target = intent.volume.gain();
        let end = start
            + levels[start..]
                .windows(2400)
                .position(|samples| samples.iter().all(|v| (v - target).abs() < 1e-5))
                .expect("settled gain");
        if start > 0 {
            let largest = levels[start..=end]
                .windows(2)
                .map(|p| (p[1] - p[0]).abs())
                .fold(0.0, f64::max);
            eprintln!(
                "Largest gain change per sample {largest:.8} for a change of {:.8}",
                target - levels[start]
            );
            assert!(largest < 0.001);
        }
        start = end;
    }
    let after_seek = levels
        .iter()
        .position(|v| *v < -0.0001)
        .expect("audio after seek");
    assert!(after_seek > start);
    // Allow 50 ms for the ramp, then require 50 ms at the chosen level.
    assert!(
        levels[after_seek + 2400..after_seek + 4800]
            .iter()
            .all(|v| (v + lower.volume.gain()).abs() < 1e-5)
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires system mpv with null output and lavfi"]
async fn levels_follow_the_decoder_clock() -> io::Result<()> {
    timeout(Duration::from_secs(12), check_levels()).await?
}

async fn check_levels() -> io::Result<()> {
    let dir = tempfile::tempdir_in(".")?;
    let input = dir.path().join("bands.wav");
    let mut wav = b"RIFF".to_vec();
    let bytes = 48000_u32 * 2 * 6;
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48000_u32.to_le_bytes());
    wav.extend(96000_u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    for hz in [80., 900., 5200., 0., 80., 900.] {
        for i in 0..48000 {
            let time = f64::from(i) / 48000.;
            let decay = if hz == 80. { (-time * 3.).exp() } else { 1. };
            let signal = (std::f64::consts::TAU * hz * time).sin() * decay;
            wav.extend(((signal * 24000.) as i16).to_le_bytes());
        }
    }
    fs::write(&input, wav)?;
    let mut backend = Backend::start(true)?;
    backend.init().await?;
    let mut player = Player::local(&[1], true);
    player.effects.mode = true;
    let mut intent = player.intent();
    backend.load(Media::open(&input)?, 0, intent).await?;
    backend.control(intent, None).await?;
    let mut seen = [false; 6];
    while !backend.observed.ended {
        backend.event().await?;
        let pos = backend.observed.position;
        let update = backend.update(intent);
        if let Some(levels) = update.levels {
            let t = levels.millis as usize;
            assert!((0.0..0.201).contains(&(pos + 0.0005 - t as f64 / 1000.)));
            if (100..800).contains(&(t % 1000)) && t < 6000 {
                let i = t / 1000;
                let [low, mid, high] = levels.bands;
                assert!(
                    match i {
                        0 | 4 => low > mid && low > high,
                        1 | 5 => mid > low && mid > high,
                        2 => high > low && high > mid,
                        _ => levels.bands == [0; 3],
                    },
                    "{levels:?}"
                );
                seen[i] = true;
            }
        }
        if pos > 0.45 && intent.seek == 0 {
            let next = Intent {
                seek: 1,
                seconds: 2,
                ..intent
            };
            backend.control(next, Some(intent)).await?;
            intent = next;
        } else if pos > 3.4 && intent.analyze && pos < 4. && !intent.paused {
            let pause = Intent {
                paused: true,
                ..intent
            };
            backend.control(pause, Some(intent)).await?;
            assert!(backend.update(pause).levels.is_none());
            let off = Intent {
                analyze: false,
                ..intent
            };
            backend.control(off, Some(pause)).await?;
            assert!(!backend.tap.enabled);
            intent = off;
        } else if pos > 4. && !intent.analyze {
            let on = Intent {
                analyze: true,
                ..intent
            };
            backend.control(on, Some(intent)).await?;
            intent = on;
        }
    }
    backend.close().await?;
    assert_eq!(seen, [true, false, true, true, true, true]);
    Ok(())
}
