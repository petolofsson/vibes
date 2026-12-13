use std::{
    fs::File,
    io::{self, Read},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::Path,
};
use vibes::files;

pub const MPV: &str = "/usr/bin/mpv";

pub fn available() -> bool {
    cfg!(target_os = "linux")
        && Path::new("/proc/self/fd").is_dir()
        && Path::new(MPV).ancestors().all(|path| {
            path.symlink_metadata().is_ok_and(|m| {
                m.uid() == 0
                    && m.mode() & 0o022 == 0
                    && m.mode() & 0o111 != 0
                    && if path == Path::new(MPV) {
                        m.is_file()
                    } else {
                        m.is_dir()
                    }
            })
        })
}

pub struct Media {
    file: File,
    pub is_pipe: bool,
    pub format: &'static str,
}

impl Media {
    pub fn pipe(format: &'static str) -> io::Result<(Self, tokio::net::unix::pipe::Sender)> {
        let (writer, reader) = tokio::net::unix::pipe::pipe()?;
        Ok((
            Self {
                file: reader.into_blocking_fd()?.into(),
                is_pipe: true,
                format,
            },
            writer,
        ))
    }

    // Pin the checked inode until mpv has opened it. Never send the original path.
    pub fn location(&self) -> String {
        format!("/proc/{}/fd/{}", std::process::id(), self.file.as_raw_fd())
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let (_, mut file) = files::regular(path)?;
        let mut h = [0; 12];
        file.read_exact(&mut h)?;
        let format = match &h[..4] {
            b"RIFF" if &h[8..] == b"WAVE" => "wav",
            b"fLaC" => "flac",
            b"OggS" => "ogg",
            _ if h.starts_with(b"ID3")
                || (h[0] == 0xff && h[1] & 0xe6 == 0xe2 && h[2] & 0x0c != 0x0c) =>
            {
                "mp3"
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(Self {
            file,
            format,
            is_pipe: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn only_direct_regular_audio_files() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let audio = dir.path().join("audio");
        let link = dir.path().join("link.wav");
        fs::write(&audio, b"RIFF....WAVE").unwrap();
        symlink(&audio, &link).unwrap();
        assert!(Media::open(&link).is_err());
        assert!(Media::open(dir.path()).is_err());
        let media = Media::open(&audio).unwrap();
        assert_eq!(media.format, "wav");
        assert!(!media.location().contains("audio"));
        fs::rename(&audio, dir.path().join("old")).unwrap();
        fs::write(&audio, b"#EXTM3U\nfile:///bad").unwrap();
        assert!(Media::open(&audio).is_err());
        #[cfg(target_os = "linux")]
        assert_eq!(fs::read(media.location()).unwrap(), b"RIFF....WAVE");
    }
}
