use super::*;
use crate::app::browse::Entry;

impl Screen<'_> {
    /// Return the bounds for the Search editor, excluding any scrollbar.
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
        // Use the blank row above Search for the top edge. Keep every
        // destination reachable when the rail is full or scrolled.
        let framed = music && height >= 9 && count != height;
        let visible = height - usize::from(framed && offset == 0);
        let width = w - u16::from(count > height);
        let field = if framed {
            Rect::new(x, top - 1, width, 3)
        } else {
            Rect::new(x, top, width, 1)
        };
        let indent = 3 + u16::from(framed);
        // Decorations never take space from destinations or count as scroll positions.
        let headings = 1 + usize::from(a.browse_entry(2) == Some(Entry::Group(0)));
        let show_titles = music && visible >= count + headings;
        let gap = u16::from(visible >= count + headings * 3);
        let mut y = top + u16::from(spaced);
        for i in offset..(offset + visible).min(count) {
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
                    let rule = indent + 1 + label.len() as u16;
                    y += gap;
                    self.put(x + indent, y, width - indent, label, self.p.marked);
                    self.line(x + rule, y, width - rule - 1);
                    y += 1 + gap;
                }
                _ => {}
            }
            if y >= bottom {
                break;
            }
            let selected = !editing && i == a.browse && a.focus == Pane::Browse;
            if entry == Entry::Command(MusicSearch) {
                if !editing {
                    self.hit_area(field, Target::Row(Pane::Browse, i));
                    self.search_prompt(field, selected);
                }
                y = field.bottom();
                continue;
            }
            self.hit(x, y, width, Target::Row(Pane::Browse, i));
            let mut ink = self.p.text;
            if selected {
                ink = self.p.select;
                self.fill(x, y, width, 1, ink);
                self.row_cursor(x, y);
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
                        x + indent - 2,
                        y,
                        1,
                        marker,
                        if selected { ink } else { self.p.soft },
                    );
                    ink = ink.bold();
                    indent
                }
                Entry::Section(..) => indent + 2,
                Entry::Command(_) if music => indent,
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
        self.row_scrollbar(
            Rect::new(x + w - 1, top, 1, height as u16),
            offset,
            count,
            visible,
            Some(Pane::Browse),
        );
        field
    }

    pub(super) fn browse_search(&mut self, field: Rect, text: &str) {
        // Just like the popup, only the close control accepts clicks while editing.
        self.hits.clear();
        self.search_field(field, search::SearchField::Catalog, text, true);
    }
}
