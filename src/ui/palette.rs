//! One mapping from interface roles to the active theme, including monochrome.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) base: Style,
    pub(super) panel: Style,
    pub(super) bar: Style,
    pub(super) text: Style,
    pub(super) soft: Style,
    pub(super) rule: Style,
    pub(super) focus: Style,
    pub(super) info: Style,
    pub(super) success: Style,
    pub(super) warning: Style,
    pub(super) error: Style,
    pub(super) label: Style,
    pub(super) select: Style,
    pub(super) playing: Style,
    pub(super) marked: Style,
    pub(super) brand: Style,
    pub(super) play: Style,
    pub(super) pause: Style,
    pub(super) chrome: Style,
    pub(super) cursor: Style,
}

impl Palette {
    pub(super) fn playback_status(self, status: Status) -> Style {
        match status {
            Status::Failed(_) => self.error,
            Status::Recovering => self.warning,
            Status::Loading | Status::Buffering(_) => self.info.bold(),
            _ => self.text.bold(),
        }
    }

    pub(super) fn feedback(self, buf: &mut Buffer, rect: Rect, pressed: bool) {
        let selected = Some(buf[rect.as_position()].bg) == self.bar.bg;
        buf.set_style(rect, self.feedback_style(selected, pressed));
    }

    pub(super) fn feedback_style(self, selected: bool, pressed: bool) -> Style {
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

    pub(super) fn new(theme: Theme, config: &crate::config::Config, no_color: bool) -> Self {
        Self::transition(theme, theme, 8, config, no_color)
    }

    pub(super) fn transition(
        original: Theme,
        theme: Theme,
        strength: u16,
        config: &crate::config::Config,
        no_color: bool,
    ) -> Self {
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
                info: Style::new(),
                success: Style::new().bold(),
                warning: Style::new().bold(),
                error: Style::new().bold(),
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
        if theme == Theme::Terminal {
            let roles = &config.roles;
            let focus = make(roles.focus.map_or(Cyan, |c| c.0));
            let select = make(roles.selection.map_or(Magenta, |c| c.0)).bold();
            let playing = make(roles.playing.map_or(Green, |c| c.0));
            return Self {
                base: Style::reset(),
                panel: Style::reset(),
                bar: Style::reset(),
                text: make(Reset),
                soft: make(DarkGray),
                rule: make(DarkGray),
                focus: focus.bold(),
                info: make(Blue),
                success: make(Green).bold(),
                warning: make(Yellow).bold(),
                error: make(Red).bold(),
                label: focus.bold(),
                select,
                playing,
                marked: make(roles.marked.map_or(Yellow, |c| c.0)).bold(),
                brand: focus,
                play: playing,
                pause: make(Red),
                chrome: make(DarkGray),
                cursor: select,
            };
        }
        let base = original.colors();
        let c = theme.colors();
        let color = |value: u32| {
            let [_, r, g, b] = value.to_be_bytes();
            Rgb(r, g, b)
        };
        let rgb = |from, to| {
            let target = color(to);
            if strength == 8 {
                target
            } else {
                surface::tint(Some(color(from)), Some(target), strength).unwrap_or(target)
            }
        };
        let text = make(rgb(base.foreground, c.foreground));
        let accent = make(rgb(base.primary, c.primary));
        Self {
            base: text.bg(rgb(base.base, c.base)),
            panel: text.bg(rgb(base.panel, c.panel)),
            bar: text.bg(rgb(base.selection, c.selection)),
            text,
            soft: make(rgb(base.subtext, c.subtext)),
            rule: make(rgb(base.border, c.border)),
            focus: accent.bold(),
            info: make(rgb(base.ansi[12], c.ansi[12])),
            success: make(rgb(base.ansi[10], c.ansi[10])).bold(),
            warning: make(rgb(base.ansi[11], c.ansi[11])).bold(),
            error: make(rgb(base.ansi[9], c.ansi[9])).bold(),
            label: accent.bold(),
            select: make(rgb(base.ansi[15], c.ansi[15]))
                .bg(rgb(base.selection, c.selection))
                .bold(),
            playing: make(rgb(base.tertiary, c.tertiary)),
            marked: make(rgb(base.secondary, c.secondary)).bold(),
            brand: accent,
            play: make(rgb(base.ansi[10], c.ansi[10])),
            pause: make(rgb(base.ansi[9], c.ansi[9])),
            chrome: make(rgb(base.muted, c.muted)),
            cursor: accent.bold(),
        }
    }
}
