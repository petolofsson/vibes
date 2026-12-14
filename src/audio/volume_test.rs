//! Exercise the real control path without sending a signal to an audio device.
use super::*;
use std::fs;
use vibes::playback::Player;

#[tokio::test]
#[ignore = "requires system mpv and its PCM test output"]
async fn decoded_volume_transitions() -> io::Result<()> {
    timeout(Duration::from_secs(12), measure()).await?
}

async fn measure() -> io::Result<()> {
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
    let initial = player.intent();
    backend.load(Media::open(&input)?, 0, initial).await?;
    backend.control(initial, None).await?;
    tokio::time::sleep(Duration::from_millis(450)).await;
    player.adjust_volume(1);
    let next = player.intent();
    backend.control(next, Some(initial)).await?;
    tokio::time::sleep(Duration::from_millis(450)).await;
    player.adjust_volume(-2);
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
                .iter()
                .position(|v| (v - target).abs() < 1e-5)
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
