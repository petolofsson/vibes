use super::*;
use crate::app::info::wrap;
mod comments;
mod tracks;

use crate::app::info::INFO_WIDTH as MIN_WIDTH;

impl Screen<'_> {
    fn info_tabs(&mut self, left: u16, y: u16, pane: Pane) {
        let tabs = [
            ("Lyrics", Lyrics, Pane::Lyrics),
            ("Comments", Comments, Pane::Comments),
            ("Related", Related, Pane::Related),
            ("Queue", Queue, Pane::Queue),
        ];
        let gap = " | ";
        if self.app.focus == pane && (self.plain || self.p.select.bg.is_none()) {
            self.put(left - 1, y, 1, self.cursor(), self.p.cursor);
        }
        let mut x = left;
        for (name, action, which) in tabs {
            if !self.app.supported(action) {
                continue;
            }
            if x > left {
                self.put(x, y, gap.len() as u16, gap, self.p.soft);
                x += gap.len() as u16;
            }
            let style = if pane != which {
                self.p.soft
            } else if self.app.focus == which {
                self.p.marked.underlined()
            } else if self.p.select.bg.is_some() {
                self.p.marked
            } else {
                self.p.label.underlined()
            };
            self.button(x, y, name, action, style);
            x += name.len() as u16;
        }
    }

    pub(super) fn right_sidebar(&mut self, pane: Pane) {
        let a = self.app;
        let p = self.p;
        let body = a.info_body(pane);
        let x = body.x - 2;
        let w = body.width + 4;
        let start = a.frame_top() + 1;
        let roomy_header = self.area.height >= 20;
        let tabs = if roomy_header {
            start + 1
        } else {
            a.frame_top()
        };
        let top = if roomy_header { tabs + 2 } else { start };
        let end = x + w - 1;
        let left = x + 2;
        let queue = pane == Pane::Queue;
        let y = body.y;
        let bottom = body.bottom();
        let available = body.height;
        self.sidebar_surface(x, w, pane);
        // At the minimum terminal width (40) use one less cell of left padding.
        self.info_tabs(left - u16::from(w < MIN_WIDTH), tabs, pane);
        if roomy_header {
            self.line(left, y - if queue { 1 } else { 2 }, w - 4);
        }
        if queue {
            let count = a.player.queue().len();
            let tracks = if count == 1 {
                "1 track".into()
            } else {
                format!("{count} tracks")
            };
            let count_x = end - 1 - tracks.len() as u16;
            let rule = y - 1;
            self.put(count_x - 1, rule, 1, " ", p.soft);
            self.put(count_x, rule, tracks.len() as u16, tracks, p.soft);
            if a.player.shuffled() || a.player.repeat != crate::playback::Repeat::Off {
                self.put(
                    left,
                    rule,
                    count_x - left - 1,
                    format!(
                        "{}Repeat {:?} ",
                        if a.player.shuffled() { "Mix  " } else { "" },
                        a.player.repeat
                    ),
                    p.playing,
                );
            }
        } else {
            let id = a.side_id();
            let reserve = if pane == Pane::Related { 0 } else { 11 };
            if id == 0 && a.music_page().is_some() {
                self.put(left, top, w - 4 - reserve, "Select a song", p.soft);
            } else {
                self.clipped(
                    left,
                    top,
                    w - 4 - reserve,
                    &a.title_of(Item::Track(id)),
                    p.text.bold(),
                );
            }
        }
        match pane {
            Pane::Queue => self.queue_rows(body),
            Pane::Related => self.related_rows(body),
            Pane::Comments => self.comment_rows(body, top),
            Pane::Lyrics => {
                let id = a.side_id();
                let Some(sheet) = a.sheet() else {
                    if a.music_page().is_some() && id != 0 {
                        let mut row = y;
                        let mut prefix = format!("{} ", self.keycap(Open));
                        if a.offer_online_lyrics() {
                            let online = format!("{prefix}YouTube Music lyrics");
                            self.put(left, row, w - 4, &online, p.focus);
                            self.hit(
                                left,
                                row,
                                (online.width() as u16).min(w - 4),
                                Target::OnlineLyrics,
                            );
                            prefix.clear();
                            row += 1;
                        } else if let Some(status) = a.lyric_status()
                            && available > 1
                        {
                            self.put(left, row, w - 4, status, p.soft);
                            row += 1;
                        }
                        if row >= bottom {
                            return;
                        }
                        let label = format!("{prefix}Load .lrc or .txt");
                        self.put(left, row, w - 4, &label, p.focus);
                        self.hit(
                            left,
                            row,
                            (label.width() as u16).min(w - 4),
                            Target::LyricFile,
                        );
                    } else if id != 0 {
                        self.put(left, y, w - 3, "No lyrics for this track", p.soft);
                    }
                    return;
                };
                let follow = if a.alternate {
                    "Alternate"
                } else if !sheet.timed() {
                    "Text"
                } else if a.lyric.is_none() {
                    "Follow on"
                } else {
                    "Follow off"
                };
                self.put(
                    end - 10,
                    top,
                    10,
                    follow,
                    if a.lyric.is_some() { p.soft } else { p.playing },
                );
                if sheet.timed() {
                    self.hit(end - 10, top, 10, Target::Info(pane, Follow));
                }
                self.lyric_rows(body, sheet);
            }
            _ => {}
        }
    }
}

// One logical selection can occupy several screen rows. Keep scroll targets
// in item coordinates so an expanded card never makes a scrollbar overshoot.
fn start_for(count: usize, selected: usize, height: usize, expanded: usize) -> usize {
    let slots = height.saturating_sub(expanded).saturating_add(1);
    selected
        .saturating_sub((slots / 2).min(3))
        .min(count.saturating_sub(slots))
}

impl Screen<'_> {
    fn info_scroll(&mut self, body: Rect, start: usize, count: usize, extra: usize, pane: Pane) {
        let h = usize::from(body.height);
        let visible = h.saturating_sub(extra).max(1);
        self.row_scrollbar(
            Rect::new(body.right() + 1, body.y, 1, body.height),
            start,
            count,
            visible,
            Some(pane),
        );
    }

    fn lyric_rows(&mut self, body: Rect, sheet: &crate::lyrics::Sheet) {
        let a = self.app;
        let p = self.p;
        let active = a.active_line();
        let count = sheet.lines.len();
        let selected = a.lyric.unwrap_or(active).min(count.saturating_sub(1));
        let text = |i: usize| {
            sheet
                .alternate
                .as_ref()
                .filter(|_| a.alternate)
                .and_then(|lines| lines.get(i))
                .unwrap_or(&sheet.lines[i].1)
                .as_str()
        };
        let Some((when, _)) = sheet.lines.get(selected) else {
            return;
        };
        let h = body.height as usize;
        let lines = wrap(
            text(selected),
            body.width - if when.is_some() { 7 } else { 0 },
        );
        let gap = usize::from(h >= lines.len() + 7);
        let start = selected.saturating_sub(3.min(h.saturating_sub(lines.len() + gap * 2) / 2));
        let mut y = body.y;
        for (i, (when, _)) in sheet.lines.iter().enumerate().skip(start) {
            let chosen = i == selected;
            if chosen {
                y += gap as u16;
            }
            if y >= body.bottom() {
                break;
            }
            let hot = i == active && when.is_some_and(|s| s <= a.player.seconds);
            let style = if hot || (chosen && a.lyric.is_none()) {
                p.marked
            } else if chosen {
                p.text.bold()
            } else if i < active {
                p.chrome
            } else {
                p.text
            };
            let rows = if chosen {
                lines.len().min((body.bottom() - y) as usize) as u16
            } else {
                1
            };
            if chosen {
                self.fill(body.x - 1, y, body.width + 2, rows, p.select);
                self.row_cursor(body.x - 1, y);
            }
            let mut x = body.x;
            if let Some(t) = when {
                self.put(
                    x,
                    y,
                    6,
                    clock(*t),
                    if hot || (chosen && a.lyric.is_none()) {
                        p.marked
                    } else {
                        p.chrome
                    },
                );
                x += 7;
            }
            for n in 0..rows {
                self.hit(body.x - 1, y, body.width + 2, Target::Row(Pane::Lyrics, i));
                if chosen {
                    self.put(x, y, body.right() - x, lines[n as usize], style);
                } else {
                    self.clipped(x, y, body.right() - x, text(i), style);
                }
                y += 1;
            }
            if chosen {
                y += gap as u16;
            }
        }
        self.info_scroll(body, start, count, lines.len() - 1 + gap * 2, Pane::Lyrics);
    }
}
