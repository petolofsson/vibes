//! A panel owns its border and fill. Padding only moves the content inside it.
use super::*;
use ratatui::widgets::{Block, Padding};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Surfaces {
    pub browse: Option<Surface>,
    pub info: Option<Surface>,
    pub player: Option<Surface>,
    pub dialog: Option<Surface>,
    pub buttons: Option<[Surface; 2]>,
}

/// Optional pixel trim for terminals that can paint fractions of a cell.
/// The regular text frame is always complete without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub rect: Rect,
    pub outside: [u8; 3],
    pub inside: [u8; 3],
    pub stroke: [u8; 3],
    /// Uninterrupted horizontal rules, excluding labels, buttons and junctions.
    pub top_rule: Rect,
    pub bottom_rule: Rect,
    /// Reserve a gap in a sidebar divider only when it has a collapse control.
    pub has_handle: bool,
}

fn mix(a: [u8; 3], b: [u8; 3], parts: u16) -> [u8; 3] {
    std::array::from_fn(|i| {
        ((u16::from(a[i]) * (8 - parts) + u16::from(b[i]) * parts + 4) / 8) as u8
    })
}

fn color([r, g, b]: [u8; 3]) -> Color {
    Color::Rgb(r, g, b)
}

fn rgb(color: Option<Color>) -> Option<[u8; 3]> {
    match color? {
        Color::Rgb(r, g, b) => Some([r, g, b]),
        _ => None,
    }
}

pub(super) fn tint(from: Option<Color>, to: Option<Color>, parts: u16) -> Option<Color> {
    Some(color(mix(rgb(from)?, rgb(to)?, parts)))
}

/// Keep the native border on its existing background. A missing graphics
/// tile must not expose a rectangular patch outside the frame.
pub(super) fn inset(buf: &mut Buffer, outer: Rect, p: Palette) -> Option<Surface> {
    let inner = Block::bordered().inner(outer);
    buf.set_style(inner, p.panel);
    Some(Surface {
        rect: outer,
        outside: rgb(p.base.bg)?,
        inside: rgb(p.panel.bg)?,
        stroke: rgb(p.rule.fg)?,
        top_rule: Rect::new(inner.x, outer.top(), inner.width, 1),
        bottom_rule: Rect::new(inner.x, outer.bottom() - 1, inner.width, 1),
        has_handle: false,
    })
}

fn blend_edges(buf: &mut Buffer, surface: Surface) {
    let Surface {
        rect: outer,
        outside,
        inside,
        stroke,
        ..
    } = surface;
    let inner = Block::bordered().inner(outer);
    // Box glyphs bisect their cells. Use half coverage on the edges, keeping
    // the outer corners clear. Never extend the solid fill outside the stroke.
    let edge = Style::new()
        .fg(color(stroke))
        .bg(color(mix(outside, inside, 4)));
    for y in [outer.top(), outer.bottom() - 1] {
        buf.set_style(Rect::new(inner.x, y, inner.width, 1), edge);
        for x in [outer.left(), outer.right() - 1] {
            buf[(x, y)].set_fg(color(stroke));
        }
    }
    for x in [outer.left(), outer.right() - 1] {
        buf.set_style(Rect::new(x, inner.y, 1, inner.height), edge);
    }
}

impl Screen<'_> {
    pub(super) fn surface(&mut self, bounds: Rect, player: bool) -> Option<Surface> {
        let mut p = self.p;
        let outer = self.rect(bounds.x, bounds.y, bounds.width, bounds.height);
        if player && let Some(bg) = tint(p.panel.bg, p.bar.bg, 1) {
            p.panel = p.panel.bg(bg);
            p.rule = p.rule.fg(tint(p.rule.fg, p.pause.fg, 1)?);
        }
        let surface = inset(self.buf, outer, p)?;
        if self.app.expanded_playbar() {
            blend_edges(self.buf, surface);
        }
        (!self.plain).then_some(surface)
    }

    pub(super) fn stacked_surface(&mut self, tabs: u16, bottom: u16) {
        let outer = self.rect(0, tabs, self.area.width, bottom - tabs + 1);
        // Keep the text border on the page background, including the tab
        // labels and arrow. A blended cell would bleed past the outline.
        self.surfaces.info = inset(self.buf, outer, self.p).filter(|_| !self.plain);
    }

    pub(super) fn sidebar_surface(&mut self, x: u16, w: u16, pane: Pane) {
        let top = self.app.frame_top();
        let bottom = self.app.frame_bottom(self.area.height);
        let bounds = Rect::new(x - 1, top, w + 2, bottom - top + 1);
        // An inline timeline shares this border with playback controls.
        let surface = self
            .surface(bounds, false)
            .filter(|_| self.app.expanded_playbar())
            .map(|mut s| {
                s.has_handle = true;
                s
            });
        match pane {
            Pane::Browse => self.surfaces.browse = surface,
            Pane::Lyrics | Pane::Related | Pane::Comments | Pane::Queue => {
                self.surfaces.info = surface;
            }
            _ => {}
        }
    }

    pub(super) fn dialog_surface(&mut self, bounds: Rect, top_rule: Rect, divider: Option<u16>) {
        let Rect {
            x,
            y,
            width,
            height,
        } = bounds;
        self.clear(x, y, width, height, self.p.base);
        self.frame(x, y, width, height);
        self.surfaces.dialog = self.surface(bounds, false).map(|mut surface| {
            surface.top_rule = top_rule;
            if let Some(col) = divider {
                // Help's logo has a vertical separator through both rules.
                let left = Rect::new(surface.rect.x, surface.rect.y, col, height);
                surface.top_rule = surface.top_rule.intersection(left);
                surface.bottom_rule = surface.bottom_rule.intersection(left);
            }
            surface
        });
    }

    pub(super) fn player_surface(&mut self, top: u16) -> Rect {
        let bounds = Rect::new(0, top, self.area.width, 5);
        self.frame(bounds.x, bounds.y, bounds.width, bounds.height);
        self.surfaces.player = self.surface(bounds, true);
        Block::bordered()
            .padding(Padding::horizontal(3))
            .inner(bounds)
    }
}
