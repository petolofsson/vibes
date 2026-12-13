use super::*;

impl Screen<'_> {
    fn duration_label(&self, id: u16) -> String {
        let a = self.app;
        if a.player.playing().track.get() == id && a.player.duration() > 0 {
            clock(a.player.duration())
        } else if let Some(seconds) = a.track_duration(id) {
            clock(seconds)
        } else if a.is_local() || a.music_page().is_some() {
            String::new()
        } else {
            clock(crate::provider::track(id).1)
        }
    }

    pub(super) fn queue_rows(&mut self, b: Rect) {
        let a = self.app;
        let p = self.p;
        let queue = a.player.queue();
        let count = queue.len();
        if count == 0 {
            self.put(b.x, b.y, b.width, "Queue is empty", p.soft);
            return;
        }
        let selected = a.queue_cursor.min(count - 1);
        let current = a.player.current();
        let padding = (count.ilog10() + 1).max(2) as u16 + 1;
        let title_x = b.x + padding;
        let id = queue[selected].track.get();
        let time = self.duration_label(id);
        let title = a.title_of(Item::Track(id));
        let lines = wrap(
            &title,
            b.width
                - padding
                - if time.is_empty() {
                    0
                } else {
                    time.len() as u16 + 1
                },
        );
        let h = b.height as usize;
        let show_artist = !a.artist_name(id).is_empty() && h > 2;
        let actions = selected != current && h >= 2;
        let details = usize::from(show_artist) + usize::from(actions);
        let full = lines.len() + details;
        let mut start = start_for(count, selected, h, full);
        let separate = usize::from(h >= full + 7);
        let live_extra =
            usize::from(!a.artist_name(queue[current].track.get()).is_empty()) + 2 * separate;
        if current >= start && current < selected {
            start = start
                .max((selected + full + live_extra).saturating_sub(h))
                .min(selected);
        }
        let mut y = b.y;
        for (i, entry) in queue.iter().enumerate().skip(start) {
            if y >= b.bottom() {
                break;
            }
            let id = entry.track.get();
            let live = i == current;
            let chosen = i == selected;
            let artist = a.artist_name(id);
            let show_artist = if chosen {
                show_artist
            } else {
                live && !artist.is_empty()
            };
            let divide = live && separate != 0 && (!chosen || (b.bottom() - y) as usize > full);
            if divide {
                self.line(b.x, y, b.width);
                y += 1;
                if y == b.bottom() {
                    break;
                }
            }
            let style = if live {
                p.play.bold()
            } else if chosen {
                p.marked
            } else if i < current {
                p.chrome
            } else {
                p.text
            };
            let time = self.duration_label(id);
            let tx = b.right() - time.len() as u16;
            let width = tx - title_x - u16::from(!time.is_empty());
            let rows = if chosen {
                lines
                    .len()
                    .min(((b.bottom() - y) as usize).saturating_sub(details))
            } else {
                1
            };
            if chosen {
                self.fill(b.x - 1, y, b.width + 2, (rows + details) as u16, p.select);
                self.row_cursor(b.x - 1, y);
            }
            if live {
                self.playback_marker(b.x, y);
            } else {
                self.put(
                    b.x,
                    y,
                    padding,
                    format!("{:02}", i + 1),
                    if chosen { style } else { p.chrome },
                );
            }
            self.put(
                tx,
                y,
                b.right() - tx,
                time,
                if live { style } else { p.chrome },
            );
            for line in lines.iter().take(rows) {
                self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Queue, i));
                if chosen {
                    self.put(title_x, y, width, line, style);
                } else {
                    self.clipped(title_x, y, width, &a.title_of(Item::Track(id)), style);
                }
                y += 1;
            }
            if show_artist && y < b.bottom() {
                self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Queue, i));
                self.clipped(
                    title_x,
                    y,
                    b.right() - title_x,
                    &artist,
                    if live { p.play } else { p.soft },
                );
                y += 1;
            }
            if chosen && actions && y < b.bottom() {
                self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Queue, i));
                if i == current + 1 {
                    self.put(title_x, y, 7, "Up next", p.soft);
                } else {
                    self.put(title_x, y, 9, "Play next", p.marked);
                    self.hit(title_x, y, 9, Target::Info(Pane::Queue, PlayNext));
                }
                self.put(b.right() - 6, y, 6, "Remove", p.focus);
                self.hit(b.right() - 6, y, 6, Target::Info(Pane::Queue, Remove));
                y += 1;
            }
            if divide && y < b.bottom() {
                self.line(b.x, y, b.width);
                y += 1;
            }
        }
        self.info_scroll(
            b,
            start,
            count,
            full - 1
                + if current == selected {
                    2 * separate
                } else {
                    live_extra
                },
            Pane::Queue,
        );
    }

    pub(super) fn related_rows(&mut self, b: Rect) {
        let a = self.app;
        let p = self.p;
        let rows = a.related();
        if rows.is_empty() {
            let status = a.related_status();
            if a.related_target().is_some() && status != "Loading recommendations..." {
                self.hit(b.x, b.y, b.width, Target::Info(Pane::Related, Open));
            }
            self.clipped(b.x, b.y, b.width, status, p.soft);
            return;
        }
        let split = rows.partition_point(|&item| a.same_artist(item));
        let selected = a.side_cursor.min(rows.len() - 1);
        let h = b.height as usize;
        let group = usize::from(h >= 3);
        let mut start = start_for(rows.len(), selected, h, 2 + group);
        if start < split && selected >= split && selected + 2 + 2 * group > start + h {
            start += 1;
        }
        let mut y = b.y;
        for (i, &item) in rows.iter().enumerate().skip(start) {
            let Item::Track(id) = item else { continue };
            if group != 0 && (i == start || i == split) && y < b.bottom() {
                let name = if i < split {
                    format!("More by {}", a.artist_name(a.side_id()))
                } else {
                    "Similar songs".to_owned()
                };
                self.clipped(b.x, y, b.width, &name, p.soft.bold());
                let n = (name.width() + 1).min(b.width as usize) as u16;
                self.line(b.x + n, y, b.width - n);
                y += 1;
            }
            if y >= b.bottom() {
                break;
            }
            let chosen = i == selected;
            let time = self.duration_label(id);
            let tx = b.right() - time.len() as u16;
            if chosen {
                self.fill(b.x - 1, y, b.width + 2, 2.min(b.bottom() - y), p.select);
                self.row_cursor(b.x - 1, y);
            }
            self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Related, i));
            self.clipped(
                b.x,
                y,
                tx - b.x - u16::from(!time.is_empty()),
                &a.title_of(item),
                if chosen { p.marked } else { p.text },
            );
            self.put(tx, y, b.right() - tx, time, p.chrome);
            y += 1;
            if chosen && y < b.bottom() {
                self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Related, i));
                let queued = a.queued_related().is_some();
                let (label, style, action) = if a.external_music() {
                    ("Open", p.focus, Open)
                } else if queued {
                    (self.glyph("Queued +", "Queued ✓"), p.play, Append)
                } else {
                    ("+ Queue", p.focus, Append)
                };
                let w = label.width() as u16;
                self.clipped(b.x, y, b.width - w - 1, &a.artist_name(id), p.soft);
                self.put(b.right() - w, y, w, label, style);
                self.hit(b.right() - w, y, w, Target::Info(Pane::Related, action));
                y += 1;
            }
        }
        self.info_scroll(
            b,
            start,
            rows.len(),
            1 + group + usize::from(split > 0 && split < rows.len()),
            Pane::Related,
        );
    }
}
