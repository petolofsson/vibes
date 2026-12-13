//! Render a projection only. Never fetch data, change selection or advance time here.
mod logo;
pub mod startup;

mod context;
mod controls;
mod dialog;
mod list;
mod surface;
use crate::{
    actions::Action::{self, *},
    app::{
        App, Editor, Layer,
        mouse::{HitMap, Target},
    },
    clock,
    config::Theme,
    navigation::{Pane, Route},
    playback::Status,
    provider::{Item, PLAYLISTS},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};
pub use surface::{Surface, Surfaces};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy)]
struct Palette {
    base: Style,
    panel: Style,
    bar: Style,
    text: Style,
    soft: Style,
    rule: Style,
    focus: Style,
    label: Style,
    select: Style,
    playing: Style,
    marked: Style,
    brand: Style,
    play: Style,
    pause: Style,
    chrome: Style,
    cursor: Style,
}

impl Palette {
    fn feedback(self, buf: &mut Buffer, rect: Rect, pressed: bool) {
        let selected = Some(buf[rect.as_position()].bg) == self.bar.bg;
        buf.set_style(rect, self.feedback_style(selected, pressed));
    }

    fn feedback_style(self, selected: bool, pressed: bool) -> Style {
        if pressed {
            match (self.base.bg, self.brand.fg) {
                (Some(bg @ Color::Rgb(..)), Some(accent)) => Style::new().fg(bg).bg(accent).bold(),
                _ => Style::new().reversed().bold().underlined(),
            }
        } else if let Some(hover) = surface::tint(self.panel.bg, self.bar.bg, 4) {
            // Keep the selection visible when hovering over the current row.
            if selected {
                Style::new().bg(surface::tint(self.bar.bg, self.brand.fg, 1).unwrap_or(hover))
            } else {
                Style::new().bg(hover)
            }
        } else {
            Style::new().underlined()
        }
    }

    fn new(theme: Theme, config: &crate::config::Config, no_color: bool, preview: bool) -> Self {
        use Color::*;
        let make = |fg| Style::new().fg(fg);
        if no_color {
            return Self {
                base: Style::reset(),
                panel: Style::reset(),
                bar: Style::reset(),
                text: Style::new(),
                soft: Style::new(),
                rule: Style::new(),
                focus: Style::new().bold(),
                label: Style::new().bold().reversed(),
                select: Style::new().reversed(),
                playing: Style::new().bold(),
                marked: Style::new().bold(),
                brand: Style::new(),
                play: Style::new().bold(),
                pause: Style::new(),
                chrome: Style::new(),
                cursor: Style::new().reversed(),
            };
        }
        if config.ui.follow_terminal && !preview {
            let roles = &config.roles;
            let focus = make(roles.focus.map_or(Red, |c| c.0));
            let select = make(roles.selection.map_or(Magenta, |c| c.0)).bold();
            let playing = make(roles.playing.map_or(Green, |c| c.0));
            return Self {
                base: Style::reset(),
                panel: Style::reset(),
                bar: Style::reset(),
                text: make(Reset),
                soft: make(Reset),
                rule: make(DarkGray),
                focus: focus.bold(),
                label: focus.bold(),
                select,
                playing,
                marked: make(roles.marked.map_or(Yellow, |c| c.0)).bold(),
                brand: focus,
                play: playing,
                pause: focus,
                chrome: make(Reset),
                cursor: select,
            };
        }
        let c = theme.colors();
        let rgb = |value: u32| {
            let [_, r, g, b] = value.to_be_bytes();
            Rgb(r, g, b)
        };
        let text = make(rgb(c.foreground));
        let accent = make(rgb(c.primary));
        Self {
            base: text.bg(rgb(c.base)),
            panel: text.bg(rgb(c.panel)),
            bar: text.bg(rgb(c.selection)),
            text,
            soft: make(rgb(c.subtext)),
            rule: make(rgb(c.border)),
            focus: accent.bold(),
            label: accent.bold(),
            select: make(rgb(c.ansi[15])).bg(rgb(c.selection)).bold(),
            playing: make(rgb(c.tertiary)),
            marked: make(rgb(c.secondary)).bold(),
            brand: accent,
            play: make(rgb(c.ansi[10])),
            pause: make(rgb(c.ansi[9])),
            chrome: make(rgb(c.muted)),
            cursor: accent.bold(),
        }
    }
}

struct Screen<'a> {
    buf: &'a mut Buffer,
    app: &'a App,
    p: Palette,
    area: Rect,
    plain: bool,
    hits: &'a mut HitMap,
    surfaces: Surfaces,
}

pub fn render(buf: &mut Buffer, app: &App, no_color: bool) -> HitMap {
    let mut hits = HitMap::default();
    render_into(buf, app, no_color, &mut hits);
    hits
}

/// Keep the terminal's pointer capacity between frames, but discard all old targets.
pub fn render_into(buf: &mut Buffer, app: &App, no_color: bool, hits: &mut HitMap) -> Surfaces {
    hits.clear();
    let p = Palette::new(
        app.theme(),
        &app.config,
        no_color,
        matches!(app.layer, Some(Layer::Themes(_))),
    );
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
        plain: app.config.ui.plain,
        hits,
        surfaces: Surfaces::default(),
    };
    // The terminal can shrink between a size notification and painting.
    if app.small() || s.buf.area.width < app.width || s.buf.area.height < app.height {
        s.tiny();
        return s.finish();
    }
    s.header();
    let bottom = app.frame_bottom(h);
    let outer_bottom = if app.expanded_playbar() {
        bottom
    } else {
        h - 2
    };
    s.frame(0, app.frame_top(), w, outer_bottom - app.frame_top() + 1);
    // Keep Help clear of list fragments and conflicting pane shortcuts.
    if let Some(layer @ Layer::Help(_)) = &app.layer {
        s.footer();
        s.dialog(layer);
        return s.finish();
    }
    let mut x = 1;
    let mut end = w - 1;
    if app.sidebar_fits() && app.rail {
        s.browse(x, app.rail_width());
        x += app.rail_width() + 1;
    }
    let context = app.visible_context();
    if app.split()
        && let Some(pane) = context
    {
        // Keep the full Info tab strip and two cells of padding on either side.
        end = app.info_body(pane).x - 3;
        s.context(pane);
    }
    if app.focus == Pane::Browse && (!app.sidebar_fits() || !app.rail) {
        s.browse(x, end - x)
    } else if !app.split()
        && let Some(pane) = context
    {
        s.context(pane)
    } else {
        s.list(x, end - x)
    }
    s.footer();
    if x > 1 {
        s.border(x - 1);
    }
    let middle = app.frame_top() + (bottom - app.frame_top()) / 2;
    if app.music_page().is_some() && app.supported(Browse) {
        let open = if app.sidebar_fits() {
            app.rail
        } else {
            app.focus == Pane::Browse
        };
        s.button(
            x - 1,
            middle,
            if open { "<" } else { ">" },
            Browse,
            p.soft.bold(),
        );
    }
    if (app.split() || app.music_page().is_some()) && app.supported(Context) {
        let collapsed = context.is_none();
        if !collapsed && app.split() {
            s.border(end);
        }
        // Keep the handle on the frame when the list takes over the freed columns.
        s.button(
            end,
            middle,
            if collapsed { "<" } else { ">" },
            Context,
            p.soft.bold(),
        );
    }
    if let Some(layer) = &app.layer {
        if let Layer::Edit(Editor::Comment(track), text, selected) = layer
            && app.public_comments()
            && app.visible_context() == Some(Pane::Comments)
        {
            s.public_editor(*track, text, *selected != 0);
        } else {
            s.dialog(layer)
        }
    }
    s.finish()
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
        for i in 0..height {
            let at = y + i as u16;
            let (glyph, style) = if (start..start + thumb).contains(&i) {
                (self.glyph("#", "┃"), self.p.soft)
            } else {
                (self.glyph("|", "│"), self.p.rule)
            };
            self.put(x, at, 1, glyph, style);
            let index = i * (count - 1) / (height - 1);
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
        if self.app.config.ui.mouse && w > 0 {
            self.hits.add(self.rect(x, y, w, 1), target);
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
        }
        for y in self.app.frame_top() + 1..row {
            self.put(x, y, 1, self.glyph("|", "│"), self.p.rule)
        }
    }
    fn tiny(&mut self) {
        let editing = matches!(self.app.layer, Some(Layer::Edit(..)));
        let mode = if matches!(self.app.layer, Some(Layer::ConfirmQuit(_))) {
            format!(
                "Quit? {} yes  {} no",
                self.keycap(Open),
                self.keycap(Cancel)
            )
        } else if editing {
            "i Esc cancel".to_owned()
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
            self.p.playing,
        );
        self.put(
            0,
            2,
            self.area.width,
            self.app
                .title_of(Item::Track(self.app.player.playing().track.get())),
            self.p.text,
        );
        self.put(0, 3, self.area.width, "Enlarge to continue", self.p.soft);
    }
    fn header(&mut self) {
        let a = self.app;
        let p = self.p;
        self.put(1, 0, 5, "vibes", p.text.bold());
        let (demo, ink) = if a.player.status == Status::Demo {
            if self.area.width < 64 {
                ("DEMO", p.soft)
            } else {
                ("OFFLINE DEMO", p.soft)
            }
        } else if a.music_page().is_some() {
            ("YOUTUBE", p.pause.bold())
        } else if a.is_local() {
            if a.player.silent {
                ("MPV SILENT", p.soft)
            } else {
                ("LOCAL MPV", p.soft)
            }
        } else if a.player.silent {
            ("FIXTURE NULL", p.soft)
        } else {
            ("MPV FIXTURE", p.soft)
        };
        let right = self.area.width - demo.len() as u16 - 1;
        self.put(right, 0, 12, demo, ink);
        let mut stop = right - 2;
        let active_ink = if p.brand == p.text { p.focus } else { p.brand };
        let music = a.music_page().is_some();
        let search = if self.area.width < 45 {
            "Search"
        } else {
            "Search songs"
        };
        let links: &[_] = if music {
            &[
                (search, MusicSearch, false),
                ("Playlists", Playlists, false),
            ]
        } else {
            &[
                ("Info", Context, a.visible_context().is_some()),
                ("Browse", Browse, a.focus == Pane::Browse),
                ("Playlists", Playlists, false),
            ]
        };
        for &(label, action, active) in links {
            if !music && action == Playlists && a.at_playlists() {
                continue;
            }
            if !a.supported(action) || stop < label.len() as u16 + 9 {
                continue;
            }
            stop -= label.len() as u16;
            self.button(
                stop,
                0,
                label,
                action,
                if active { active_ink } else { p.text },
            );
            stop -= 2;
        }
        let mut x = 8;
        let overlay = (a.focus == Pane::Browse && !a.sidebar_fits())
            || (!a.split()
                && matches!(
                    a.focus,
                    Pane::Queue | Pane::Lyrics | Pane::Comments | Pane::Related
                ));
        if overlay && stop >= x + 7 {
            self.button(x, 0, self.glyph("< Back", "‹ Back"), Cancel, p.focus);
            x += 8;
        } else if let Some(parent) = a.nav.back.last() {
            if stop >= x + 2 {
                self.button(x, 0, self.glyph("< ", "‹ "), Back, p.focus);
                x += 2;
            }
            if a.width >= 80 {
                let crumb = format!("{} / ", parent.route.title());
                let width = crumb.width() as u16;
                if width <= stop.saturating_sub(x) / 2 {
                    self.put(x, 0, width, crumb, p.soft);
                    x += width;
                }
            }
        }
        let available = stop.saturating_sub(x);
        let title = a.view().route.title();
        if title.width() <= available as usize {
            self.put(x, 0, available, title, p.text.bold());
        }
    }
    fn heading(&mut self, x: u16, label: &str, pane: Pane) {
        let focused = self.app.focus == pane;
        let text = if focused {
            format!(" {} {label} ", self.cursor())
        } else {
            format!(" {label} ")
        };
        self.put(
            x,
            self.app.frame_top(),
            14,
            text,
            if focused {
                self.p.label
            } else {
                self.p.soft.bold()
            },
        );
    }
    fn music_browse(&mut self, x: u16, w: u16, top: u16, bottom: u16) {
        use crate::app::browse::Entry;
        let a = self.app;
        let height = usize::from(bottom - top);
        let count = a.browse_len();
        let offset = a
            .browse
            .saturating_sub(height / 2)
            .min(count.saturating_sub(height));
        let width = w - u16::from(count > height);
        let mut y = top;
        for i in offset..(offset + height).min(count) {
            let Some(entry) = a.browse_entry(i) else {
                break;
            };
            if matches!(entry, Entry::Command(Recommendations)) && i > 0 && height >= count + 2 {
                self.line(x + 1, y, w - 2);
                y += 2;
            }
            self.hit(x, y, width, Target::Row(Pane::Browse, i));
            let selected = i == a.browse && a.focus == Pane::Browse;
            if selected {
                self.fill(x, y, width, 1, self.p.select);
                self.row_cursor(x, y);
            }
            let mut ink = if selected { self.p.select } else { self.p.text };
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
                Entry::Reload(_) => {
                    if !selected {
                        ink = self.p.focus;
                    }
                    4
                }
                Entry::Command(_) => 2,
            };
            self.clipped(x + indent, y, width - indent, &a.browse_title(i), ink);
            y += 1;
        }
        self.scrollbar(x + w - 1, top, height, offset, count, Some(Pane::Browse));
    }

    fn browse(&mut self, x: u16, w: u16) {
        let a = self.app;
        let top = a.frame_top() + 1;
        let bottom = a.frame_bottom(self.area.height);
        self.sidebar_surface(x, w, Pane::Browse);
        if a.music_page().is_some() {
            self.music_browse(x, w, top + 1, bottom);
            return;
        }
        if a.wide() {
            self.line(x + 1, top + 7, w - 2);
            self.put(x + 2, top + 8, 12, "SAVED", self.p.soft.bold())
        }
        let sidebar = a.sidebar();
        let offset = (a.browse + 1).saturating_sub((bottom - top - 1) as usize);
        for (i, _) in sidebar.iter().enumerate().skip(offset) {
            let y = top
                + if a.wide() {
                    [2, 3, 4, 10, 11, 12, 16, 18, 19, 20][i]
                } else {
                    1 + (i - offset) as u16
                };
            if y >= bottom {
                break;
            }
            self.hit(x, y, w, Target::Row(Pane::Browse, i));
            let sel = i == a.browse;
            let focused = sel && a.focus == Pane::Browse;
            if focused {
                self.fill(x, y, w, 1, self.p.select);
                self.row_cursor(x, y);
            } else if sel {
                self.put(x, y, 1, self.glyph("*", "·"), self.p.marked);
            }
            let title = a.browse_title(i);
            let indent = if title.width() as u16 > w - 2 { 1 } else { 2 };
            self.put(
                x + indent,
                y,
                w - indent,
                title,
                if focused {
                    self.p.select
                } else if sel {
                    self.p.text.bold()
                } else {
                    self.p.text
                },
            );
        }
    }
}

/// A private, keyboard-only prompt. Never accept consent on a clipped screen.
pub fn login_rect(area: Rect, title: &str, lines: &[&str], hints: &[String]) -> Rect {
    let footer = hints.join("   ");
    let w = lines
        .iter()
        .copied()
        .chain([footer.as_str(), title])
        .map(UnicodeWidthStr::width)
        .max()
        .unwrap_or(0)
        .max(66);
    let w = u16::try_from(w).unwrap_or(u16::MAX).saturating_add(6);
    let h = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(7)
        .max(12);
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
    use ratatui::widgets::{Block, Widget};
    let p = Palette::new(config.ui.theme, config, no_color, false);
    let area = buf.area;
    if area.is_empty() {
        return false;
    }
    buf.set_style(area, p.base);
    let footer = hints.join("   ");
    let rect = login_rect(area, title, lines, hints);
    let (w, h) = (rect.width, rect.height);
    if area.width < w || area.height < h || lines.len() > usize::from(h.saturating_sub(7)) {
        buf.set_stringn(
            area.x,
            area.y,
            format!(
                "Resize to {w}x{h} to continue or press {}",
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
