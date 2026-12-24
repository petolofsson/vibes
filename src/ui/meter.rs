//! Both renderers use the same audio envelopes. The pixel grid follows the
//! proportions of docs/previews/audio-meter, independent of terminal size.
use super::*;
use crate::playback::{Effects, MeterStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterFrame {
    pub rect: Rect,
    primary: [u8; 3],
    secondary: [u8; 3],
    shape: Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Spectrum { bars: [u8; 96], caps: [u8; 96] },
    Echo([u8; 192]),
    Tide { levels: [u8; 3], phase: u16 },
}

impl Shape {
    fn new(fx: &Effects) -> Self {
        match fx.meter {
            MeterStyle::Off => unreachable!("checked by caller"),
            MeterStyle::Spectrum => {
                // Three measured bands drive overlapping groups of columns.
                // Keep the peaks of the last half second with a falling cap.
                let mut bars = [0; 96];
                let mut caps = [0; 96];
                for (age, levels) in fx.history.iter().rev().take(6).enumerate() {
                    let t = fx.phase - age as f32 * 0.16;
                    for (i, cap) in caps.iter_mut().enumerate() {
                        let x = i as f32 / 95.;
                        let [a, b, c] = levels.map(f32::from);
                        let energy = a * (1. - x).powi(2) + b * 2. * x * (1. - x) + c * x * x;
                        let chord = 0.72
                            + 0.24 * (x * 24. + 2. * t).sin()
                            + 0.18 * (x * 47. - 3. * t).sin()
                            + 0.1 * (x * 79. + 5. * t).sin();
                        let detail =
                            0.94 + 0.22 * (i as f32 * 7.33 + (t * 3. + i as f32).sin()).sin();
                        let h = (energy * chord * detail * 0.18).round().clamp(0., 15.) as u8;
                        if age == 0 {
                            bars[i] = h;
                        }
                        *cap = (*cap).max(h.saturating_sub(age as u8));
                    }
                }
                Self::Spectrum { bars, caps }
            }
            MeterStyle::Echo => {
                // Recover linear amplitude from log RMS. A transient has a
                // sharp attack and trails off across six thin mirrored strokes.
                let mut trail = [0; 192];
                let mut last = None;
                for (group, sample) in trail.chunks_exact_mut(6).zip(fx.history) {
                    let linear = sample.map(|v| {
                        if v == 0 {
                            0.
                        } else {
                            10_f32.powf((f32::from(v) - 100.) / 40.)
                        }
                    });
                    let power = linear.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let attack = (power - last.unwrap_or(power)).max(0.);
                    for (i, point) in group.iter_mut().enumerate() {
                        let level =
                            power * 0.57 + 0.24 * linear[i % 3] + attack * (1. - i as f32 / 6.);
                        *point = (100. * level.min(1.).powf(1.35)) as u8;
                    }
                    last = Some(power);
                }
                Self::Echo(trail)
            }
            MeterStyle::Tide => Self::Tide {
                levels: fx.bars,
                phase: (fx.phase * 1000.) as u16,
            },
        }
    }

    fn height(&self, x: f32) -> u8 {
        match self {
            Self::Spectrum { bars, .. } => bars[(x * 95.).round() as usize] * 6,
            Self::Echo(trail) => trail[(x * 191.).round() as usize],
            Self::Tide { levels, phase } => {
                (0..3)
                    .map(|i| wave(levels[i], *phase, x, i))
                    .max()
                    .unwrap_or_default()
                    * 4
            }
        }
    }
}

fn wave(level: u8, phase: u16, x: f32, layer: usize) -> u8 {
    let motion = f32::from(phase) / 1000.;
    let t = if layer == 1 { -motion } else { motion } + layer as f32 * 5.;
    let shape = 0.54
        + 0.22 * (x * 13. + t).sin()
        + 0.15 * (x * 23. - t * 0.62).sin()
        + 0.08 * (x * 41. + t).sin();
    let rise = f32::from(level) / 100. * (0.19 + shape * 0.85) * (1. - 0.19 * layer as f32);
    (rise * 24.).round().min(24.) as u8
}

impl MeterFrame {
    pub const WIDTH: usize = 576;
    pub const HEIGHT: usize = 48;

    // Compact borders cross the middle of the first and last cells. Pad
    // the raster by half a cell at each end so peaks stay inside the stroke.
    pub fn pixel_height(&self) -> usize {
        if self.rect.height == 4 {
            64
        } else {
            Self::HEIGHT
        }
    }

    pub fn rgba(&self) -> Vec<u8> {
        const W: usize = MeterFrame::WIDTH;
        const H: usize = MeterFrame::HEIGHT;
        let padding = (self.pixel_height() - H) / 2;
        let mut pixels = vec![0; W * self.pixel_height() * 4];
        let mut line = |x: usize, y: usize, width: usize, color: [u8; 3], alpha: u8| {
            let at = ((padding + y) * W + x) * 4;
            for pixel in pixels[at..at + width * 4].chunks_exact_mut(4) {
                // Straight alpha over transparent pixels, including overlapping crests.
                let back = u32::from(pixel[3]) * (255 - u32::from(alpha)) / 255;
                let total = back + u32::from(alpha);
                for i in 0..3 {
                    pixel[i] = ((u32::from(color[i]) * u32::from(alpha)
                        + u32::from(pixel[i]) * back)
                        / total) as u8;
                }
                pixel[3] = total as u8;
            }
        };
        let gradient = |n: usize| {
            std::array::from_fn(|i| {
                ((usize::from(self.primary[i]) * (24 - n) + usize::from(self.secondary[i]) * n)
                    / 24) as u8
            })
        };
        match &self.shape {
            Shape::Spectrum { bars, caps } => {
                for (i, (&bar, &cap)) in bars.iter().zip(caps).enumerate() {
                    for j in 0..usize::from(bar) {
                        let y = H - 3 * (j + 1) + 1;
                        let color = gradient((j * 4).saturating_sub(32));
                        for row in y..y + 2 {
                            line(i * 6, row, 5, color, 42 + 5 * j as u8);
                        }
                    }
                    if cap > 0 {
                        let y = H - 3 * usize::from(cap) - 3;
                        line(
                            i * 6,
                            y,
                            5,
                            gradient((24usize.saturating_sub(y)).min(24)),
                            150,
                        );
                    }
                }
            }
            Shape::Echo(trail) => {
                for (i, &height) in trail.iter().enumerate() {
                    if height == 0 {
                        continue;
                    }
                    let radius = ((usize::from(height) * 24 + 50) / 100).max(1);
                    for offset in 0..radius {
                        let color = gradient(24 - offset);
                        line(i * 3, 23 - offset, 2, color, 66 + height);
                        line(i * 3, 24 + offset, 2, color, 66 + height);
                    }
                }
            }
            Shape::Tide { levels, phase } => {
                for (layer, &level) in levels.iter().enumerate() {
                    let color = if layer == 1 {
                        self.secondary
                    } else {
                        self.primary
                    };
                    for x in 0..192 {
                        let top = H - 2 * usize::from(wave(level, *phase, x as f32 / 192., layer));
                        for y in top..H {
                            line(
                                x * 3,
                                y,
                                3,
                                color,
                                if y == top { 120 } else { [48, 39, 50][layer] },
                            );
                        }
                    }
                }
            }
        }
        pixels
    }
}
fn glyph(style: MeterStyle, height: u8, plain: bool) -> &'static str {
    let steps = match (style, plain) {
        (MeterStyle::Echo, true) => [" ", ".", ":", ":", "|", "|", "I", "I", "#"],
        (MeterStyle::Echo, false) => [" ", "·", "▪", "▪", "│", "│", "┃", "┃", "▍"],
        (_, true) => [" ", ".", ":", "-", "=", "+", "*", "#", "@"],
        _ => [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"],
    };
    steps[usize::from((u16::from(height) * 8 + 45) / 90).min(8)]
}

impl Screen<'_> {
    pub(super) fn meter_background(&mut self, content: Rect) {
        let fx = &self.app.player.effects;
        if fx.meter == MeterStyle::Off || !effects::visible(self.app) {
            return;
        }
        let rect = self.rect(1, content.top(), self.area.width - 2, content.height);
        let shape = Shape::new(fx);
        if self.graphics
            && !self.plain
            && let (Some(primary), Some(secondary)) = (
                surface::rgb(self.p.brand.fg),
                surface::rgb(self.p.marked.fg),
            )
            && matches!(self.p.base.bg, Some(Color::Rgb(..)))
        {
            let rect = if let Some(player) = self.surfaces.player {
                // Transparent edge tiles supply the rounded outline. Remove
                // the underlying box glyphs before drawing the controls.
                let [r, g, b] = player.inside;
                let inner = player.rect.inner(ratatui::layout::Margin::new(1, 1));
                for pos in player.rect.positions().filter(|&p| !inner.contains(p)) {
                    self.buf[pos].set_char(' ').set_bg(Color::Rgb(r, g, b));
                }
                player.rect
            } else {
                rect
            };
            self.surfaces.meter = Some(MeterFrame {
                rect,
                primary,
                secondary,
                shape,
            });
            return;
        }
        let expanded = self.app.expanded_playbar();
        let base = Some(self.buf[rect.as_position()].bg);
        for x in rect.left()..rect.right() {
            let frac = f32::from(x - rect.left()) / f32::from(rect.width - 1);
            let height = shape.height(frac);
            if height == 0 {
                continue;
            }
            let ink = if fx.meter == MeterStyle::Echo || height > 72 {
                self.p.marked.fg
            } else {
                self.p.pause.fg
            };
            // Use fine tints instead of hard-edged rectangles around the text.
            for y in [rect.top(), rect.bottom() - 1] {
                let depth = if y == rect.top() && fx.meter != MeterStyle::Echo {
                    height.saturating_sub(45)
                } else {
                    height
                };
                if let (Some(bg), Some(fg)) = (surface::rgb(base), surface::rgb(ink)) {
                    let weight = u16::from(depth) / if expanded { 5 } else { 3 };
                    let [r, g, b] = std::array::from_fn(|i| {
                        ((u16::from(bg[i]) * (100 - weight) + u16::from(fg[i]) * weight) / 100)
                            as u8
                    });
                    self.buf[(x, y)].set_bg(Color::Rgb(r, g, b));
                }
            }
            if expanded {
                let cell = &mut self.buf[(x, rect.top() + 1)];
                cell.set_symbol(glyph(fx.meter, height, self.plain));
                if let Some(fg) = surface::tint(base, ink, 3 + u16::from(height > 64)) {
                    cell.set_fg(fg);
                }
            }
        }
    }
    // Short monochrome layouts have neither a free row nor RGB backgrounds.
    pub(super) fn compact_meter(&mut self, x: u16, y: u16) -> bool {
        let fx = &self.app.player.effects;
        if fx.meter == MeterStyle::Off
            || !effects::visible(self.app)
            || matches!(self.p.panel.bg, Some(Color::Rgb(..)))
        {
            return false;
        }
        let shape = Shape::new(fx);
        for i in 0..4 {
            let frac = if fx.meter == MeterStyle::Echo {
                1. - f32::from(3 - i) / (fx.history.len() - 1) as f32
            } else {
                f32::from(i) / 3.
            };
            let height = shape.height(frac);
            self.put(
                x + i,
                y,
                1,
                glyph(fx.meter, height, self.plain),
                self.p.play,
            );
        }
        true
    }
}
