//! Bounded demo frame history. Only fixed-size, content-free values cross this boundary.
use std::{
    collections::VecDeque,
    io::{self, Write},
    path::PathBuf,
};
use vibes::{
    app::{App, Layer},
    navigation::Pane,
    ui::Surfaces,
};

const CAPACITY: usize = 256;
const OUTPUT_LIMIT: usize = 64 * 1024;

#[derive(Debug)]
enum Overlay {
    None,
    Edit,
    Quit,
    Playlist,
    Help,
    Theme,
    Preview,
}

struct Frame {
    width: u16,
    height: u16,
    mask: u8,
    focus: Pane,
    overlay: Overlay,
    generation: u64,
    seek: u64,
}
const _: () = assert!(size_of::<Frame>() <= 64);

pub(crate) struct Trace {
    path: PathBuf,
    frames: VecDeque<Frame>,
    overwritten: u64,
}

impl Trace {
    pub(crate) fn demo() -> Option<Self> {
        std::env::var_os("VIBES_TRACE").map(|path| Self::new(path.into()))
    }

    fn new(path: PathBuf) -> Self {
        Self {
            path,
            frames: VecDeque::with_capacity(CAPACITY),
            overwritten: 0,
        }
    }

    pub(crate) fn record(&mut self, app: &App, surfaces: Surfaces) {
        if self.frames.len() == CAPACITY {
            self.frames.pop_front();
            self.overwritten = self.overwritten.saturating_add(1);
        }
        let intent = app.player.intent();
        self.frames.push_back(Frame {
            width: app.width,
            height: app.height,
            mask: u8::from(surfaces.browse.is_some())
                | (u8::from(surfaces.info.is_some()) << 1)
                | (u8::from(surfaces.player.is_some()) << 2)
                | (u8::from(surfaces.dialog.is_some()) << 3),
            focus: app.focus,
            overlay: match app.layer {
                None => Overlay::None,
                Some(Layer::Edit(..)) => Overlay::Edit,
                Some(Layer::ConfirmQuit(..)) => Overlay::Quit,
                Some(Layer::Playlists(..)) => Overlay::Playlist,
                Some(Layer::Help(..)) => Overlay::Help,
                Some(Layer::Themes(..)) => Overlay::Theme,
                Some(Layer::Preview(..)) => Overlay::Preview,
            },
            generation: intent.generation,
            seek: intent.seek,
        });
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        let mut data = Vec::new();
        writeln!(data, "v1 overwritten {}", self.overwritten)?;
        for (i, f) in self.frames.iter().enumerate() {
            writeln!(
                data,
                "frame {} {} {} {} {:?} {:?} {} {}",
                self.overwritten.saturating_add(i as u64),
                f.width,
                f.height,
                f.mask,
                f.focus,
                f.overlay,
                f.generation,
                f.seek
            )?;
        }
        if data.len() > OUTPUT_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        vibes::files::create_private(&self.path)?.write_all(&data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    use vibes::app::{Editor, SearchPlacement};

    #[test]
    fn trace_wraps_and_serializes_only_the_allowed_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("trace");
        let mut trace = Trace::new(path.clone());
        let mut app = App::music(Default::default(), true);
        app.notice = "PRIVATE title /path token https://example.invalid".into();
        app.layer = Some(Layer::Edit(
            Editor::MusicSearch(SearchPlacement::Popup),
            "PRIVATE query".into(),
            0,
        ));
        app.player.status = vibes::playback::Status::Failed("PRIVATE decoder output");
        for i in 0..300 {
            app.resize(120 + i, 35);
            trace.record(&app, Surfaces::default());
        }
        assert!(!path.exists());
        trace.finish().unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        let data = fs::read_to_string(&path).unwrap();
        assert!(data.len() <= OUTPUT_LIMIT);
        let mut lines = data.lines();
        assert_eq!(lines.next(), Some("v1 overwritten 44"));
        let intent = app.player.intent();
        for i in 44..300 {
            assert_eq!(
                lines.next().unwrap(),
                format!(
                    "frame {i} {} 35 0 List Edit {} {}",
                    120 + i,
                    intent.generation,
                    intent.seek
                )
            );
        }
        assert_eq!(lines.next(), None);
        assert!(Trace::new(path.clone()).finish().is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), data);
    }
}
