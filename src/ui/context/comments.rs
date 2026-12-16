use super::*;

impl Screen<'_> {
    pub(super) fn comment_rows(&mut self, b: Rect, top: Option<u16>) {
        let a = self.app;
        let p = self.p;
        if let Some(top) = top
            && a.side_id() != 0
        {
            self.put(b.right() - 9, top, 9, "+ Comment", p.focus);
            self.hit(
                b.right() - 9,
                top,
                9,
                Target::Info(Pane::Comments, WriteComment),
            );
        }
        let count = a.notes().count();
        if count == 0 {
            self.clipped(b.x, b.y, b.width, a.comment_status(), p.soft);
            return;
        }
        if a.conversation.open {
            self.thread_rows(b);
            return;
        }
        let selected = a.side_cursor.min(count - 1);
        let h = b.height as usize;
        let public = a.public_comments();
        let text = a.notes().nth(selected).unwrap_or_default();
        let lines = wrap(text, b.width);
        let actions = usize::from(public && h >= 3);
        let space = usize::from(h >= lines.len() + actions + 7);
        let card = (1 + lines.len() + actions + space * 2).min(h);
        let start = start_for(count, selected, h, card);
        let mut y = b.y;
        for (i, text) in a.notes().enumerate().skip(start) {
            if y >= b.bottom() {
                break;
            }
            let msg = a.remote_notes().get(i);
            let name = msg.map_or("You", |m| m.author.as_str());
            if i != selected {
                self.hit(b.x - 1, y, b.width + 2, Target::Row(Pane::Comments, i));
                let nw = name.width().min((b.width / 3) as usize) as u16;
                self.clipped(b.x, y, nw, name, p.soft);
                self.clipped(b.x + nw + 1, y, b.width - nw - 1, text, p.text);
                y += 1;
                continue;
            }
            let end = y + card as u16;
            self.fill(b.x - 1, y, b.width + 2, card as u16, p.select);
            self.row_cursor(b.x - 1, y);
            for row in y..end {
                self.hit(b.x - 1, row, b.width + 2, Target::Row(Pane::Comments, i));
            }
            let index = format!("{} / {}", i + 1, count);
            let tx = b.right() - index.len() as u16;
            self.clipped(b.x, y, tx - b.x - 1, name, p.marked);
            self.put(tx, y, b.right() - tx, index, p.soft);
            y += 1 + space as u16;
            let limit = end - actions as u16;
            for (n, line) in lines.iter().enumerate() {
                if y >= limit {
                    break;
                }
                if y + 1 == limit && n + 1 < lines.len() {
                    self.put(b.x, y, b.width - 1, line, p.text);
                    self.put(b.right() - 1, y, 1, self.glyph("~", "…"), p.soft);
                } else {
                    self.put(b.x, y, b.width, line, p.text);
                }
                y += 1;
            }
            if let Some(msg) = msg
                && actions != 0
            {
                let action = match msg.replies {
                    0 => "Open thread".to_owned(),
                    1 => "1 reply".to_owned(),
                    n => format!("{n} replies"),
                };
                let label = format!("{action} {}", self.cursor());
                let width = label.width().min((b.width - 6) as usize) as u16;
                self.put(b.x, end - 1, width, label, p.marked);
                self.hit(b.x, end - 1, width, Target::Info(Pane::Comments, Open));
                self.put(b.right() - 5, end - 1, 5, "Reply", p.focus);
                self.hit(b.right() - 5, end - 1, 5, Target::Reply);
            }
            y = end;
        }
        self.info_scroll(b, start, count, card - 1, Pane::Comments);
    }

    fn thread_rows(&mut self, b: Rect) {
        let a = self.app;
        let p = self.p;
        let thread = &a.conversation;
        let back = self.glyph("< All comments", "‹ All comments");
        self.put(b.x, b.y, 14, back, p.soft);
        self.hit(b.x, b.y, 14, Target::Info(Pane::Comments, Cancel));
        let index = a.side_cursor;
        let count = a.remote_notes().len();
        if index > 0 {
            self.put(b.right() - 18, b.y, 5, "Prev", p.soft);
            self.hit(b.right() - 18, b.y, 4, Target::Parent(index - 1));
        }
        if index + 1 < count {
            self.put(b.right() - 12, b.y, 4, "Next", p.soft);
            self.hit(b.right() - 12, b.y, 4, Target::Parent(index + 1));
        }
        self.put(b.right() - 5, b.y, 5, "Reply", p.focus);
        self.hit(b.right() - 5, b.y, 5, Target::Reply);
        let y = b.y + 1;
        let count = thread.rows.len();
        let h = usize::from(b.height - 1);
        for (i, (author, line)) in thread.rows.iter().skip(thread.offset).take(h).enumerate() {
            self.clipped(
                b.x,
                y + i as u16,
                b.width,
                line,
                if *author { p.marked } else { p.text },
            );
            self.hit(b.x - 1, y + i as u16, b.width + 2, Target::Thread);
        }
        self.scrollbar(
            b.right() + 1,
            y,
            h,
            thread.offset,
            count,
            Some(Pane::Comments),
        );
    }

    pub(in crate::ui) fn public_editor(&mut self, track: u16, text: &str, selected: bool) {
        self.hits.clear();
        let a = self.app;
        let p = self.p;
        let b = a.info_body(Pane::Comments);
        let Some(draft) = &a.draft else {
            return;
        };
        let top =
            b.y.saturating_sub(3)
                .max(a.frame_top() + 1)
                .min(b.bottom() - 4);
        self.clear(b.x - 1, top, b.width + 3, b.bottom() - top, p.panel);
        let who = if let Some(i) = draft.parent {
            format!(
                "Reply to {}",
                a.remote_notes()
                    .get(i)
                    .map_or("comment", |m| m.author.as_str())
            )
        } else {
            format!("Comment on {}", a.title_of(Item::Track(track)))
        };
        self.clipped(b.x, top, b.width, &who, p.marked);
        let valid = a.comments_target() == Some(track);
        if valid {
            self.clipped(
                b.x,
                top + 1,
                b.width,
                &format!("Public as {}", draft.channel),
                p.soft,
            );
        } else {
            self.put(b.x, top + 1, b.width, "Song changed. Cancel draft", p.focus);
        }
        let last = b.bottom() - 1;
        let mut first = top + 2;
        if let Some(i) = draft.parent
            && last > first + 1
        {
            self.clipped(
                b.x,
                first,
                b.width,
                &a.title_of(Item::Track(track)),
                p.text.bold(),
            );
            first += 1;
            if last >= first + 5
                && valid
                && let Some(parent) = a.remote_notes().get(i)
            {
                self.clipped(b.x, first, b.width, &parent.text, p.soft);
                first += 1;
            }
        }
        if last >= first + 4 {
            self.line(b.x, first, b.width);
            first += 1;
        }
        let rows = last.saturating_sub(first) as usize;
        let content = format!("{text}{}", self.glyph("_", "▏"));
        let lines = wrap(&content, b.width);
        for (n, line) in lines
            .iter()
            .skip(lines.len().saturating_sub(rows))
            .enumerate()
        {
            self.put(b.x, first + n as u16, b.width, line, p.text);
        }
        self.put(b.right() - 6, last, 6, "Cancel", p.soft);
        self.hit(b.right() - 6, last, 6, Target::Close);
        self.put(
            b.x + if b.width < 26 { 9 } else { 11 },
            last,
            8,
            format!("{}/500", text.graphemes(true).count()),
            p.soft,
        );
        let enabled = valid && !text.trim().is_empty();
        let style = if !enabled {
            p.chrome
        } else if selected {
            p.select
        } else {
            p.focus
        };
        self.put(b.x, last, 8, self.glyph("Submit >", "Submit ›"), style);
        if enabled {
            self.hit(b.x, last, 8, Target::Submit);
        }
    }
}
