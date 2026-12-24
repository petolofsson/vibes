//! One playbar preference shared by in-app players. Never persist Vibes Mode.
use super::{PathBuf, io, read, state_dir, write_atomic};
use crate::{actions::Action, app::App, playback::MeterStyle};

pub struct Store(PathBuf);

impl Store {
    pub fn for_player(app: &App) -> Option<Self> {
        if !app.supported(Action::Meter) || app.config.keys.aliases(Action::Meter).is_empty() {
            return None;
        }
        Some(Self(state_dir()?.join("audio-meter")))
    }

    pub fn load(&self) -> io::Result<Option<MeterStyle>> {
        match read(&self.0, true) {
            Ok(data) => match data.as_str() {
                "off\n" => Ok(Some(MeterStyle::Off)),
                "spectrum\n" => Ok(Some(MeterStyle::Spectrum)),
                "echo\n" => Ok(Some(MeterStyle::Echo)),
                "tide\n" => Ok(Some(MeterStyle::Tide)),
                _ => Err(io::ErrorKind::InvalidData.into()),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, style: MeterStyle) -> io::Result<()> {
        let previous = self.load()?;
        if previous == Some(style) {
            return Ok(());
        }
        let value = match style {
            MeterStyle::Off => "off\n",
            MeterStyle::Spectrum => "spectrum\n",
            MeterStyle::Echo => "echo\n",
            MeterStyle::Tide => "tide\n",
        };
        write_atomic(&self.0, value.as_bytes(), previous.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };

    #[test]
    fn only_known_styles_replace_a_private_meter_preference() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().canonicalize().unwrap().join("vibes/audio-meter");
        let store = Store(path.clone());
        assert_eq!(store.load().unwrap(), None);
        for style in [
            MeterStyle::Spectrum,
            MeterStyle::Echo,
            MeterStyle::Tide,
            MeterStyle::Off,
        ] {
            store.save(style).unwrap();
            assert_eq!(Store(path.clone()).load().unwrap(), Some(style));
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o077, 0);
        }
        fs::write(&path, "unknown").unwrap();
        assert!(store.save(MeterStyle::Off).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "unknown");
        let link = Store(path.with_file_name("link"));
        symlink(&path, &link.0).unwrap();
        assert!(link.load().is_err() && link.save(MeterStyle::Echo).is_err());
    }
}
