//! Draw only in existing cells, using the last sample at the playhead.
use super::*;

pub(super) fn visible(app: &App) -> bool {
    let player = &app.player;
    player.effects.active()
        && player.status == Status::Playing
        && !player.paused
        && !player.muted
        && player.volume_step() != 0
        && app.layer.is_none()
}

fn dancing(app: &App) -> bool {
    let fx = &app.player.effects;
    fx.dancing() && visible(app) && fx.bars.iter().any(|&v| v > 8)
}

// Change the whole palette, including panels and pixel borders. Only the
// projection changes. Editors and theme previews always see the real theme.
pub(super) fn theme(app: &App) -> (Theme, u16) {
    let original = app.theme();
    if !dancing(app) || original == Theme::Terminal {
        return (original, 8);
    }
    let themes = Theme::PRESETS;
    let start = themes
        .iter()
        .position(|&t| t == original)
        .unwrap_or_default();
    let dance = &app.player.effects.dance;
    let step = dance.theme as usize % themes.len();
    (themes[(start + 1 + step) % themes.len()], dance.strength())
}

impl Screen<'_> {
    pub(super) fn scramble(&mut self) {
        if !dancing(self.app) {
            return;
        }
        let fx = &self.app.player.effects;
        let [bass, mid, high] = fx.bars.map(u32::from);
        let dance = &fx.dance;
        let phase = dance.tick % 65536;
        let kick = dance.beat % 65536;
        let strength = dance.strength();
        let width = u32::from(self.area.width);
        let height = u32::from(self.area.height);
        let reach = (width / 2 + height).max(1);
        let wave = dance.wave(reach);
        let colors = Theme::PRESETS.map(|theme| {
            let [_, r, g, b] = theme.colors().primary.to_be_bytes();
            Color::Rgb(r, g, b)
        });
        let paint = matches!(self.p.base.bg, Some(Color::Rgb(..)));
        // Each cell turns at its own speed. Rotate whole graphemes and leave
        // their continuation cells, layout, and mouse targets in place.
        const REEL: &[u8] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789@#$%&!?abcdefghijklmnopqrstuvwxyz";
        for pos in self.area.positions() {
            let cell = &mut self.buf[pos];
            let symbol = cell.symbol();
            if symbol == " " {
                continue;
            }
            let (x, y) = (u32::from(pos.x), u32::from(pos.y));
            let seed = (x + 257 * y).wrapping_mul(0x9e3779b9) >> 16;
            // A stable threshold lets the same cells unwind on the way out.
            if !dance.includes(seed) {
                continue;
            }
            let turn = seed + phase * (1 + seed % 13) + kick * 9;
            if matches!(symbol, "|" | "│") {
                cell.set_char(['|', '/', '-', '\\'][turn as usize % 4]);
            } else if let Some(ch) = symbol.chars().next().filter(|c| c.is_alphanumeric()) {
                let next = match symbol.width() {
                    1 => {
                        // Skip the original character without duplicating its
                        // neighbour on two consecutive turns.
                        let skip = REEL.iter().position(|&b| char::from(b) == ch);
                        let i = turn as usize % (REEL.len() - usize::from(skip.is_some()));
                        char::from(REEL[i + usize::from(skip.is_some_and(|s| s <= i))])
                    }
                    2 if !self.plain => {
                        // Fullwidth Latin letters occupy exactly two cells.
                        let c = char::from_u32(0xff21 + turn % 26).unwrap_or('Ａ');
                        if c == ch { '＃' } else { c }
                    }
                    _ => continue,
                };
                cell.set_char(next);
            } else {
                continue;
            }
            if paint {
                // Intersect diagonal ribbons with an expanding ring on kicks.
                let radius = (x - u32::from(self.area.x)).abs_diff(width / 2)
                    + 2 * (y - u32::from(self.area.y)).abs_diff(height / 2);
                let stripe = (x + 3 * y + phase * 2 + mid / 7) / 7;
                let ring = (radius + 11 * kick + bass / 5) / 9;
                let mut color = colors[((stripe + ring + high / 14) % 6) as usize];
                if dance.pulse > 0 && radius.abs_diff(wave) <= reach / 7 {
                    color = surface::tint(Some(color), Some(Color::Rgb(255, 255, 255)), 5)
                        .unwrap_or(color);
                }
                if strength < 8 {
                    color = surface::tint(Some(cell.fg), Some(color), strength).unwrap_or(color);
                }
                cell.set_fg(color);
            }
        }
    }
}
