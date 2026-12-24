//! Only the tap is downmixed. The original frames continue to the gain filter.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    task::JoinHandle,
};
use vibes::playback::Levels;

pub(super) const TAP: &str = "@levels:lavfi=[asplit[main][tap];\
    [tap]aformat=sample_rates=16000:channel_layouts=mono,asetnsamples=n=1600,asplit=3[l][m][h];\
    [l]lowpass=f=220[a];[m]highpass=f=220,lowpass=f=2200[b];[h]highpass=f=2200[c];\
    [a][b][c]join=inputs=3:channel_layout=3.0:map=0.0-FL|1.0-FR|2.0-FC,\
    ametadata=mode=delete,astats=metadata=1:reset=1:measure_perchannel=RMS_level:measure_overall=none,\
    ametadata=mode=print:file=/dev/fd/1:direct=1,anullsink;[main]anull]";

#[derive(Default)]
struct Parser {
    frame: Option<Levels>,
    band: usize,
}

impl Parser {
    fn line(&mut self, line: &[u8]) -> Option<Levels> {
        let mut frame = self.frame.take();
        let line = std::str::from_utf8(line).ok()?;
        if line.starts_with("frame:") {
            let time = line.split_once("pts_time:")?.1.trim().parse::<f64>().ok()?;
            if (0.0..=u32::MAX as f64 / 1000.0).contains(&time) {
                self.frame = Some(Levels {
                    millis: (time * 1000.0).round() as u32,
                    bands: [0; 3],
                });
                self.band = 0;
            }
            return None;
        }
        let sample = frame.as_mut()?;
        let key = [
            "lavfi.astats.1.RMS_level=",
            "lavfi.astats.2.RMS_level=",
            "lavfi.astats.3.RMS_level=",
        ][self.band];
        let db = line.strip_prefix(key)?.trim().parse::<f32>().ok()?;
        if db.is_nan() || db > 24.0 {
            return None;
        }
        sample.bands[self.band] = ((db + 55.0) * 2.0).clamp(0.0, 100.0) as u8;
        self.band += 1;
        if self.band == 3 {
            return frame;
        }
        self.frame = frame;
        None
    }
}

#[derive(Default)]
struct Window(VecDeque<Levels>);
impl Window {
    fn push(&mut self, sample: Levels) {
        if self.0.back().is_some_and(|s| s.millis >= sample.millis) {
            self.0.clear();
        }
        if self.0.len() == 32 {
            self.0.pop_front();
        }
        self.0.push_back(sample);
    }
    fn at(&self, position: f64) -> Option<Levels> {
        let now = (position * 1000.0).round() as u32;
        self.0
            .iter()
            .rev()
            .copied()
            .find(|s| now.checked_sub(s.millis).is_some_and(|age| age < 200))
    }
}

pub(super) struct Tap {
    pub enabled: bool,
    frames: Arc<Mutex<Window>>,
    reader: JoinHandle<()>,
}
impl Drop for Tap {
    fn drop(&mut self) {
        self.reader.abort();
    }
}
impl Tap {
    pub fn new(mut output: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let frames = Arc::new(Mutex::new(Window::default()));
        let target = frames.clone();
        // Drain independently of control RPCs. Paused and disabled filters emit nothing.
        let reader = tokio::spawn(async move {
            let mut parser = Parser::default();
            let mut block = [0; 1024];
            let mut line = [0; 128];
            let mut len = 0;
            while let Ok(n @ 1..) = output.read(&mut block).await {
                for &byte in &block[..n] {
                    if byte == b'\n' {
                        if let Some(sample) = parser.line(line.get(..len).unwrap_or_default())
                            && let Ok(mut window) = target.lock()
                        {
                            window.push(sample);
                        }
                        len = 0;
                    } else if len < line.len() {
                        line[len] = byte;
                        len += 1;
                    } else {
                        len = line.len() + 1;
                    }
                }
            }
        });
        Self {
            enabled: false,
            frames,
            reader,
        }
    }
    pub fn reset(&self) {
        if let Ok(mut window) = self.frames.lock() {
            window.0.clear();
        }
    }
    pub fn at(&self, position: f64) -> Option<Levels> {
        if !self.enabled {
            return None;
        }
        self.frames.lock().ok()?.at(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_only_complete_ordered_frames() {
        let mut p = Parser::default();
        for bad in [
            b"pts_time:NaN".as_slice(),
            b"pts_time:inf",
            b"pts_time:-1",
            b"pts_time:0",
        ] {
            assert!(p.line(b"frame:1 pts_time:1").is_none());
            assert!(p.line(b"lavfi.astats.1.RMS_level=-10").is_none());
            assert!(p.line(bad).is_none());
            assert!(p.line(b"lavfi.astats.2.RMS_level=-20").is_none());
            assert!(p.line(b"lavfi.astats.3.RMS_level=-30").is_none());
        }
        for bad in [
            b"frame:2 pts_time:NaN".as_slice(),
            b"frame:2 pts_time:-1",
            b"frame:2 pts_time:1e20",
        ] {
            p.line(bad);
            assert!(p.frame.is_none());
        }
        p.line(b"frame:3  pts:1600   pts_time:0.1");
        p.line(b"lavfi.astats.1.RMS_level=-inf");
        p.line(b"lavfi.astats.2.RMS_level=-30");
        assert_eq!(
            p.line(b"lavfi.astats.3.RMS_level=-2"),
            Some(Levels {
                millis: 100,
                bands: [0, 50, 100]
            })
        );
    }

    #[test]
    fn window_never_plays_ahead_or_repeats_old_samples_after_a_seek() {
        let mut w = Window::default();
        let push = |w: &mut Window, millis| {
            w.push(Levels {
                millis,
                bands: [1, 2, 3],
            })
        };
        for i in 1..=50 {
            push(&mut w, i * 100);
        }
        assert_eq!(w.0.len(), 32);
        assert!(w.at(1.899).is_none());
        assert_eq!(w.at(4.099).unwrap().millis, 4000);
        assert!(w.at(5.2).is_none());
        push(&mut w, 500);
        assert!(w.at(4.0).is_none());
        assert_eq!(w.at(0.5).unwrap().millis, 500);
    }
}
