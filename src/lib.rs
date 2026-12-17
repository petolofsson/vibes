#![forbid(unsafe_code)]

pub mod actions;
pub mod app;
pub mod config;
mod discovery;
pub mod files;
pub mod library;
pub mod lyrics;
pub mod navigation;
pub mod playback;
pub mod provider;
pub mod ui;

use unicode_segmentation::UnicodeSegmentation;

/// Text is data. Never forward a terminal or directional control, even on paste.
pub fn clean(text: &str) -> String {
    sanitized(text, false)
}

/// Keep nonempty display lines. Strip control strings before splitting because
/// an escape sequence (including its payload) can span multiple lines.
pub fn clean_lines(text: &str) -> Vec<String> {
    sanitized(text, true)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Public threads may contain much longer text than a track label.
pub fn clean_comment(text: &str) -> String {
    strip_controls(text, true, 16_384)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn clean_draft(text: &str) -> String {
    strip_controls(text, false, 4096)
        .graphemes(true)
        .take(500)
        .collect()
}

fn sanitized(text: &str, multiline: bool) -> String {
    strip_controls(text, multiline, 1024)
        .graphemes(true)
        .take(160)
        .collect()
}

fn strip_controls(text: &str, multiline: bool, limit: usize) -> String {
    let mut chars = text.chars().take(limit).peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        // Consume whole CSI and control strings, including their payload.
        let control = match c {
            '\x1b' => chars.next(),
            '\u{9b}' => Some('['),
            '\u{9d}' => Some(']'),
            '\u{90}' => Some('P'),
            '\u{98}' => Some('X'),
            '\u{9e}' => Some('^'),
            '\u{9f}' => Some('_'),
            '\n' | '\r' if multiline => {
                out.push('\n');
                continue;
            }
            '\t' if multiline => {
                out.push(' ');
                continue;
            }
            _ if c.is_control()
                || matches!(c as u32, 0x61c | 0x200b | 0x200e..=0x200f | 0x2028..=0x202e | 0x2066..=0x206f | 0xfeff) =>
            {
                None
            }
            _ => {
                out.push(c);
                continue;
            }
        };
        match control {
            Some('[') => {
                chars.find(|ch| ('@'..='~').contains(ch));
            }
            Some(kind @ (']' | 'P' | 'X' | '^' | '_')) => {
                while let Some(ch) = chars.next() {
                    if ch == '\u{9c}'
                        || (kind == ']' && ch == '\x07')
                        || (ch == '\x1b' && chars.next_if_eq(&'\\').is_some())
                    {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
