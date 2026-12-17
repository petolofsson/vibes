use super::*;
use crate::app::{HelpState, help::HelpLine};
use search::SearchField;

impl Screen<'_> {
    pub(super) fn help(&mut self, state: &HelpState) {
        let layout = self.app.help_layout(state);
        let (w, h) = (layout.width, layout.height);
        let p = self.p;
        let close = w - 6;
        let preset = self.app.config.ui.keymap;
        let down = self.app.config.format_key(self.app.config.keys.key(Down));
        let brand = self.glyph("vibes", "▂▄▆▃ vibes");
        let mut title = if w >= 46 {
            format!(
                " {brand}  {}  Keybindings   {preset:?} ",
                self.glyph("|", "│")
            )
        } else if w >= 30 {
            format!(" Keybindings   {preset:?} ")
        } else {
            " HELP ".to_owned()
        };
        let tip = format!("  In lists, 5{down} moves five rows ");
        if title.width() + tip.width() <= usize::from(close - 2) {
            title.push_str(&tip);
        }
        let start = 2 + title.width() as u16;
        self.dialog_surface(
            Rect::new(0, 0, w, h),
            self.rect(start, 0, close.saturating_sub(start), 1),
        );
        self.put(2, 0, close - 2, &title, p.soft);
        if w >= 46 {
            self.put(3, 0, brand.width() as u16, brand, p.brand);
        }
        self.put(close, 0, 5, self.glyph(" [x] ", " [×] "), p.soft);
        if self.app.config.ui.mouse {
            self.hits.add(self.rect(0, 0, w, h), Target::Scroll);
        }
        self.hit(close + 1, 0, 3, Target::Close);
        self.help_find(
            Rect::new(2, 1, w - 4, layout.search_height()),
            state.query.as_deref(),
            layout.count,
        );

        let visible = layout.visible();
        let top = 1 + layout.search_height() + u16::from(layout.rows < visible && h >= 12);
        if layout.count == 0 {
            self.clipped(2, top, w - 4, "No matches", p.soft);
            return;
        }
        let offset = state.offset.min(layout.max_offset());
        let width = layout.column_width;
        let mut cap = p.marked;
        if let Some(bg) = surface::tint(p.panel.bg, cap.fg, 1) {
            cap = cap.bg(bg);
        }
        for (i, column) in layout.columns.iter().enumerate() {
            let x = 2 + i as u16 * (width + 3);
            for (j, line) in column.iter().skip(offset).take(visible).enumerate() {
                let y = top + j as u16;
                match line {
                    HelpLine::Heading(name, active) => {
                        if *active {
                            self.put(x - 1, y, 1, self.cursor(), p.focus);
                        }
                        self.clipped(x, y, width, name, p.focus);
                        let used = name.width() as u16 + 1;
                        if used < width {
                            self.line(x + used, y, width - used);
                        }
                    }
                    HelpLine::Binding(label, keys) => {
                        self.put(x, y, width, label, p.text);
                        if !keys.is_empty() {
                            let len = (keys.width() as u16).min(width);
                            let left = x + width - len;
                            if keys == "Unbound" {
                                self.put(left, y, len, keys, p.soft);
                            } else {
                                let start = (left - 1).max(x);
                                self.fill(start, y, x + width + 1 - start, 1, cap);
                                self.put(left, y, len, keys, cap);
                            }
                        }
                    }
                    HelpLine::Blank => {}
                }
            }
        }
        self.scrollbar(w - 2, top, visible, offset, layout.rows, None);
    }

    fn help_find(&mut self, b: Rect, query: Option<&str>, count: usize) {
        self.hit_area(b, Target::HelpFind);
        if let Some(text) = query {
            self.search_field(b, SearchField::Help(count), text, false);
            return;
        }
        let (b, accent) = self.search_band(b, false);
        self.put(b.x + 3, b.y, 4, "Find", accent);
        let mut end = b.right() - 1;
        if b.width >= 42 {
            let summary = format!("{} {count} actions", self.glyph("|", "│"));
            let len = summary.width() as u16;
            self.put(end - len, b.y, len, summary, self.p.soft);
            end -= len + 1;
        }
        let key = self.keycap(Filter);
        let len = key.width() as u16 + 2;
        if !key.is_empty() && end - b.x >= len + 8 {
            self.search_key(end - len, b.y, &key);
            end -= len + 1;
        }
        let hint = self.find_hint();
        if end - b.x >= 9 + hint.width() as u16 {
            self.put(b.x + 9, b.y, 16, hint, self.p.soft);
        }
    }
}
