//! Render a projection only. Never fetch data, change selection or advance time here.
mod logo;
pub mod startup;
pub mod welcome;

mod context;
mod controls;
mod dialog;
mod effects;
mod help;
mod inline;
mod left_sidebar;
mod list;
mod meter;
mod palette;
mod playbar;
mod search;
mod surface;
mod top_menu;
use crate::{
    actions::Action::{self, *},
    app::{
        App, Editor, Layer, MIN_HEIGHT, MIN_WIDTH,
        mouse::{HitMap, Target},
    },
    clock,
    config::Theme,
    navigation::{Pane, Route},
    playback::Status,
    provider::{Item, PLAYLISTS},
};
pub use meter::MeterFrame;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};
pub use surface::{Surface, Surfaces};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use palette::Palette;

struct Screen<'a> {
    buf: &'a mut Buffer,
    app: &'a App,
    p: Palette,
    area: Rect,
    hidden_marks: usize,
    plain: bool,
    hits: &'a mut HitMap,
    surfaces: Surfaces,
    graphics: bool,
}

pub fn render(buf: &mut Buffer, app: &App, no_color: bool) -> HitMap {
    let mut hits = HitMap::default();
    render_into(buf, app, no_color, &mut hits);
    hits
}

/// Keep the terminal's pointer capacity between frames, but discard all old targets.
pub fn render_into(buf: &mut Buffer, app: &App, no_color: bool, hits: &mut HitMap) -> Surfaces {
    render_frame(buf, app, no_color, hits, false)
}

/// Pixel-capable terminals composite the meter between the cell backgrounds
/// and glyphs. All other callers get a complete text frame.
pub fn render_frame(
    buf: &mut Buffer,
    app: &App,
    no_color: bool,
    hits: &mut HitMap,
    graphics: bool,
) -> Surfaces {
    hits.begin_frame(app);
    let (theme, strength) = effects::theme(app);
    let p = Palette::transition(app.theme(), theme, strength, &app.config, no_color);
    let area = buf.area.inner(app.padding());
    let (w, h) = (area.width, area.height);
    if w == 0 || h == 0 {
        return Surfaces::default();
    }
    buf.set_style(buf.area, p.base);
    let mut s = Screen {
        buf,
        app,
        p,
        area,
        hidden_marks: app.list_view().hidden(),
        plain: app.config.ui.plain,
        hits,
        surfaces: Surfaces::default(),
        graphics,
    };
    // The terminal can shrink between a size notification and painting.
    if app.small() || s.buf.area.width < app.width || s.buf.area.height < app.height {
        s.tiny();
        return s.finish();
    }
    let help = matches!(app.layer, Some(Layer::Help(_)));
    let info = app.visible_context();
    let browse_width = app.browse_visible().then(|| app.rail_width());
    let start = browse_width.map_or(1, |width| width + 2);
    let end = match info {
        // Allow two cells of padding between the divider and Info's body.
        Some(pane) if app.split() => app.info_body(pane).x - 3,
        _ => w - 1,
    };

    s.top_menu(browse_width.is_some() && !app.pinned_browse_fits());
    let bottom = app.frame_bottom(h);
    let outer_bottom = if app.expanded_playbar() || app.minimal() && h >= 16 {
        bottom - u16::from(app.minimal() && h >= 22 && app.stack().is_some())
    } else {
        h - 2
    };
    s.frame(0, app.frame_top(), w, outer_bottom - app.frame_top() + 1);
    if let Some(stack) = app.stack() {
        s.stacked_surface(stack.tabs, outer_bottom);
        if stack.tabs > stack.list_end {
            s.frame(0, app.frame_top(), w, stack.list_end - app.frame_top() + 1);
            s.frame(0, stack.tabs, w, outer_bottom - stack.tabs + 1);
        } else {
            s.line(1, stack.tabs, w - 2);
            s.put(0, stack.tabs, 1, s.glyph("+", "├"), p.rule);
            s.put(w - 1, stack.tabs, 1, s.glyph("+", "┤"), p.rule);
        }
    }
    if let Some(width) = browse_width {
        s.left_sidebar(1, width);
    }
    if !help {
        s.main_view(start, end - start);
    }
    if let Some(pane) = info {
        s.right_sidebar(pane);
    }
    s.playbar();
    if !help && !app.titles_only() {
        s.dividers(start - 1, end, bottom);
    }
    if let Some(layer) = &app.layer {
        if let Layer::Edit(Editor::Filter | Editor::PaneFilter, text, n) = layer
            && !app.pane_edit_suspended(layer)
        {
            s.inline_filter(text, *n, start, end);
        } else if let Layer::Edit(Editor::Comment(track), text, selected) = layer
            && info == Some(Pane::Comments)
        {
            if app.public_comments() {
                s.public_editor(*track, text, *selected != 0);
            } else {
                s.private_note(text);
            }
        } else {
            s.dialog(layer)
        }
    }
    s.scramble();
    s.finish()
}

// Keep the end of the draft in view, including whole wide and combining characters.
fn input_tail(text: &str, width: u16) -> &str {
    let mut room = usize::from(width);
    let mut start = text.len();
    for (offset, cluster) in text.grapheme_indices(true).rev() {
        let Some(left) = room.checked_sub(cluster.width()) else {
            break;
        };
        start = offset;
        room = left;
    }
    &text[start..]
}

// A wide lead outside a modal can make Buffer::diff skip its first column.
// Ratatui resets continuation cells. Follow only those blanks back to the
// lead and retain its style on the exposed part of a crossing grapheme.
fn erase_crossing(buf: &mut Buffer, edge: u16, row: u16) {
    let mut col = edge;
    while col > buf.area.left() {
        col -= 1;
        let lead = &buf[(col, row)];
        if lead.symbol() == " " {
            continue;
        }
        let end = col
            .saturating_add(lead.symbol().width() as u16)
            .min(buf.area.right());
        if end > edge {
            let style = lead.style();
            for x in col..end {
                buf[(x, row)].set_symbol(" ").set_style(style);
            }
        }
        break;
    }
}

impl Screen<'_> {
    fn finish(self) -> Surfaces {
        if let Some((rect, pressed)) = self.app.feedback(self.hits) {
            self.p.feedback(self.buf, rect, pressed);
        }
        self.surfaces
    }

    fn scrollbar(
        &mut self,
        x: u16,
        y: u16,
        height: usize,
        top: usize,
        count: usize,
        pane: Option<Pane>,
    ) {
        self.row_scrollbar(Rect::new(x, y, 1, height as u16), top, count, height, pane);
    }

    // Expanded cards cost several terminal rows but represent one scroll target.
    fn row_scrollbar(
        &mut self,
        bar: Rect,
        top: usize,
        count: usize,
        visible: usize,
        pane: Option<Pane>,
    ) {
        let Rect { x, y, .. } = bar;
        let height = usize::from(bar.height);
        if height < 2 || count <= visible {
            return;
        }
        let thumb = (height * visible / count).clamp(1, height - 1);
        let range = count - visible;
        let start = (top.min(range) * (height - thumb) + range / 2) / range;
        // Help scrolls the viewport directly. Other lists select a row.
        let last = if matches!(self.app.layer, Some(Layer::Help(_))) {
            range
        } else {
            count - 1
        };
        for i in 0..height {
            let at = y + i as u16;
            let (glyph, style) = if (start..start + thumb).contains(&i) {
                (self.glyph("#", "┃"), self.p.soft)
            } else {
                (self.glyph("|", "│"), self.p.rule)
            };
            self.put(x, at, 1, glyph, style);
            let index = i * last / (height - 1);
            self.hit(x, at, 1, Target::Scrollbar(pane, index));
        }
    }

    // All layout coordinates are relative to the padded player, including pointer targets.
    fn rect(&self, x: u16, y: u16, w: u16, h: u16) -> Rect {
        Rect::new(
            self.area.x.saturating_add(x),
            self.area.y.saturating_add(y),
            w,
            h,
        )
        .intersection(self.area)
    }
    fn hit(&mut self, x: u16, y: u16, w: u16, target: Target) {
        self.hit_area(Rect::new(x, y, w, 1), target);
    }
    fn hit_area(&mut self, b: Rect, target: Target) {
        if self.app.config.ui.mouse && !b.is_empty() {
            self.hits
                .add(self.rect(b.x, b.y, b.width, b.height), target);
        }
    }
    fn button(&mut self, x: u16, y: u16, label: &str, action: Action, style: Style) {
        let width = label.width() as u16;
        self.put(x, y, width, label, style);
        self.hit(x, y, width, Target::Button(action));
    }
    fn put(&mut self, x: u16, y: u16, w: u16, t: impl AsRef<str>, style: Style) {
        if y >= self.area.height || x >= self.area.width || w == 0 {
            return;
        }
        self.buf.set_stringn(
            self.area.x + x,
            self.area.y + y,
            t,
            w.min(self.area.width - x) as usize,
            style,
        );
    }
    fn clipped(&mut self, x: u16, y: u16, w: u16, text: &str, style: Style) {
        if w > 0 && text.width() > usize::from(w) {
            self.put(x, y, w - 1, text, style);
            self.put(x + w - 1, y, 1, self.glyph("~", "…"), style);
        } else {
            self.put(x, y, w, text, style);
        }
    }
    fn fill(&mut self, x: u16, y: u16, w: u16, h: u16, style: Style) {
        self.buf.set_style(self.rect(x, y, w, h), style);
    }
    fn clear(&mut self, x: u16, y: u16, w: u16, h: u16, style: Style) {
        let cut = self.rect(x, y, w, h);
        for row in cut.top()..cut.bottom() {
            for edge in [cut.left(), cut.right()] {
                erase_crossing(self.buf, edge, row);
            }
        }
        for pos in cut.positions() {
            self.buf[pos].reset();
            self.buf[pos].set_style(style);
        }
    }
    fn glyph(&self, ascii: &'static str, other: &'static str) -> &'static str {
        if self.plain { ascii } else { other }
    }
    fn cursor(&self) -> &'static str {
        self.glyph(">", "›")
    }
    fn row_cursor(&mut self, x: u16, y: u16) {
        // A text cursor survives monochrome output and terminal palette overrides.
        if self.plain || self.p.select.bg.is_none() {
            self.put(x, y, 1, self.cursor(), self.p.cursor);
        }
    }
    fn playback_marker(&mut self, x: u16, y: u16) {
        let paused = self.app.player.paused;
        if self.app.minimal() {
            let symbol = if paused { "II" } else { self.glyph(">", "▶") };
            self.put(
                x,
                y,
                2,
                symbol,
                if paused { self.p.pause } else { self.p.play },
            );
            return;
        }
        let symbol = match (self.plain, self.app.config.ui.nerd_font, paused) {
            (true, _, _) => "*",
            (_, true, false) => "",
            (_, true, true) => "",
            (_, _, false) => "⏵",
            (_, _, true) => "⏸",
        };
        self.put(
            x,
            y,
            1,
            symbol,
            if paused { self.p.pause } else { self.p.play },
        );
    }
    fn rule(&mut self, x: u16, y: u16, w: u16, symbol: &str, style: Style) {
        for pos in self.rect(x, y, w, 1).positions() {
            self.buf[pos].set_symbol(symbol).set_style(style);
        }
    }
    fn line(&mut self, x: u16, y: u16, w: u16) {
        self.rule(x, y, w, self.glyph("-", "─"), self.p.rule);
    }
    fn frame(&mut self, x: u16, y: u16, w: u16, h: u16) {
        let right = x + w - 1;
        let bottom = y + h - 1;
        for (row, left, end) in [(y, "╭", "╮"), (bottom, "╰", "╯")] {
            self.put(x, row, 1, self.glyph("+", left), self.p.rule);
            self.line(x + 1, row, w - 2);
            self.put(right, row, 1, self.glyph("+", end), self.p.rule);
        }
        for row in y + 1..bottom {
            for col in [x, right] {
                self.put(col, row, 1, self.glyph("|", "│"), self.p.rule);
            }
        }
    }
    fn dividers(&mut self, left: u16, right: u16, bottom: u16) {
        let a = self.app;
        let middle = a.frame_top() + (bottom - a.frame_top()) / 2;
        // A temporary visit keeps the inward arrow until the user pins it.
        for (x, pinned, open, close, target) in [
            (
                left,
                a.browse_visible() && a.pins.browse,
                ">",
                "<",
                Target::PinBrowse,
            ),
            (
                right,
                a.visible_context().is_some() && a.pins.info,
                "<",
                ">",
                Target::PinInfo,
            ),
        ] {
            if x > 0 && x < self.area.width - 1 {
                self.border(x);
                self.hits.add(
                    self.rect(x, a.frame_top() + 1, 1, bottom - a.frame_top() - 1),
                    Target::Divider(target == Target::PinBrowse),
                );
            }
            let middle = a.stack().map_or(middle, |s| {
                if target == Target::PinInfo {
                    s.tabs
                } else {
                    a.frame_top() + (s.list_end - a.frame_top()) / 2
                }
            });
            self.put(
                x,
                middle,
                1,
                if pinned { close } else { open },
                self.p.soft.bold(),
            );
            self.hit(x, middle, 1, target);
        }
    }

    fn border(&mut self, x: u16) {
        self.put(
            x,
            self.app.frame_top(),
            1,
            self.glyph("+", "┬"),
            self.p.rule,
        );
        // Keep the progress color and never obscure its position marker.
        let row = self.app.frame_bottom(self.area.height);
        if !self.plain && self.buf[(self.area.x + x, self.area.y + row)].symbol() == "─" {
            self.put(x, row, 1, "┴", Style::new());
            // A compact playbar can share its top rule with the Browse divider.
            if let Some(player) = &mut self.surfaces.player
                && player.rect.top() == self.area.y + row
            {
                player.top_rule = Rect::default();
            }
        }
        for y in self.app.frame_top() + 1..row {
            self.put(x, y, 1, self.glyph("|", "│"), self.p.rule)
        }
    }
    fn tiny(&mut self) {
        let editing = self.app.editing();
        let mode = if matches!(self.app.layer, Some(Layer::ConfirmQuit(_))) {
            format!(
                "Quit? {} yes  {} no",
                self.keycap(Open),
                self.keycap(Cancel)
            )
        } else if editing {
            format!("{} cancel", self.keycap(Cancel))
        } else {
            format!("{} Quit   {} Back", self.keycap(Quit), self.keycap(Cancel))
        };
        self.put(0, 0, self.area.width, mode, self.p.focus);
        let paused = self.app.player.paused;
        self.put(
            0,
            1,
            self.area.width,
            match self.app.player.status {
                Status::Demo if paused => "PAUSED",
                Status::Demo => "PLAY",
                status => status.label(),
            },
            self.p.playback_status(self.app.player.status),
        );
        self.put(
            0,
            2,
            self.area.width,
            self.app
                .title_of(Item::Track(self.app.player.playing().track.get())),
            self.p.text,
        );
        self.put(
            0,
            3,
            self.area.width,
            format!("Minimum {MIN_WIDTH} x {MIN_HEIGHT}"),
            self.p.soft,
        );
    }
}

/// A private, keyboard-only prompt. Never accept consent on a clipped screen.
pub fn login_rect(area: Rect, title: &str, lines: &[&str], hints: &[String]) -> Rect {
    prompt_rect(area, title, lines, hints, false)
}

fn prompt_rect(area: Rect, title: &str, lines: &[&str], hints: &[String], compact: bool) -> Rect {
    let footer = hints.join("   ");
    let w = lines
        .iter()
        .copied()
        .chain([footer.as_str(), title])
        .map(UnicodeWidthStr::width)
        .max()
        .unwrap_or(0)
        .max(if compact { 34 } else { 66 });
    let w = u16::try_from(w).unwrap_or(u16::MAX).saturating_add(6);
    let h = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(if compact { 6 } else { 7 })
        .max(if compact { 10 } else { 12 });
    Rect::new(
        area.x.saturating_add(area.width.saturating_sub(w) / 2),
        area.y.saturating_add(area.height.saturating_sub(h) / 2),
        w,
        h,
    )
}

pub fn login(
    buf: &mut Buffer,
    config: &crate::config::Config,
    no_color: bool,
    title: &str,
    lines: &[&str],
    hints: &[String],
    selected: Option<usize>,
) -> bool {
    let rect = login_rect(buf.area, title, lines, hints);
    if needs_reflow(buf.area, rect) {
        return PromptPage::default()
            .reflow(buf, config, no_color, title, lines, (hints, selected))
            .is_some();
    }
    draw_prompt(buf, config, no_color, title, lines, hints, (rect, selected))
}

/// Position within a reflowed prompt. Only the last page exposes actions.
#[derive(Default)]
pub struct PromptPage {
    part: usize,
    pages: usize,
}

impl PromptPage {
    pub fn turn(&mut self, forward: bool) -> bool {
        if self.pages <= 1 {
            return false;
        }
        self.part = if forward {
            (self.part + 1).min(self.pages - 1)
        } else {
            self.part.saturating_sub(1)
        };
        true
    }

    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        config: &crate::config::Config,
        no_color: bool,
        title: &str,
        lines: &[&str],
        hints: &[String],
    ) -> bool {
        let rect = login_rect(buf.area, title, lines, hints);
        if needs_reflow(buf.area, rect) {
            return self
                .reflow(buf, config, no_color, title, lines, (hints, None))
                .is_some();
        }
        *self = Self::default();
        draw_prompt(buf, config, no_color, title, lines, hints, (rect, None))
    }

    fn reflow(
        &mut self,
        buf: &mut Buffer,
        config: &crate::config::Config,
        no_color: bool,
        title: &str,
        lines: &[&str],
        (hints, selected): (&[String], Option<usize>),
    ) -> Option<Vec<Rect>> {
        use crate::app::info::wrap;
        let area = buf.area;
        let p = Palette::new(config.ui.theme, config, no_color);
        buf.set_style(area, p.base);
        let mut rows = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let style = if selected == Some(i) {
                p.select
            } else {
                p.text
            };
            rows.extend(wrap(line, area.width).into_iter().map(|text| (text, style)));
        }
        let heading = wrap(title, area.width);
        let mut buttons = Vec::new();
        let (mut x, mut y) = (area.x, 0);
        for hint in hints {
            let width = u16::try_from(hint.width()).ok()?.min(area.width);
            if x + width > area.right() {
                x = area.x;
                y += 1;
            }
            buttons.push(Rect::new(x, y, width, 1));
            x += width + 3;
        }
        let footer = y + 1;
        let available = usize::from(area.height.checked_sub(footer)?).checked_sub(heading.len())?;
        if available < 2 {
            return None;
        }
        let paged = rows.len() > available;
        let per_page = available - usize::from(paged);
        self.pages = rows.len().div_ceil(per_page).max(1);
        self.part = self.part.min(self.pages - 1);
        let last = self.part + 1 == self.pages;
        let spare = available.saturating_sub(rows.len());
        let mut row = area.y + spare.saturating_sub(2) as u16 / 2;
        for text in heading {
            buf.set_string(area.x, row, text, p.focus);
            row += 1;
        }
        row += u16::from(spare > 0);
        for (text, style) in rows.iter().skip(self.part * per_page).take(per_page) {
            buf.set_string(area.x, row, *text, *style);
            row += 1;
        }
        row += u16::from(spare > 1);
        if paged {
            let key = |action| config.format_key(config.keys.key(action));
            let nav = format!(
                "{}/{}  {}/{} pages  {} back",
                self.part + 1,
                self.pages,
                key(Up),
                key(Down),
                key(Cancel)
            );
            buf.set_stringn(
                area.x,
                area.bottom() - footer - 1,
                nav,
                area.width.into(),
                p.soft,
            );
            if !last {
                return None;
            }
            row = area.bottom() - footer;
        }
        for (button, hint) in buttons.iter_mut().zip(hints) {
            button.y += row;
            buf.set_stringn(button.x, button.y, hint, button.width.into(), p.label);
        }
        Some(buttons)
    }
}

fn needs_reflow(area: Rect, rect: Rect) -> bool {
    area.width >= MIN_WIDTH
        && area.height >= MIN_HEIGHT
        && (area.width < rect.width || area.height < rect.height)
}

/// Return click targets only when the complete review fits on screen.
pub fn playlist_confirmation(
    buf: &mut Buffer,
    config: &crate::config::Config,
    no_color: bool,
    title: &str,
    lines: &[&str],
    hints: &[String],
) -> Option<Vec<Rect>> {
    let compact = buf.area.width < 72 || buf.area.height < 12;
    let rect = prompt_rect(buf.area, title, lines, hints, compact);
    if needs_reflow(buf.area, rect) {
        return PromptPage::default().reflow(buf, config, no_color, title, lines, (hints, None));
    }
    if !draw_prompt(buf, config, no_color, title, lines, hints, (rect, None)) {
        return None;
    }
    let mut x = rect.x + 3;
    Some(
        hints
            .iter()
            .map(|hint| {
                let width = hint.width() as u16;
                let button = Rect::new(x, rect.bottom() - 2, width, 1);
                x += width + 3;
                button
            })
            .collect(),
    )
}

fn draw_prompt(
    buf: &mut Buffer,
    config: &crate::config::Config,
    no_color: bool,
    title: &str,
    lines: &[&str],
    hints: &[String],
    (rect, selected): (Rect, Option<usize>),
) -> bool {
    use ratatui::widgets::{Block, Widget};
    let p = Palette::new(config.ui.theme, config, no_color);
    let area = buf.area;
    if area.is_empty() {
        return false;
    }
    buf.set_style(area, p.base);
    let footer = hints.join("   ");
    let (w, h) = (rect.width, rect.height);
    if area.width < w || area.height < h || lines.len() > usize::from(h.saturating_sub(6)) {
        buf.set_stringn(
            area.x,
            area.y,
            format!(
                "Resize to {MIN_WIDTH}x{MIN_HEIGHT} or {} quit",
                config.format_key(config.keys.key(Quit))
            ),
            area.width.into(),
            p.focus,
        );
        return false;
    }
    let border = prompt_border(config.ui.plain);
    Block::bordered()
        .border_set(border)
        .border_style(p.rule)
        .style(p.base)
        .render(rect, buf);
    let x = rect.x + 3;
    buf.set_string(x, rect.y + 1, title, p.focus);
    for (i, text) in lines.iter().enumerate() {
        let style = if selected == Some(i) {
            buf.set_style(Rect::new(x, rect.y + 3 + i as u16, w - 6, 1), p.select);
            p.select
        } else if text.starts_with("http://127.0.0.1:") {
            p.playing
        } else {
            p.text
        };
        buf.set_string(x, rect.y + 3 + i as u16, *text, style);
    }
    buf.set_string(x, rect.bottom() - 2, footer, p.label);
    true
}

fn prompt_border(plain: bool) -> ratatui::symbols::border::Set<'static> {
    use ratatui::symbols::border;
    if plain {
        border::Set {
            top_left: "+",
            top_right: "+",
            bottom_left: "+",
            bottom_right: "+",
            vertical_left: "|",
            vertical_right: "|",
            horizontal_top: "-",
            horizontal_bottom: "-",
        }
    } else {
        border::ROUNDED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "release timing of a filtered selection at the queue limit"]
    fn redraw_large_selection() {
        use crate::{navigation::LOCAL_START, playback::MAX_QUEUE};
        let names = (0..MAX_QUEUE)
            .map(|i| format!("Group {} song {i}", i % 2))
            .collect();
        let mut app = App::local(names, true, false);
        app.resize(120, 35);
        let view = &mut app.nav.view;
        view.loaded = MAX_QUEUE;
        view.filter("Group 0".into());
        view.marks
            .extend(LOCAL_START..LOCAL_START + MAX_QUEUE as u16);
        assert_eq!(view.hidden(), MAX_QUEUE / 2);
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 35));
        let mut hits = HitMap::default();
        let mut times = Vec::new();
        for _ in 0..21 {
            buf.reset();
            let start = std::time::Instant::now();
            render_into(&mut buf, &app, false, &mut hits);
            times.push(start.elapsed());
            std::hint::black_box(&buf);
        }
        times.sort_unstable();
        eprintln!("median redraw: {:?}", times[times.len() / 2]);
    }

    #[test]
    fn dialog_right_cut_restores_background_of_exposed_continuation() {
        let mut buf = Buffer::empty(Rect::new(4, 3, 8, 1));
        let style = Style::default().bg(Color::Red);
        buf.set_string(4, 3, "x界👩‍🎤e\u{301}", style);
        erase_crossing(&mut buf, 8, 3);
        assert_eq!(buf[(8, 3)].symbol(), " ");
        assert_eq!(buf[(8, 3)].bg, Color::Red);
        assert_eq!(buf[(9, 3)].symbol(), "e\u{301}");
        erase_crossing(&mut buf, 7, 3);
        assert_eq!(buf[(5, 3)].symbol(), "界");
        erase_crossing(&mut buf, 4, 3);
        assert_eq!(buf[(4, 3)].symbol(), "x");
    }
}
