use super::*;
use search::SearchField;

impl Screen<'_> {
    fn field(&mut self, b: Rect, label: &str, text: &str) {
        let w = b.width.saturating_sub(4);
        let label = if w >= 16 { label } else { "> " };
        let tail = input_tail(text, w.saturating_sub(label.width() as u16 + 1));
        self.clear(b.x, b.y, b.width, 1, self.p.select);
        self.put(b.x, b.y, w, format!("{label}{tail}_"), self.p.select);
        self.put(
            b.right() - 3,
            b.y,
            3,
            self.glyph("[x]", "[×]"),
            self.p.select,
        );
        self.hit(b.right() - 3, b.y, 3, Target::Close);
    }

    pub(super) fn inline_filter(&mut self, text: &str, selected: usize, start: u16, end: u16) {
        let a = self.app;
        if a.focus == Pane::List {
            self.hits.retain_list();
            let height = a.list_search_height();
            let b = Rect::new(start + 1, a.list_row() - height, end - start - 2, height);
            let view = a.list_view();
            // The All tab only shows a sample of each category. A paged list
            // may still have unloaded matches, so omit the total there.
            let count = if view.is_music_search() {
                Some(view.search_counts[view.search_tab as usize])
            } else {
                (view.loaded == view.total).then_some(view.rows.len())
            };
            self.search_field(b, SearchField::Filter(count), text, true);
            return;
        }
        self.hits.clear();
        let b = if a.focus == Pane::Browse {
            let top = a.frame_top() + 1;
            Rect::new(
                1,
                top,
                a.rail_width(),
                a.frame_bottom(self.area.height) - top,
            )
        } else {
            a.info_body(a.focus)
        };
        self.clear(b.x, b.y, b.width, b.height, self.p.panel);
        let matches = a.pane_matches(text);
        let height = if b.height >= 7 { 3 } else { 1 };
        self.search_field(
            Rect { height, ..b },
            SearchField::Filter(Some(matches.len())),
            text,
            true,
        );
        if matches.len() == 0 {
            self.put(b.x, b.y + height, b.width, "No matches", self.p.soft);
            return;
        }
        let needs_choice = a.layer.as_ref().is_some_and(|layer| a.needs_choice(layer));
        let height = if needs_choice {
            self.clipped(
                b.x,
                b.y + height,
                b.width,
                if b.width >= 28 {
                    "Titles changed. Choose again"
                } else {
                    "Choose again"
                },
                self.p.warning,
            );
            height + 1
        } else {
            height
        };
        let rows = usize::from(b.height.saturating_sub(height));
        let offset = (selected + 1).saturating_sub(rows);
        for i in offset..(offset + rows).min(matches.len()) {
            let y = b.y + height + (i - offset) as u16;
            let style = if i == selected && !needs_choice {
                self.fill(b.x, y, b.width, 1, self.p.select);
                self.put(b.x, y, 1, self.cursor(), self.p.select);
                self.p.select
            } else {
                self.p.text
            };
            self.clipped(b.x + 2, y, b.width - 2, &matches.label(i), style);
            self.hit(b.x, y, b.width, Target::Choice(i));
        }
    }

    pub(super) fn private_note(&mut self, text: &str) {
        self.hits.clear();
        let b = self.app.info_body(Pane::Comments);
        self.clear(b.x, b.y, b.width, b.height, self.p.panel);
        let first = b.y + u16::from(b.height > 2);
        if first > b.y {
            self.put(b.x, b.y, b.width, "Private to this session", self.p.soft);
        }
        self.field(Rect::new(b.x, first, b.width, 1), "Note / ", text);
        self.put(b.x, first + 1, 12, "Save note", self.p.focus);
        self.hit(b.x, first + 1, 9, Target::Submit);
    }
}
