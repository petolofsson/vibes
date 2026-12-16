use super::*;
use crate::app::browse::Entry;

impl Screen<'_> {
    /// Return the first row for the Search editor, excluding any scrollbar.
    pub(super) fn left_sidebar(&mut self, x: u16, w: u16) -> Rect {
        let a = self.app;
        self.sidebar_surface(x, w, Pane::Browse);
        let top = a.frame_top() + 2;
        let bottom = a.frame_bottom(self.area.height);
        let height = usize::from(bottom - top);
        let count = a.browse_len();
        let music = a.music_page().is_some();
        let spaced = !music && height >= count + 10;
        let editing = a.inline_search().is_some();
        let cursor = if editing { 0 } else { a.browse };
        let offset = cursor
            .saturating_sub(height / 2)
            .min(count.saturating_sub(height));
        let width = w - u16::from(count > height);
        // Decorations never take space from destinations or count as scroll positions.
        let headings = 1 + usize::from(a.browse_entry(1) == Some(Entry::Group(0)));
        let show_titles = music && height >= count + headings;
        let gap = u16::from(height >= count + headings * 3);
        let mut y = top + u16::from(spaced);
        for i in offset..(offset + height).min(count) {
            let Some(entry) = a.browse_entry(i) else {
                break;
            };
            match entry {
                Entry::Playlist(0) if spaced => {
                    self.line(x + 1, y + 2, w - 2);
                    self.put(x + 2, y + 3, 12, "SAVED", self.p.soft.bold());
                    y += 5;
                }
                Entry::Command(Queue) if spaced => y += 3,
                _ if spaced && i > 0 && a.browse_entry(i - 1) == Some(Entry::Command(Queue)) => {
                    y += 1
                }
                Entry::Group(0) | Entry::Command(Recommendations) if show_titles => {
                    let label = if entry == Entry::Group(0) {
                        "BROWSE"
                    } else {
                        "MIXES"
                    };
                    let rule = 4 + label.len() as u16;
                    y += gap;
                    self.put(x + 3, y, width - 3, label, self.p.marked);
                    self.line(x + rule, y, width - rule - 1);
                    y += 1 + gap;
                }
                _ => {}
            }
            if y >= bottom {
                break;
            }
            self.hit(x, y, width, Target::Row(Pane::Browse, i));
            let selected = !editing && i == a.browse && a.focus == Pane::Browse;
            let mut ink = self.p.text;
            if selected {
                ink = self.p.select;
                self.fill(x, y, width, 1, ink);
                self.row_cursor(x, y);
            } else if entry == Entry::Command(MusicSearch)
                && let Some(bg) = surface::tint(self.p.panel.bg, self.p.bar.bg, 3)
            {
                self.fill(x, y, width, 1, Style::new().bg(bg));
            } else if !music && i == a.browse {
                self.put(x, y, 1, self.glyph("*", "·"), self.p.marked);
                ink = ink.bold();
            }
            let title = a.browse_title(i);
            let indent = match entry {
                Entry::Group(group) => {
                    let marker = if a.expanded_group() == Some(group) {
                        self.glyph("v", "▾")
                    } else {
                        self.glyph(">", "▸")
                    };
                    self.put(
                        x + 1,
                        y,
                        1,
                        marker,
                        if selected { ink } else { self.p.soft },
                    );
                    ink = ink.bold();
                    3
                }
                Entry::Section(..) => 5,
                Entry::Command(_) if music => 3,
                Entry::Command(_) | Entry::Playlist(_) => {
                    if title.width() > usize::from(width - 2) {
                        1
                    } else {
                        2
                    }
                }
            };
            self.clipped(x + indent, y, width - indent, &title, ink);
            y += 1;
        }
        self.scrollbar(x + w - 1, top, height, offset, count, Some(Pane::Browse));
        Rect::new(x, top, width, 1)
    }

    pub(super) fn browse_search(&mut self, field: Rect, text: &str) {
        // Just like the popup, only the close control accepts clicks while editing.
        self.hits.clear();
        let Rect { x, y, width, .. } = field;
        let ink = self.p.select;
        self.clear(x, y, width, 1, ink);
        let tail = input_tail(text, width - 8);
        self.put(
            x + 1,
            y,
            1,
            if tail.len() < text.len() {
                self.glyph("<", "…")
            } else {
                ">"
            },
            ink,
        );
        self.put(x + 3, y, width - 7, format!("{tail}_"), ink);
        self.put(field.right() - 3, y, 3, self.glyph("[x]", "[×]"), ink);
        self.hit(field.right() - 3, y, 3, Target::Close);
    }
}
