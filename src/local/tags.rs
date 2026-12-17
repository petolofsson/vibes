//! Best-effort indexing. Read a bounded prefix, never follow embedded links.
use std::{io::Read, path::Path};
use vibes::{clean, navigation::Tags};

pub(super) fn read(path: &Path) -> Tags {
    let mut tags = Tags::default();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    if let Some((artist, rest)) = stem.split_once(" - ") {
        tags.artist = clean(artist);
        if let Some((album, _)) = rest.split_once(" - ") {
            tags.album = clean(album);
        }
    }
    let mut bytes = Vec::new();
    if let Ok((_, file)) = vibes::files::regular(path)
        && file.take(64 * 1024).read_to_end(&mut bytes).is_ok()
    {
        parse(&bytes, &mut tags);
    }
    tags
}
fn le(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}
fn field(data: &mut &[u8]) -> Option<String> {
    let len = le(data)? as usize;
    let (field, rest) = data.get(4..)?.split_at_checked(len)?;
    *data = rest;
    Some(String::from_utf8_lossy(field).into_owned())
}
fn comments(mut data: &[u8], tags: &mut Tags) -> Option<()> {
    field(&mut data)?;
    let count = le(data)?;
    data = data.get(4..)?;
    for _ in 0..count.min(128) {
        let field = field(&mut data)?;
        if let Some((key, value)) = field.split_once('=') {
            if key.eq_ignore_ascii_case("artist") {
                tags.artist = clean(value);
            }
            if key.eq_ignore_ascii_case("album") {
                tags.album = clean(value);
            }
        }
    }
    Some(())
}
fn size(bytes: &[u8], syncsafe: bool) -> Option<usize> {
    bytes.iter().try_fold(0usize, |n, &byte| {
        if syncsafe && byte >= 128 {
            return None;
        }
        Some((n << if syncsafe { 7 } else { 8 }) + usize::from(byte))
    })
}
fn parse(bytes: &[u8], tags: &mut Tags) -> Option<()> {
    match bytes.get(..4)? {
        b"RIFF" if bytes.get(8..12)? == b"WAVE" => {
            let mut chunks = bytes.get(12..)?;
            let mut rate = 0;
            loop {
                let len = le(chunks.get(4..)?)?;
                match chunks.get(..4)? {
                    b"fmt " if len >= 12 => rate = le(chunks.get(16..)?)?,
                    b"data" => {
                        tags.duration = len.checked_div(rate);
                        break;
                    }
                    _ => {}
                }
                chunks = chunks.get(
                    8usize
                        .checked_add(len as usize)?
                        .checked_add((len % 2) as usize)?..,
                )?;
            }
        }
        b"fLaC" => {
            let mut data = bytes.get(4..)?;
            loop {
                let kind = *data.first()?;
                let len = size(data.get(1..4)?, false)?;
                let (block, rest) = data.get(4..)?.split_at_checked(len)?;
                match kind & 127 {
                    0 => {
                        let bits = u64::from_be_bytes(block.get(10..18)?.try_into().ok()?);
                        let samples = bits & 0xfffffffff;
                        if samples != 0 {
                            tags.duration = samples.checked_div(bits >> 44).map(|d| d as u32);
                        }
                    }
                    4 => return comments(block, tags),
                    _ => {}
                }
                if kind & 128 != 0 {
                    break;
                }
                data = rest;
            }
        }
        b"OggS" => {
            for marker in [&b"OpusTags"[..], &b"\x03vorbis"[..]] {
                if let Some(at) = bytes.windows(marker.len()).position(|w| w == marker) {
                    return comments(&bytes[at + marker.len()..], tags);
                }
            }
        }
        [b'I', b'D', b'3', version @ (3 | 4)] => {
            let len = size(bytes.get(6..10)?, true)?;
            let mut data = bytes.get(10..(10 + len).min(bytes.len()))?;
            while let Some(header) = data.get(..10) {
                let n = size(&header[4..8], *version == 4)?;
                if n == 0 {
                    break;
                }
                let (field, rest) = data.get(10..)?.split_at_checked(n)?;
                data = rest;
                if !matches!(&header[..4], b"TPE1" | b"TALB" | b"TLEN") {
                    continue;
                }
                let text = match field[0] {
                    0 => field[1..].iter().copied().map(char::from).collect(),
                    3 => String::from_utf8_lossy(&field[1..]).into_owned(),
                    1 | 2 => {
                        let little = field[1..].starts_with(&[255, 254]);
                        let chars: Vec<_> = field[1..]
                            .chunks_exact(2)
                            .map(|p| {
                                if little {
                                    u16::from_le_bytes([p[0], p[1]])
                                } else {
                                    u16::from_be_bytes([p[0], p[1]])
                                }
                            })
                            .collect();
                        String::from_utf16_lossy(&chars)
                    }
                    _ => continue,
                };
                let value = clean(text.trim_matches(['\0', '\u{feff}']));
                match &header[..4] {
                    b"TPE1" => tags.artist = value,
                    b"TALB" => tags.album = value,
                    _ => tags.duration = value.parse::<u32>().ok().map(|ms| ms / 1000),
                }
            }
        }
        _ => {}
    }
    Some(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncated_headers_and_escaped_metadata() {
        let mut tags = Tags::default();
        for bytes in [
            &b"ID3\x03\0\0\0\0\0\x10TPE1\0\0\0\x06\0\0\x03A\x1b[2J"[..],
            b"OggSOpusTags\0\0\0\0\x01\0\0\0\x09\0\0\0ALBUM=Sun",
        ] {
            for n in 0..=bytes.len() {
                parse(&bytes[..n], &mut tags);
            }
        }
        assert_eq!(tags.artist, "A");
        assert_eq!(tags.album, "Sun");
    }
}
