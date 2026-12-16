use super::*;
use crate::navigation::SearchTab;

impl Screen<'_> {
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
