//! Static terminal rendition of the owner's artwork in assets/vibes.png.
use super::Screen;
use unicode_width::UnicodeWidthStr;

pub(super) const FULL: &[&str] = &[
    "                            .^.",
    "                            ░░░",
    "                            ▒▒▒",
    "            ---         . . ▓▓▓",
    "            ░░░         [|] ▇▇▇",
    "        --- ▒▒▒         ▒▒▒ ▇▇▇",
    "        ░░░ ▓▓▓         ▓▓▓ ▇▇▇  `  .^.",
    "     -  ▓▓▓ ▇▇▇         ▇▇▇ ▇▇▇ [#] [|]",
    "    [|] ▇▇▇ ▇▇▇  `   #  ▇▇▇ ▇▇▇ [#] ░░░",
    "[|] ▒▒▒ ▇▇▇ ▇▇▇ [#] [#] ▇▇▇ ▇▇▇ ▓▓▓ ▒▒▒",
    "░░░ ▓▓▓ ▇▇▇ ▇▇▇ ▓▓▓ ▓▓▓ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇",
    "▒▒▒ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇",
    "▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇ ▇▇▇",
];
pub(super) const COMPACT: &[&str] = &[
    "                     ^^",
    "                     ░░",
    "                     ▒▒",
    "         --       .. ▓▓",
    "         ░░       [] ▇▇",
    "      -- ▒▒       ▒▒ ▇▇    ..",
    "      ░░ ▓▓       ▓▓ ▇▇  # []",
    "   [] ▓▓ ▇▇  # #  ▇▇ ▇▇ ## ░░",
    "[] ▒▒ ▇▇ ▇▇ ▒▒ ▓▓ ▇▇ ▇▇ ▒▒ ▒▒",
    "░░ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇",
    "▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇",
];
pub(super) const SMALL: &[&str] = &[
    "                     ^^",
    "         --       .. ░░",
    "      -- ░░       ▒▒ ▒▒    ..",
    "   [] ▒▒ ▓▓  # #  ▓▓ ▇▇ ## ░░",
    "[] ▓▓ ▇▇ ▇▇ ▒▒ ▓▓ ▇▇ ▇▇ ▒▒ ▒▒",
    "▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇ ▇▇",
];
pub(super) const WORD: &[&str] = &[
    "        ▀   █",
    "█   █  ▀█   █▄▀▀▄ ▄▀▀▀▄ ▄▀▀▀▀",
    "▀▄ ▄▀   █   █▄  █ █▀▀▀▀  ▀▀▀▄",
    "  ▀   ▀▀▀▀▀ ▀ ▀▀   ▀▀▀▀ ▀▀▀▀",
];

pub(super) struct Mark {
    bars: &'static [&'static str],
    pub(super) width: u16,
}

impl Mark {
    // Leave room for both shortcut columns, even with custom aliases.
    pub(super) fn fit(w: u16, h: u16, keys: &[String], labels: &[String]) -> Option<Self> {
        if w < 80 || h < 13 {
            return None;
        }
        let mark = if w >= 112 && h >= 20 {
            Self {
                bars: FULL,
                width: 46,
            }
        } else {
            Self {
                bars: match h {
                    ..=16 => SMALL,
                    17 => &COMPACT[..COMPACT.len() - 1],
                    _ => COMPACT,
                },
                width: 34,
            }
        };
        let controls = (w - mark.width - 2).min(64);
        let column = controls / 3;
        if keys.iter().any(|k| k.width() >= column as usize)
            || labels
                .iter()
                .any(|l| l.width() > (controls - column - 5) as usize)
        {
            return None;
        }
        Some(mark)
    }
}

impl Screen<'_> {
    pub(super) fn help_logo(&mut self, mark: Mark, x: u16, y: u16, h: u16) {
        self.put(x, y, 1, "┬", self.p.rule);
        for row in y + 1..y + h - 1 {
            self.put(x, row, 1, "│", self.p.rule);
        }
        self.put(x, y + h - 1, 1, "┴", self.p.rule);
        let height = mark.bars.len() + 1 + WORD.len();
        let top = y + (h - height as u16) / 2;
        for (lines, row, style) in [
            (mark.bars, top, self.p.brand),
            (WORD, top + mark.bars.len() as u16 + 1, self.p.text),
        ] {
            let width = lines.iter().map(|line| line.width()).max().unwrap_or(0) as u16;
            let left = x + (mark.width + 1 - width) / 2;
            for (i, line) in lines.iter().enumerate() {
                self.put(left, row + i as u16, width, line, style);
            }
        }
    }
}
