use super::*;
use crate::app::browse::Entry;

impl Screen<'_> {
    pub(super) fn left_sidebar(&mut self, x: u16, w: u16) {
        let a = self.app;
        self.sidebar_surface(x, w, Pane::Browse);
        let top = a.frame_top() + 2;
        let bottom = a.frame_bottom(self.area.height);
        let height = usize::from(bottom - top);
        let count = a.browse_len();
        let music = a.music_page().is_some();
        let spaced = !music && a.wide();
        let offset = a
            .browse
            .saturating_sub(height / 2)
            .min(count.saturating_sub(height));
        let width = w - u16::from(count > height);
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
                Entry::Command(Recommendations) if music && i > 0 && height >= count + 2 => {
                    self.line(x + 1, y, w - 2);
                    y += 2;
                }
                _ => {}
            }
            if y >= bottom {
                break;
            }
            self.hit(x, y, width, Target::Row(Pane::Browse, i));
            let selected = i == a.browse && a.focus == Pane::Browse;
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
                        x + 1,
                        y,
                        1,
                        marker,
                        if selected { ink } else { self.p.soft },
                    );
                    ink = ink.bold();
                    3
                }
                Entry::Section(..) => 4,
                Entry::Command(_) | Entry::Playlist(_) => {
                    if !music && title.width() > usize::from(width - 2) {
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
    }
}
