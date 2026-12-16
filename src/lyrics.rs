//! Timed or plain lyrics for one track. File reads require an explicit path.
use std::{
    io::{self, Read},
    path::Path,
};

const BYTES: usize = 65536;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;
#[derive(Debug, Clone)]
pub struct Sheet {
    pub lines: Vec<(Option<u32>, String)>,
    pub alternate: Option<Vec<String>>,
}

impl Sheet {
    pub(crate) fn demo() -> Self {
        Self {
            lines: crate::provider::LYRICS
                .iter()
                .map(|&(s, t)| (Some(s), t.into()))
                .collect(),
            alternate: None,
        }
    }
    pub fn read(path: &Path, alternate: Option<&Path>) -> io::Result<Self> {
        let lines = read_lines(path)?;
        let alternate = alternate
            .map(|p| {
                let other = read_lines(p)?;
                if !lines.iter().map(|l| l.0).eq(other.iter().map(|l| l.0)) {
                    return Err(io::Error::from(INVALID));
                }
                Ok(other.into_iter().map(|l| l.1).collect())
            })
            .transpose()?;
        Ok(Self { lines, alternate })
    }
    pub fn timed(&self) -> bool {
        self.lines.first().is_some_and(|l| l.0.is_some())
    }
}

fn read_lines(path: &Path) -> io::Result<Vec<(Option<u32>, String)>> {
    let timed = match path.extension().and_then(|s| s.to_str()) {
        Some("lrc") => true,
        Some("txt") => false,
        _ => return Err(INVALID.into()),
    };
    let (_, file) = crate::files::regular(path)?;
    let mut raw = String::new();
    file.take(BYTES as u64 + 1).read_to_string(&mut raw)?;
    if raw.len() > BYTES {
        return Err(INVALID.into());
    }
    let mut rows = Vec::new();
    let mut previous = None;
    for line in crate::strip_controls(&raw, true, BYTES)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (when, text) = if timed {
            let (stamp, text) = line
                .strip_prefix('[')
                .and_then(|s| s.split_once(']'))
                .ok_or(INVALID)?;
            if ["ar:", "ti:", "al:", "by:", "length:"]
                .iter()
                .any(|key| stamp.starts_with(key))
            {
                continue;
            }
            let sec = timestamp(stamp).ok_or(INVALID)?;
            if previous.is_some_and(|p| p > sec) || text.starts_with('[') {
                return Err(INVALID.into());
            }
            previous = Some(sec);
            (Some(sec), text.trim())
        } else {
            (None, line)
        };
        if text.is_empty() {
            continue;
        }
        if rows.len() == 512 || text.len() > 1024 {
            return Err(INVALID.into());
        }
        let clean = crate::clean(text);
        if clean.len() != text.len() {
            return Err(INVALID.into());
        }
        rows.push((when, clean));
    }
    if rows.is_empty() {
        return Err(INVALID.into());
    }
    Ok(rows)
}

// Align with the player's one-second time base.
fn timestamp(text: &str) -> Option<u32> {
    let (minutes, rest) = text.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let seconds = if let Some((s, f)) = rest.split_once('.') {
        if f.len() > 3 || !digits(f) {
            return None;
        }
        s
    } else {
        rest
    };
    if minutes.len() > 3 || !digits(minutes) || seconds.len() != 2 || !digits(seconds) {
        return None;
    }
    let seconds = seconds.parse::<u32>().ok()?;
    (seconds < 60).then_some(minutes.parse::<u32>().ok()? * 60 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn explicit_lyrics_boundaries_and_alternate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("song.lrc");
        let alt = root.join("alt.lrc");
        fs::write(&file, "[00:02.30]one\n[00:09]two").unwrap();
        fs::write(&alt, "[00:02]uno\n[00:09]dos").unwrap();
        let sheet = Sheet::read(&file, Some(&alt)).unwrap();
        assert_eq!(sheet.lines[0].0, Some(2));
        assert_eq!(sheet.alternate.unwrap()[1], "dos");
        fs::write(&alt, "[00:03]uno").unwrap();
        assert!(Sheet::read(&file, Some(&alt)).is_err());
        for text in [
            "[00:60]bad",
            "[00:02]later\n[00:01]earlier",
            "[01:0]short",
            "[00:03.1234]long",
        ] {
            fs::write(&file, text).unwrap();
            assert!(Sheet::read(&file, None).is_err());
        }
        let plain = root.join("song.txt");
        fs::write(&plain, "first\x1b]0;hidden\nmore\x07\nsecond").unwrap();
        let sheet = Sheet::read(&plain, None).unwrap();
        assert!(!sheet.timed());
        assert_eq!(
            sheet.lines,
            vec![(None, "first".to_string()), (None, "second".to_string())]
        );
        let link = root.join("link.txt");
        symlink(&plain, &link).unwrap();
        assert!(Sheet::read(&link, None).is_err());
        fs::write(&plain, "line\n".repeat(513)).unwrap();
        assert!(Sheet::read(&plain, None).is_err());
        fs::write(&plain, "a".repeat(BYTES + 1)).unwrap();
        assert!(Sheet::read(&plain, None).is_err());
    }
}
