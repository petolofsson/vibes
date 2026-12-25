//! First launch and interactive setup. Only available sources have hit targets.
use super::{Palette, prompt_border, startup};
use crate::{
    actions::Action::*,
    app::mouse::Feedback,
    config::{Config, files::music::MusicSource},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    widgets::{Block, Widget},
};
use unicode_width::UnicodeWidthStr;

pub const SOURCES: [MusicSource; 3] = [MusicSource::YouTube, MusicSource::Local, MusicSource::Demo];

pub struct Welcome {
    pub selected: usize,
    pub pointer: Feedback<usize>,
    pub message: Option<[&'static str; 2]>,
    pub remember: bool,
}

impl Welcome {
    pub fn draw(&self, buf: &mut Buffer, config: &Config, mono: bool) -> Option<[Rect; 3]> {
        let area = buf.area;
        if area.is_empty() {
            return None;
        }
        let plain = config.ui.plain;
        let p = Palette::new(config.ui.theme, config, mono);
        buf.set_style(area, p.base);
        let key = |action| config.format_key(config.keys.key(action));
        let mut footer = format!(
            "{}/{} move   {} select   {} quit",
            key(Up),
            key(Down),
            key(Open),
            key(Cancel)
        );
        if footer.width() + 4 > usize::from(area.width) {
            footer = format!("{} select  {} quit", key(Open), key(Cancel));
        }
        if footer.width() + 4 > usize::from(area.width) {
            footer = format!("{} select", key(Open));
        }
        let min_width = usize::from(crate::app::MIN_WIDTH).max(footer.width() + 4);
        if usize::from(area.width) < min_width || area.height < 10 {
            buf.set_stringn(
                area.x,
                area.y,
                format!(
                    "Resize to {}x{} or {} quit",
                    crate::app::MIN_WIDTH,
                    crate::app::MIN_HEIGHT,
                    key(Cancel)
                ),
                area.width.into(),
                p.focus,
            );
            return None;
        }

        let tall = area.height >= 17;
        let art = !plain && tall && usize::from(area.width) >= min_width + 34;
        let left = if art { 34 } else { 0 };
        let w = area.width.min(46.max(min_width as u16) + left);
        let h = if tall { 17 } else { 10 };
        let panel = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        Block::bordered()
            .border_set(prompt_border(plain))
            .border_style(p.rule)
            .style(p.panel)
            .render(panel, buf);
        if art {
            startup::artwork(buf, Rect::new(panel.x + 2, panel.y + 1, 32, h - 2), p);
        }
        let x = panel.x + left + 2;
        let y = panel.y;
        let width = w - left - 4;
        let row = |offset| Rect::new(x, y + offset, width, 1);
        let right = |r: Rect, text: &str| r.right() - text.width() as u16;
        let title = if tall { 2 } else { 1 };
        buf.set_string(x, y + title, "vibes", p.focus);
        buf.set_string(x + 8, y + title, "Choose your music source", p.text.bold());
        let mut rows = [Rect::default(); 3];
        for (i, (label, cmd)) in [
            ("YouTube Music", "vibes --youtube"),
            ("Local music", "vibes play --library"),
            ("Demo", "vibes --demo"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = row(if tall { 4 + 2 * i as u16 } else { 2 + i as u16 });
            rows[i] = r;
            let selected = self.selected == i;
            let style = if selected { p.select } else { p.text };
            if selected {
                buf.set_style(r, style);
                buf.set_string(x, r.y, if plain { ">" } else { "›" }, style);
            }
            buf.set_string(x + 2, r.y, label, style);
            buf.set_string(
                right(r, cmd),
                r.y,
                cmd,
                if selected { style } else { p.soft },
            );
            if let Some((target, pressed)) = self.pointer.active()
                && target == i
            {
                p.feedback(buf, r, pressed);
            }
        }
        let spotify = row(if tall { 10 } else { 5 });
        buf.set_string(x + 2, spotify.y, "Spotify (separate)", p.soft);
        buf.set_string(
            right(spotify, "vibes --spotify"),
            spotify.y,
            "vibes --spotify",
            p.soft,
        );
        let [first, second] = self.message.unwrap_or(if self.remember {
            [
                "Vibes reopens your last source.",
                "Run vibes setup to switch.",
            ]
        } else {
            [
                "Source preferences are off.",
                "This choice lasts one session.",
            ]
        });
        buf.set_string(
            x,
            panel.bottom() - if tall { 5 } else { 4 },
            first,
            if self.message.is_some() {
                p.focus
            } else {
                p.soft
            },
        );
        buf.set_string(x, panel.bottom() - if tall { 4 } else { 3 }, second, p.soft);
        buf.set_string(x, panel.bottom() - 2, footer, p.label);
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn chooser_fits_small_windows_and_keeps_selection_independent_of_hover() {
        for (w, h) in [(40, 10), (40, 20), (74, 17), (80, 24), (120, 35)] {
            for plain in [true, false] {
                let mut config = Config::default();
                config.ui.plain = plain;
                for mono in [false, true] {
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                    let welcome = Welcome {
                        selected: 1,
                        pointer: Feedback::Pressed(0),
                        message: None,
                        remember: true,
                    };
                    let rows = welcome.draw(&mut buf, &config, mono).unwrap();
                    let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
                    assert!(text.contains("vibes --youtube") && text.contains("vibes --spotify"));
                    assert!(text.contains("vibes play --library") && text.contains("vibes --demo"));
                    assert_eq!(
                        buf[rows[1].as_position()].symbol(),
                        if plain { ">" } else { "›" }
                    );
                    assert_eq!(buf[rows[0].as_position()].symbol(), " ");
                    assert!(!plain || text.is_ascii());
                    assert!(
                        !mono
                            || buf
                                .content
                                .iter()
                                .all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset)
                    );
                }
            }
        }
    }

    #[test]
    fn clipped_source_choices_cannot_be_activated() {
        let config = Config::parse("schema_version=1\n[keys]\nopen='F4'").unwrap();
        let welcome = Welcome {
            selected: 0,
            pointer: Feedback::Idle,
            message: None,
            remember: false,
        };
        for (w, h) in [(0, 0), (1, 1), (39, 10), (80, 9), (40, 10)] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let rows = welcome.draw(&mut buf, &config, true);
            assert_eq!(rows.is_some(), w == 40 && h == 10);
            if rows.is_some() {
                let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
                assert!(text.contains("F4 select") && text.contains("one session"));
            }
        }
    }
}
