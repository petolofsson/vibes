use super::*;
use crate::navigation::SearchTab;

const CATALOG_HINT: &str = "Song, artist or album";

#[derive(Clone, Copy)]
pub(super) enum SearchField {
    Catalog,
    Filter(Option<usize>),
    Playlist(usize),
    Help(usize),
}

impl Screen<'_> {
    /// Return the text row inside the outline, or the whole field in compact mode.
    pub(super) fn search_band(&mut self, mut b: Rect, selected: bool) -> (Rect, Style) {
        if b.height == 3 {
            self.clear(b.x, b.y, b.width, b.height, self.p.panel);
            self.frame(b.x, b.y, b.width, b.height);
            b = b.inner(ratatui::layout::Margin::new(1, 1));
        }
        let mut band = self.p.panel;
        if selected {
            band = self.p.select;
        } else if let Some(bg) = surface::tint(band.bg, self.p.bar.bg, 3) {
            band = band.bg(bg);
        }
        self.clear(b.x, b.y, b.width, 1, band);
        let accent = if selected { band } else { self.p.focus };
        let icon = if self.app.config.ui.nerd_font {
            "\u{f002}"
        } else {
            "⌕"
        };
        self.put(b.x + 1, b.y, 1, self.glyph("/", icon), accent);
        (b, accent)
    }

    pub(super) fn find_hint(&self) -> &'static str {
        self.glyph("Action or key...", "Action or key…")
    }

    pub(super) fn search_key(&mut self, x: u16, y: u16, key: &str) {
        let w = key.width() as u16 + 2;
        if !self.plain
            && let Some(bg) = surface::tint(self.p.panel.bg, self.p.marked.fg, 1)
        {
            self.put(x, y, w, format!(" {key} "), self.p.text.bg(bg));
        } else {
            self.put(x, y, w, format!("[{key}]"), self.p.marked);
        }
    }

    pub(super) fn search_prompt(&mut self, b: Rect, selected: bool) {
        let (b, accent) = self.search_band(b, selected);
        if selected {
            self.row_cursor(b.x, b.y);
        }
        self.clipped(
            b.x + 3,
            b.y,
            b.width.saturating_sub(3),
            MusicSearch.label(),
            accent,
        );
        let key = self.keycap(MusicSearch);
        let w = key.width() as u16 + 2;
        let style = if selected { accent } else { self.p.soft };
        let mut end = b.right() - u16::from(b.width > 10 + w);
        if !key.is_empty() && b.width >= 10 + w {
            self.search_key(end - w, b.y, &key);
            end -= w + 1;
        }
        let room = end.saturating_sub(b.x + 10);
        if room >= CATALOG_HINT.width() as u16 {
            self.put(b.x + 10, b.y, room, CATALOG_HINT, style);
        }
    }

    pub(super) fn search_field(&mut self, b: Rect, kind: SearchField, text: &str, inline: bool) {
        let (label, hint, matches) = match kind {
            SearchField::Catalog => (MusicSearch.label(), CATALOG_HINT, None),
            SearchField::Filter(count) => ("Filter", "Type to filter", count),
            SearchField::Help(count) => ("Find", self.find_hint(), Some(count)),
            SearchField::Playlist(count) => ("Filter", "Playlist name", Some(count)),
        };
        let (b, accent) = self.search_band(b, false);
        let mut left = b.x + 3;
        let mut right = b.right() - u16::from(b.width > 14);
        // Dialogs already have a close button in their title bar.
        if inline {
            right -= 3;
            self.put(right, b.y, 3, self.glyph("[x]", "[×]"), self.p.soft);
            self.hit(right, b.y, 3, Target::Close);
            right -= u16::from(b.width >= 20);
        }
        // Keep the draft and cursor visible before spending cells on metadata.
        let wide = right.saturating_sub(left) >= 20;
        if wide {
            self.put(left, b.y, 6, label, accent);
            left += if matches!(kind, SearchField::Help(_)) {
                6
            } else {
                7
            };
            if let Some(n) = matches {
                let noun = if n == 1 { "match" } else { "matches" };
                let summary = format!("{} {n} {noun}", self.glyph("|", "│"));
                let w = summary.width() as u16;
                if right - left >= w + 16 && text.width() + 2 <= usize::from(right - left - w) {
                    self.put(right - w, b.y, w, summary, self.p.soft);
                    right -= w + 1;
                }
            }
        }
        let room = right.saturating_sub(left);
        let tail = input_tail(text, room.saturating_sub(1));
        if tail.len() < text.len() {
            self.put(b.x + 1, b.y, 1, self.glyph("<", "…"), accent);
        }
        if text.is_empty() && !wide && room >= 8 {
            self.put(left, b.y, room, format!("{label} _"), accent);
        } else if text.is_empty() {
            self.put(left, b.y, 1, self.glyph("|", "│"), accent);
            self.clipped(
                left + 2,
                b.y,
                room.saturating_sub(2),
                if wide { hint } else { label },
                self.p.soft,
            );
        } else {
            self.put(left, b.y, room, format!("{tail}_"), self.p.text);
        }
    }

    pub(super) fn search_tabs(&mut self, left: u16, y: u16, width: u16) {
        let v = self.app.list_view();
        let active = v.search_tab;
        let labels = v.search_tabs().map(|t| t.label().len()).sum::<usize>();
        let gaps = v.search_tabs().count() - 1;
        let counts = v
            .search_tabs()
            .skip(1)
            .map(|t| 2 + v.search_counts[t as usize].ilog10() as usize)
            .sum::<usize>();
        let room = usize::from(width);
        if labels + gaps > room {
            let prev = self.glyph("<", "‹");
            let next = self.glyph(">", "›");
            let right = left + width - 1;
            self.put(left, y, 1, prev, self.p.focus);
            self.hit(left, y, 2, Target::SearchTab(v.adjacent_tab(false)));
            self.put(right, y, 1, next, self.p.focus);
            self.hit(right - 1, y, 2, Target::SearchTab(v.adjacent_tab(true)));
            let label = format!("{} {}", active.label(), v.search_counts[active as usize]);
            let label = if label.len() + 4 <= room {
                &label
            } else {
                active.label()
            };
            self.clipped(left + 2, y, width.saturating_sub(4), label, self.p.marked);
            return;
        }
        let show_counts = labels + gaps + counts <= room;
        let sep = if labels + gaps * 3 + if show_counts { counts } else { 0 } <= room {
            " | "
        } else {
            "|"
        };
        let used = labels + gaps * sep.len() + if show_counts { counts } else { 0 };
        let mut x = left + ((room - used) / 2) as u16;
        for tab in v.search_tabs() {
            if tab != SearchTab::All {
                self.put(x, y, sep.len() as u16, sep, self.p.soft);
                x += sep.len() as u16;
            }
            let mut label = tab.label().to_string();
            if show_counts && tab != SearchTab::All {
                label.push_str(&format!(" {}", v.search_counts[tab as usize]));
            }
            let w = label.len() as u16;
            self.put(
                x,
                y,
                w,
                label,
                if tab == active {
                    self.p.marked.bold()
                } else {
                    self.p.soft
                },
            );
            self.hit(x, y, w, Target::SearchTab(tab));
            x += w;
        }
    }

    pub(super) fn search_section(&mut self, left: u16, y: u16, width: u16, tab: SearchTab) {
        let v = self.app.list_view();
        let label = if tab == SearchTab::All {
            let Some(page) = self.app.music_page() else {
                return;
            };
            let kind = page.search_tab(v.rows[0]);
            let name = kind.label().trim_end_matches('s');
            if width < 23 {
                format!("TOP  /  {name}")
            } else {
                format!("TOP RESULT  /  {name}")
            }
        } else {
            self.hit(left, y, width, Target::SearchTab(tab));
            format!(
                "{}  {} {}",
                tab.label().to_uppercase(),
                v.search_counts[tab as usize],
                self.glyph(">", "›")
            )
        };
        let offset = label.width() as u16 + 1;
        self.put(left, y, width, label, self.p.focus);
        if width > offset {
            self.line(left + offset, y, width - offset);
        }
    }
}
