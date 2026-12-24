//! The account handoff stays in the same frame through the channel check.
use super::{Palette, logo, prompt_border, surface};
use crate::app::info::wrap;
use crate::{
    actions::Action::{self, *},
    app::mouse::Feedback,
    config::Config,
};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    widgets::{Block, Widget},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy)]
pub struct Access {
    pub private_audio: bool,
    pub comments: bool,
    pub cache: bool,
    pub remember: bool,
}

#[derive(Clone, Copy)]
pub enum Stage<'a> {
    Consent { expired: bool },
    Launching,
    Manual(&'a str),
    Browser,
    Retry(&'static str),
    Connecting,
    Opening,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Details(usize),
    Terms,
    Remember,
    Accept,
    Exit,
}

#[derive(Default)]
pub struct Interaction {
    pub pointer: Feedback<Target>,
    pub focus: Option<Target>,
}

#[derive(Default)]
pub struct Controls {
    pub surfaces: super::Surfaces,
    rows: [Rect; 3],
    terms: Rect,
    remember: Rect,
    accept: Rect,
    exit: Rect,
}

impl Controls {
    pub fn step(&self, focus: Option<Target>, backwards: bool) -> Target {
        let order = [
            Target::Accept,
            Target::Exit,
            Target::Details(0),
            Target::Details(1),
            Target::Details(2),
            Target::Remember,
        ];
        let count = if self.rows[0].is_empty() {
            2
        } else {
            order.len()
        };
        let index = order
            .iter()
            .position(|&t| Some(t) == focus)
            .unwrap_or_default();
        order[(index + if backwards { count - 1 } else { 1 }) % count]
    }

    fn area(&self, target: Target) -> Rect {
        match target {
            Target::Accept => self.accept,
            Target::Exit => self.exit,
            Target::Terms => self.terms,
            Target::Remember => self.remember,
            Target::Details(i) => self.rows.get(i).copied().unwrap_or_default(),
        }
    }

    pub fn hit(&self, point: Position) -> Option<Target> {
        if self.accept.contains(point) {
            return Some(Target::Accept);
        }
        if self.exit.contains(point) {
            return Some(Target::Exit);
        }
        if self.remember.contains(point) {
            return Some(Target::Remember);
        }
        if self.terms.contains(point) {
            return Some(Target::Terms);
        }
        self.rows
            .iter()
            .position(|row| row.contains(point))
            .map(Target::Details)
    }
}

const TERMS: &str = "YouTube Terms & vibes privacy notice";

fn status(stage: Stage<'_>) -> (&str, &str) {
    match stage {
        Stage::Consent { .. } => unreachable!("consent has its own layout"),
        Stage::Retry(message) => (message, ""),
        Stage::Launching => ("Opening your browser for Google sign-in...", ""),
        Stage::Browser => (
            "Finish signing in with Google in your browser.",
            if cfg!(target_os = "linux") {
                "If the browser is behind vibes, switch to it with Alt+Tab."
            } else {
                "Switch to your browser if it opened behind vibes."
            },
        ),
        Stage::Manual(link) => (
            "No browser window? Open this one-time link within 2 minutes.",
            link,
        ),
        Stage::Connecting => ("Completing Google sign-in...", ""),
        Stage::Opening => ("Signed in. Opening your playlists...", ""),
    }
}

impl Access {
    fn agreement(self) -> &'static str {
        if self.private_audio {
            "I have provider permission for these tools and this music."
        } else if self.remember {
            "Use the OS keyring to skip sign-in on future launches."
        } else {
            "Tokens stay in memory. Google may retain access."
        }
    }

    fn summary(&self, radio: bool, audio_cache: bool) -> [[&'static str; 3]; 3] {
        let library = [
            if self.comments {
                "Your library / Confirm to add or remove songs"
            } else {
                "Your library / Read only"
            },
            "Highlighting owned playlists preloads up to 50 songs.",
            if self.private_audio && self.cache && audio_cache {
                "Save audio & lists 7 days. Public Browse 24h."
            } else if self.cache {
                "Playlists 7 days, public Browse 24h. Filters stay local."
            } else {
                "Cache off. Metadata and filters stay in this session."
            },
        ];
        let music = if self.private_audio {
            [
                "In-app audio & lyrics / ~15s intros from queued songs",
                "Unofficial tools get song links, searches and song IDs.",
                if radio {
                    "Preload lyrics & Related. Radio uses up to 5 recent IDs."
                } else {
                    "Preload lyrics & Related. Automatic radio is off."
                },
            ]
        } else if cfg!(all(target_os = "linux", feature = "linux-dbus")) {
            [
                "YouTube Music in your browser",
                "Opening a song shares a track link with your desktop.",
                "Playback keys check local media sessions for that song.",
            ]
        } else {
            [
                "YouTube Music in your browser",
                "vibes displays a track link for you to open.",
                "Control playback directly in YouTube Music.",
            ]
        };
        let activity = if self.comments {
            [
                if self.private_audio {
                    "Public comments preload via your account as songs play"
                } else {
                    "Public comments"
                },
                "Submit publishes as your channel. Google access includes",
                "editing and deleting videos, comments and captions.",
            ]
        } else {
            [
                "Private notes",
                "Read-only access. Notes stay in this session.",
                "Public comments and replies are off.",
            ]
        };
        [library, music, activity]
    }
}

pub(super) fn artwork(buf: &mut Buffer, rect: Rect, p: Palette) {
    let bars = if rect.height >= 18 && rect.width >= 41 {
        logo::FULL
    } else if rect.height >= 17 {
        logo::COMPACT
    } else {
        logo::SMALL
    };
    let mut y = rect.y + (rect.height - (bars.len() + logo::WORD.len() + 1) as u16) / 2;
    for (lines, style) in [(bars, p.brand), (logo::WORD, p.text)] {
        let width = lines
            .iter()
            .map(|line| line.width())
            .max()
            .unwrap_or_default() as u16;
        let left = rect.x + (rect.width - width) / 2;
        for line in lines {
            buf.set_string(left, y, *line, style);
            y += 1;
        }
        y += 1;
    }
}

const BUTTON_WIDTH: u16 = 21;
const BUTTON_GAP: u16 = 2;

fn decision_button(
    buf: &mut Buffer,
    rect: Rect,
    (target, label): (Target, &str),
    p: Palette,
    plain: bool,
    graphics: bool,
    interaction: &Interaction,
) -> Option<super::Surface> {
    let primary = target == Target::Accept;
    let mut fill = if primary {
        surface::tint(p.text.fg, p.brand.fg, 4).map_or(p.select, |fg| p.select.fg(fg))
    } else {
        p.panel.patch(p.text.bold())
    };
    let mut stroke = if primary { p.brand } else { p.soft };
    let middle = rect.y + rect.height / 2;
    if interaction.focus == Some(target) {
        buf.set_string(rect.x - 1, middle, if plain { ">" } else { "›" }, p.marked);
        stroke = p.marked;
    }
    if let Some((active, pressed)) = interaction.pointer.active()
        && active == target
    {
        fill = fill.patch(p.feedback_style(primary, pressed));
        stroke = if pressed { p.brand } else { p.text };
    }
    // Box glyphs bisect their cells. Keep the ribbon behind the entire
    // outline, including during hover and press.
    let outline = Block::bordered()
        .border_set(prompt_border(plain))
        .border_style(stroke);
    outline.render(rect, buf);
    // Without pixel trim, use a colored outline and label. A one-line
    // rectangle behind the label would leave a gap before the outline.
    if !graphics && matches!(fill.bg, Some(ratatui::style::Color::Rgb(..))) {
        fill = stroke.bold();
        if interaction.pointer == Feedback::Pressed(target) {
            fill = fill.underlined();
        }
    }
    let surface = surface::inset(
        buf,
        rect,
        Palette {
            base: p.panel,
            panel: fill,
            rule: stroke,
            ..p
        },
    );

    let offset = (rect.width - label.width() as u16) / 2;
    buf.set_string(rect.x + offset, middle, label, fill);
    surface
}

fn finish(
    buf: &mut Buffer,
    controls: &mut Controls,
    p: Palette,
    plain: bool,
    graphics: bool,
    interaction: &Interaction,
    idle: bool,
) {
    if !controls.accept.is_empty() {
        let agree = if idle { "Agree & sign in" } else { "Retry" };
        let decline = if idle { "Decline & exit" } else { "Exit" };
        let [primary, secondary] =
            [(Target::Accept, agree), (Target::Exit, decline)].map(|button| {
                decision_button(
                    buf,
                    controls.area(button.0),
                    button,
                    p,
                    plain,
                    graphics,
                    interaction,
                )
            });
        controls.surfaces.buttons = primary.zip(secondary).map(|(a, b)| [a, b]);
    }
    if let Some((target @ (Target::Terms | Target::Details(_) | Target::Remember), pressed)) =
        interaction.pointer.active()
    {
        let rect = controls.area(target);
        if !rect.is_empty() {
            p.feedback(buf, rect, pressed);
        }
    }
}

/// Keep the opt-in on the same row at every supported size.
fn sign_in_heading(
    buf: &mut Buffer,
    row: Rect,
    p: Palette,
    stage: Stage<'_>,
    remember: bool,
    interaction: &Interaction,
    toggle_key: &str,
) -> Rect {
    let Stage::Consent { expired } = stage else {
        let status = if remember {
            "YouTube / OS keyring for up to 7 days"
        } else {
            "YouTube / Session only"
        };
        buf.set_string(row.x, row.y, status, p.soft);
        return Rect::default();
    };
    let focused = interaction.focus == Some(Target::Remember);
    let label = if remember {
        "[x] Remember me"
    } else {
        "[ ] Remember me"
    };
    let marker = if focused { ">" } else { " " };
    let style = if focused { p.focus } else { p.brand.bold() };
    buf.set_string(row.x, row.y, marker, style);
    buf.set_string(row.x + 1, row.y, label, style);
    let rect = Rect::new(row.x, row.y, 1 + label.len() as u16, 1);
    let note = match (expired, row.width) {
        (true, 0..=55) => "  Expired / keyring 7d",
        (true, _) => "  Expired, sign in again / OS keyring 7d",
        (false, 0..=42) => "  OS keyring up to 7d",
        (false, _) => "  OS keyring up to 7 days",
    };
    buf.set_string(rect.right(), row.y, note, p.soft);
    let hint = format!("  {toggle_key} toggle");
    if !toggle_key.is_empty() && note.width() + hint.width() <= usize::from(row.width - rect.width)
    {
        buf.set_string(rect.right() + note.len() as u16, row.y, hint, p.soft);
    }
    rect
}

/// Fit the exact same disclosures before enabling either keyboard or mouse consent.
fn compact(
    buf: &mut Buffer,
    config: &Config,
    p: Palette,
    graphics: bool,
    access: Access,
    stage: Stage<'_>,
    interaction: &Interaction,
) -> Option<Controls> {
    let area = buf.area;
    let key = |a| config.format_key(config.keys.key(a));
    let idle = matches!(stage, Stage::Consent { .. });
    let actionable = idle || matches!(stage, Stage::Retry(_));
    let width = area.width.max(40);
    let margin = u16::from(width >= 42);
    let col = area.x + margin;
    let body = width - 2 * margin;
    let mut controls = Controls::default();
    let mut lines = Vec::new();
    let mut link_width = 0;
    let sections = access.summary(config.ui.album_radio, config.ui.audio_cache);
    let descriptions = sections.map(|[_, a, b]| format!("{a} {b}"));
    let mut footer = format!("{} cancel", key(Cancel));
    if idle {
        footer = format!(
            "{} select  {} details  {} exit",
            key(Open),
            key(Help),
            key(Cancel)
        );
        for (i, [name, ..]) in sections.into_iter().enumerate() {
            let start = lines.len();
            let style = if interaction.focus == Some(Target::Details(i)) {
                p.focus
            } else {
                p.text.bold()
            };
            lines.extend(wrap(name, body).into_iter().map(|line| (line, style)));
            lines.extend(
                wrap(&descriptions[i], body)
                    .into_iter()
                    .map(|line| (line, p.soft)),
            );
            controls.rows[i] = Rect::new(col, start as u16, body, (lines.len() - start) as u16);
        }
        let start = lines.len();
        lines.extend(
            wrap("I accept the YouTube Terms & vibes privacy notice.", body)
                .into_iter()
                .map(|line| (line, p.marked)),
        );
        controls.terms = Rect::new(col, start as u16, body, (lines.len() - start) as u16);
        lines.extend(
            wrap(access.agreement(), body)
                .into_iter()
                .map(|line| (line, p.soft)),
        );
    } else {
        let (message, note) = status(stage);
        lines.extend(wrap(message, body).into_iter().map(|line| (line, p.focus)));
        if matches!(stage, Stage::Manual(_)) {
            // Keep the entire private URL selectable on a single terminal line.
            link_width = note.width() + 2;
            lines.push((note, p.playing));
        } else if !note.is_empty() {
            lines.extend(wrap(note, body).into_iter().map(|line| (line, p.soft)));
        }
    }
    // The row count above was measured at this width. A narrower recommendation
    // could wrap onto more rows and still leave the actions disabled.
    let required = usize::from(width).max(link_width).max(footer.width());
    let height = lines.len() as u16 + 2 + if actionable { 3 } else { 0 };
    if usize::from(area.width) < required || area.height < height {
        buf.set_stringn(
            area.x,
            area.y,
            format!("Resize to {required}x{height} or {} exit", key(Cancel)),
            area.width.into(),
            p.focus,
        );
        return None;
    }
    let extra = area.height - height;
    let gap = u16::from(idle && extra >= 3);
    let top = area.y + (extra - gap * 3) / 2;
    controls.remember = sign_in_heading(
        buf,
        Rect::new(area.x, top, width, 1),
        p,
        stage,
        access.remember,
        interaction,
        &key(Pause),
    );
    let mut y = top + 1;
    if idle {
        for (i, rect) in controls
            .rows
            .iter_mut()
            .chain([&mut controls.terms])
            .enumerate()
        {
            rect.y += i as u16 * gap;
            if i > 0 && gap > 0 {
                lines.insert(usize::from(rect.y - 1), ("", p.base));
            }
            rect.y += y;
        }
    }
    for (line, style) in lines {
        buf.set_string(col, y, line, style);
        y += 1;
    }
    if actionable {
        let button_width = ((width - BUTTON_GAP - 2) / 2).min(BUTTON_WIDTH);
        let x = area.x + (width - 2 * button_width - BUTTON_GAP) / 2;
        controls.accept = Rect::new(x, y, button_width, 3);
        controls.exit = Rect::new(x + button_width + BUTTON_GAP, y, button_width, 3);
        let panel = Rect::new(area.x, y, width, 3);
        buf.set_style(panel, p.panel);
        y += 3;
    }
    buf.set_stringn(area.x, y, &footer, width.into(), p.soft);
    finish(
        buf,
        &mut controls,
        p,
        config.ui.plain,
        graphics,
        interaction,
        idle,
    );
    Some(controls)
}

/// No active actions or partial links on a clipped screen.
pub fn draw(
    buf: &mut Buffer,
    config: &Config,
    mono: bool,
    graphics: bool,
    access: Access,
    stage: Stage<'_>,
    interaction: &Interaction,
) -> Option<Controls> {
    let p = Palette::new(config.ui.theme, config, mono);
    let area = buf.area;
    if area.is_empty() {
        return None;
    }
    buf.set_style(area, p.base);
    let key = |a: Action| config.format_key(config.keys.key(a));
    let idle = matches!(stage, Stage::Consent { .. });
    let actionable = idle || matches!(stage, Stage::Retry(_));
    let mut hints = Vec::new();
    for (action, label, show) in [
        (Focus, "move", actionable),
        (Open, "select", actionable),
        (Help, "details", idle),
        (Quit, "quit", !actionable),
    ] {
        if show && !config.keys.key(action).is_empty() {
            hints.push((key(action), label));
        }
    }
    let footer_width: usize = hints
        .iter()
        .map(|(k, label)| k.width() + label.len() + 5)
        .sum();
    let exit = format!(
        "{} {}",
        key(Cancel),
        if actionable { "exit" } else { "cancel" }
    );
    let required = 76.max(footer_width + exit.width());
    let graphics =
        graphics && !config.ui.plain && !mono && config.ui.theme != crate::config::Theme::Terminal;
    if usize::from(area.width) < required || area.height < 24 {
        return compact(buf, config, p, graphics, access, stage, interaction);
    }
    let w = area.width.saturating_sub(6).max(required as u16);
    let h = area.height.saturating_sub(4).max(24);
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    let left = x + 3;
    let plain = config.ui.plain;
    buf.set_string(x, y, "vibes", p.text.bold());
    buf.set_string(x + 6, y, if plain { ">" } else { "›" }, p.brand);
    let end = if access.private_audio && w >= 94 {
        x + w - 26
    } else {
        x + w - 8
    };
    let remember = sign_in_heading(
        buf,
        Rect::new(x + 8, y, end - x - 8, 1),
        p,
        stage,
        access.remember,
        interaction,
        &key(Pause),
    );
    if access.private_audio && w >= 94 {
        buf.set_string(x + w - 25, y, "Private preview /", p.soft);
    }
    buf.set_string(x + w - 7, y, "YOUTUBE", p.pause.bold());
    let pair_width = 2 * BUTTON_WIDTH + BUTTON_GAP;
    // Allow 58 cells for the longest message, a gap and both side margins.
    let inline = w >= 6 + 58 + BUTTON_GAP + pair_width;
    let ribbon_height = if inline { 5 } else { 7 };
    // Preserve all 15 permission lines before spending spare rows on spacing.
    let spare = h - ribbon_height - 17;
    let card_top = y + 1 + u16::from(spare > 0);
    let gap = u16::from(spare > 1);
    let tail = u16::from(spare > 2);
    let ribbon = Rect::new(x, y + h - 1 - tail - ribbon_height, w, ribbon_height);
    let card = Rect::new(x, card_top, w, ribbon.y - gap - card_top);
    let frame = Block::bordered()
        .border_set(prompt_border(plain))
        .border_style(p.rule);
    frame.clone().render(card, buf);
    frame.render(ribbon, buf);
    let mut controls = Controls {
        remember,
        ..Controls::default()
    };
    controls.surfaces.dialog = surface::inset(buf, ribbon, p).filter(|_| graphics);
    let art_width = if plain || w < 106 {
        0
    } else {
        (w - 74).min(46)
    };
    if art_width > 0 {
        let panel = surface::tint(p.panel.bg, p.bar.bg, 2).map_or(p.panel, |bg| p.panel.bg(bg));
        let cover = Rect::new(x, card.y, art_width + 2, card.height);
        let edge = cover.right() - 1;
        for row in card.y + 1..card.bottom() - 1 {
            buf.set_string(edge, row, "│", p.rule);
        }
        buf.set_string(edge, card.y, "┬", p.rule);
        buf.set_string(edge, card.bottom() - 1, "┴", p.rule);
        controls.surfaces.browse =
            surface::inset(buf, cover, Palette { panel, ..p }).filter(|_| graphics);
        artwork(
            buf,
            Rect::new(x + 1, card.y + 1, art_width, card.height - 2),
            p,
        );
    }
    let col = left + art_width + u16::from(art_width > 0);
    let extra = card.height - 15;
    let first_rule = card.y + 2 + (extra + 2) / 6;
    let heading = card.y + (first_rule - card.y).div_ceil(2);
    let rule =
        |i: u16| first_rule + (u32::from(card.bottom() - 1 - first_rule) * u32::from(i) / 3) as u16;
    let width = x + w - col - 3;
    let arrow = if plain { ">" } else { "›" };
    buf.set_string(col, heading, "Sign in to YouTube Music", p.text.bold());
    for (i, [name, a, b]) in access
        .summary(config.ui.album_radio, config.ui.audio_cache)
        .into_iter()
        .enumerate()
    {
        let divider = rule(i as u16);
        let bounds = Rect::new(
            col - 1,
            divider + 1,
            width + 2,
            rule(i as u16 + 1) - divider - 1,
        );
        let row = bounds.y + (bounds.height - 3) / 2;
        buf.set_string(
            col,
            divider,
            if plain { "-" } else { "─" }.repeat(width.into()),
            p.rule,
        );
        buf.set_string(col, row, format!("0{}", i + 1), p.brand);
        buf.set_string(col + 4, row, name, p.text.bold());
        buf.set_string(col + 4, row + 1, a, p.soft);
        buf.set_string(col + 4, row + 2, b, p.soft);
        if idle {
            let target = Target::Details(i);
            controls.rows[i] = bounds;
            buf.set_string(col + width - 1, row, arrow, p.marked);
            if interaction.focus == Some(target) {
                buf.set_string(bounds.x, row, arrow, p.marked);
                buf.set_style(Rect::new(col + 4, row, name.width() as u16, 1), p.focus);
            }
        }
    }
    let top = ribbon.y + 1;
    match stage {
        Stage::Consent { .. } => {
            let terms = TERMS;
            buf.set_string(left, top, "I accept the ", p.soft);
            buf.set_string(left + 13, top, terms, p.marked);
            buf.set_string(left + 13 + terms.width() as u16, top, ".", p.soft);
            buf.set_string(left, top + 1, access.agreement(), p.soft);
            controls.terms = Rect::new(left + 13, top, terms.width() as u16, 1);
        }
        _ => {
            let (message, note) = status(stage);
            buf.set_string(
                left,
                top,
                message,
                if matches!(stage, Stage::Opening) {
                    p.playing
                } else {
                    p.focus
                },
            );
            buf.set_string(
                left,
                top + 1,
                note,
                if matches!(stage, Stage::Manual(_)) {
                    p.playing
                } else {
                    p.soft
                },
            );
        }
    }
    if actionable {
        let (start, row) = if inline {
            (x + w - 3 - pair_width, top)
        } else {
            (x + (w - pair_width) / 2, top + 2)
        };
        controls.accept = Rect::new(start, row, BUTTON_WIDTH, 3);
        controls.exit = Rect::new(start + BUTTON_WIDTH + BUTTON_GAP, row, BUTTON_WIDTH, 3);
    }
    finish(buf, &mut controls, p, plain, graphics, interaction, idle);
    let mut pos = x;
    for (key, label) in hints {
        buf.set_string(pos, y + h - 1, &key, p.text.bold());
        pos += key.width() as u16 + 1;
        buf.set_string(pos, y + h - 1, label, p.soft);
        pos += label.len() as u16 + 4;
    }
    buf.set_string(x + w - exit.width() as u16, y + h - 1, exit, p.soft);
    Some(controls)
}

/// Read-only pages. Returning to the summary always requires a fresh decision.
pub fn details(
    buf: &mut Buffer,
    config: &Config,
    mono: bool,
    access: Access,
    page: usize,
    part: &mut usize,
) -> usize {
    let key = |a| config.format_key(config.keys.key(a));
    let hints = [
        format!("{} / {} Sections", key(Up), key(Down)),
        format!("{} Back", key(Cancel)),
    ];
    let (title, lines): (&str, &[&str]) = match page {
        0 => (
            "01 / Your library and privacy",
            &[
                "vibes uses YouTube API Services to load owned playlists.",
                "Highlighting a list preloads up to 50 entries (IDs, titles,",
                "channels and descriptions). Opening it loads the rest.",
                if access.cache {
                    "A channel ID checks which local playlist cache to open."
                } else {
                    "Existing cached playlists are skipped."
                },
                if access.cache {
                    "Cache lasts 7 days for playlists, 24h for public Browse."
                } else {
                    "Playlist metadata stays in memory this session."
                },
                if access.private_audio && access.cache {
                    "Optional queue and history use the same 7-day cache."
                } else {
                    "List filters stay local."
                },
                "vibes cache clear removes it. login --no-cache skips it.",
                if access.remember {
                    "Keyring sign-in renews during use. vibes logout clears it."
                } else {
                    "Tokens stay in session memory."
                },
                "Google and your browser may keep records.",
                "",
                "YouTube Terms      https://www.youtube.com/t/terms",
                "Google Privacy     https://policies.google.com/privacy",
                "Manage Google access in your browser.",
                "https://myaccount.google.com/connections",
                "For help, use the app support contact on Google's consent page.",
            ],
        ),
        1 if access.private_audio => (
            "02 / Private playback and catalog",
            &[
                "You need provider permission for these methods and media.",
                "Personal use alone does not grant that permission.",
                "The usual YouTube API terms restrict separate audio playback.",
                "yt-dlp and YouTube get song requests across your queue.",
                "Stream links stay briefly in memory. mpv stops on sign-out.",
                "Up to 4 unavailable songs can be skipped. Retry in Queue.",
                "Some streams include video data. Video stays off.",
                if access.cache && config.ui.audio_cache {
                    "Store permitted audio locally for 7 days, up to 1 GiB."
                } else {
                    "Audio stays in memory. No songs saved to disk."
                },
                "After this song loads, queue intros use up to 8 MiB RAM.",
                "Unofficial ytmusicapi sends searches and song IDs to YouTube",
                "Music for search, Picks and radio. Discovery reads trends.",
                "Even with Info closed, vibes anonymously preloads lyrics",
                "for this song and the next, plus Related for this song.",
                if config.ui.album_radio {
                    "Radio sends up to 5 recent song IDs to continue the queue."
                } else {
                    "Automatic radio is off."
                },
                "Set ui.album_radio = false to stop at the end of the queue.",
                "Signed-in Browse asks separately. Audio stays anonymous.",
                "For browser audio use vibes --youtube --browser-player.",
            ],
        ),
        1 => (
            "02 / YouTube Music in your browser",
            &[
                "Choose a song to open its link in YouTube Music.",
                "The browser uses its own account and playback controls.",
                "Your browser and desktop can keep a record of the link.",
                "Closing vibes leaves the browser player running.",
                "",
                "The unofficial catalog needs separate permission before use.",
                "Keep using your playlists if you decline catalog access.",
            ],
        ),
        _ if access.comments => (
            "03 / Public comments and replies",
            &[
                "Google will request youtube.force-ssl. This broad permission",
                "includes editing and deleting videos, comments and captions.",
                if access.private_audio {
                    "As songs play, vibes sends each song ID to YouTube under"
                } else {
                    "Opening Comments sends the song ID to YouTube under"
                },
                "your account to load public comments. Open threads for replies.",
                "Submit publishes a comment or reply under your channel.",
                "Confirmed playlist edits and posts persist on YouTube.",
                "Use login --read-only for read-only access and private notes.",
            ],
        ),
        _ => (
            "03 / Private notes",
            &[
                "Google will request youtube.readonly.",
                "Comments are private session notes and are lost on sign-out.",
                "vibes will not read public threads or publish comments.",
            ],
        ),
    };
    let area = buf.area;
    let rect = super::login_rect(area, title, lines, &hints);
    if (rect.width <= area.width && rect.height <= area.height)
        || area.width < 40
        || area.height < 5
    {
        *part = 0;
        return usize::from(super::login(buf, config, mono, title, lines, &hints, None));
    }
    let p = Palette::new(config.ui.theme, config, mono);
    buf.set_style(area, p.base);
    let per_page = usize::from(area.height - 2);
    let wrapped: Vec<_> = lines
        .iter()
        .flat_map(|line| wrap(line, area.width))
        .collect();
    let pages = wrapped.len().div_ceil(per_page);
    *part = (*part).min(pages - 1);
    let header = format!("{title}  {}/{}", *part + 1, pages);
    buf.set_stringn(area.x, area.y, header, area.width.into(), p.focus);
    for (row, line) in wrapped
        .iter()
        .skip(*part * per_page)
        .take(per_page)
        .enumerate()
    {
        buf.set_string(area.x, area.y + 1 + row as u16, line, p.text);
    }
    let footer = format!(
        "{}/{} pages  {} section  {} back",
        key(Up),
        key(Down),
        key(Focus),
        key(Cancel)
    );
    buf.set_stringn(area.x, area.bottom() - 1, footer, area.width.into(), p.soft);
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_details_show_effective_cache_policy_at_80_columns() {
        let mut config = Config::default();
        assert!(!config.ui.audio_cache);
        for (requested, cache) in [(false, true), (true, false), (true, true)] {
            config.ui.audio_cache = requested;
            let access = Access {
                private_audio: true,
                comments: true,
                cache,
                remember: false,
            };
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
            assert_eq!(details(&mut buf, &config, false, access, 1, &mut 0), 1);
            let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains("for this song and the next, plus Related for this song."));
            assert_eq!(text.contains("Store permitted audio"), requested && cache);
            assert_eq!(text.contains("No songs saved"), !(requested && cache));
        }
    }

    #[test]
    fn compact_details_reflow_and_clamp_after_resize() {
        let config = Config::default();
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let mut part = 0;
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, 16));
        let pages = details(&mut buf, &config, false, access, 1, &mut part);
        assert!(pages > 1);
        part = pages - 1;
        details(&mut buf, &config, false, access, 1, &mut part);
        let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("--browser-player"));
        let mut wide = Buffer::empty(Rect::new(0, 0, 80, 24));
        assert_eq!(details(&mut wide, &config, false, access, 1, &mut part), 1);
        assert_eq!(part, 0);
    }

    #[test]
    fn text_only_buttons_keep_the_panel_background() {
        let config = Config::default();
        let p = Palette::new(config.ui.theme, &config, false);
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        for width in [93, 127] {
            for pointer in [
                Feedback::Idle,
                Feedback::Hover(Target::Exit),
                Feedback::Pressed(Target::Accept),
            ] {
                let mut buf = Buffer::empty(Rect::new(0, 0, width, 35));
                let controls = draw(
                    &mut buf,
                    &config,
                    false,
                    false,
                    access,
                    Stage::Consent { expired: false },
                    &Interaction {
                        pointer,
                        focus: None,
                    },
                )
                .unwrap();
                assert_eq!(controls.surfaces, super::super::Surfaces::default());
                for rect in [controls.accept, controls.exit] {
                    for at in rect.positions() {
                        assert_eq!(Some(buf[at].bg), p.panel.bg, "{pointer:?} at {at:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn theme_feedback_preserves_focus_and_geometry() {
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let mut config = Config::default();
        for theme in crate::config::Theme::PRESETS {
            config.ui.theme = theme;
            let render = |pointer| {
                let mut buf = Buffer::empty(Rect::new(0, 0, 123, 36));
                let controls = draw(
                    &mut buf,
                    &config,
                    false,
                    true,
                    access,
                    Stage::Consent { expired: false },
                    &Interaction {
                        pointer,
                        focus: Some(Target::Exit),
                    },
                )
                .unwrap();
                (buf, controls)
            };
            let (rest, controls) = render(Feedback::Idle);
            let ribbon = controls.surfaces.dialog.unwrap().rect;
            let cover = controls.surfaces.browse.unwrap().rect;
            let marker = (controls.exit.x - 1, controls.exit.y + 1);
            assert_eq!(rest[marker].symbol(), "›");
            let p = Palette::new(theme, &config, false);
            for target in [
                Target::Accept,
                Target::Exit,
                Target::Details(0),
                Target::Details(1),
                Target::Details(2),
            ] {
                let (hover, over) = render(Feedback::Hover(target));
                let (press, down) = render(Feedback::Pressed(target));
                let rect = controls.area(target);
                assert_eq!(over.area(target), rect);
                assert_eq!(down.area(target), rect);
                assert_eq!(hover[marker], rest[marker]);
                assert_eq!(press[marker], rest[marker]);
                // Check the native frame even when no graphics tiles are available.
                for (bounds, outside) in [
                    (ribbon, p.base.bg),
                    (cover, p.base.bg),
                    (controls.accept, p.panel.bg),
                    (controls.exit, p.panel.bg),
                ] {
                    let inner = Block::bordered().inner(bounds);
                    for at in bounds.positions().filter(|at| !inner.contains(*at)) {
                        for buf in [&rest, &hover, &press] {
                            assert_eq!(Some(buf[at].bg), outside, "{target:?} at {at:?}");
                        }
                    }
                }
                for y in rect.y..rect.bottom() {
                    for x in rect.x..rect.right() {
                        let at = Position::new(x, y);
                        assert_eq!(controls.hit(at), Some(target));
                        assert_ne!(rest[at], hover[at], "{target:?} at {at:?}");
                        assert_ne!(hover[at], press[at]);
                        if matches!(target, Target::Details(_))
                            || (y == rect.y + 1 && x != rect.x && x != rect.right() - 1)
                        {
                            assert_eq!(Some(press[at].bg), p.brand.fg);
                        }
                    }
                }
                for y in [rect.y - 1, rect.bottom()] {
                    for x in rect.x..rect.right() {
                        assert_eq!(controls.hit(Position::new(x, y)), None);
                        assert_eq!(rest[(x, y)], hover[(x, y)]);
                    }
                }
            }
            assert_eq!(controls.surfaces.dialog.unwrap().rect.height, 5);
            let cover = controls.surfaces.browse.unwrap();
            assert_ne!(
                Some(rest[(cover.rect.x + 1, cover.rect.y + 1)].bg),
                p.bar.bg
            );
        }
    }

    #[test]
    fn compact_login_wraps_disclosures_and_keeps_actions_in_sync() {
        let config = Config::default();
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let render = |w, h, stage| {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let controls = draw(
                &mut buf,
                &config,
                false,
                true,
                access,
                stage,
                &Interaction::default(),
            );
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            (text, controls)
        };
        let consent = Stage::Consent { expired: false };
        for (w, h) in [(40, 24), (60, 16), (75, 23), (100, 19)] {
            let (text, controls) = render(w, h, consent);
            let controls = controls.unwrap_or_else(|| panic!("{w}x{h}: {text}"));
            assert!(text.contains("[ ] Remember me"));
            assert!(text.contains("Agree & sign in"));
            for (i, row) in controls.rows.iter().enumerate() {
                assert_eq!(controls.hit(row.as_position()), Some(Target::Details(i)));
                assert!(row.bottom() <= controls.terms.y);
            }
            assert!(controls.terms.bottom() < controls.accept.y);
            for target in [
                Target::Remember,
                Target::Terms,
                Target::Accept,
                Target::Exit,
            ] {
                for point in controls.area(target).positions() {
                    assert!(Rect::new(0, 0, w, h).contains(point));
                    assert_eq!(controls.hit(point), Some(target));
                }
            }
        }
        for (w, h) in [(1, 1), (39, 40), (40, 10), (60, 15)] {
            assert!(render(w, h, consent).1.is_none());
        }
        let link = format!("http://127.0.0.1:65535/{}", "a".repeat(43));
        assert!(render(60, 10, consent).0.contains("Resize to 60x16"));
        let (text, controls) = render(60, 16, Stage::Manual(&link));
        assert!(controls.is_none() && !text.contains("127.0.0.1"));
        assert!(render(75, 16, Stage::Manual(&link)).0.contains(&link));
    }

    #[test]
    fn gatefold_layout_keeps_decision_and_link_in_bounds() {
        let mut config = Config::default();
        config.ui.theme = crate::config::Theme::Rose;
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let link = format!("http://127.0.0.1:65535/{}", "a".repeat(43));
        for w in [76, 80, 110, 112, 115, 116, 118, 123, 124, 132, 180] {
            for h in [24, 28, 29, 30, 31, 33, 36, 38, 39, 50] {
                let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                let controls = draw(
                    &mut buf,
                    &config,
                    false,
                    true,
                    access,
                    Stage::Consent { expired: false },
                    &Interaction::default(),
                );
                let controls = controls.unwrap();
                let ribbon = controls.surfaces.dialog.unwrap().rect;
                assert_eq!(ribbon.width, w.saturating_sub(6).max(76));
                assert!(ribbon.bottom() >= h - 4);
                let start = controls.accept.as_position();
                assert_eq!(controls.accept.as_size(), controls.exit.as_size());
                assert_eq!(controls.accept.height, 3);
                assert!(controls.accept.right() < controls.exit.left());
                assert!(controls.terms.intersection(controls.accept).is_empty());
                assert_eq!(controls.hit(start), Some(Target::Accept));
                assert_eq!(
                    controls.hit(controls.exit.as_position()),
                    Some(Target::Exit)
                );
                for (i, row) in controls.rows.iter().enumerate() {
                    assert_eq!(controls.hit(row.as_position()), Some(Target::Details(i)));
                    assert!(row.bottom() < controls.terms.y);
                }
                let text = |b: &Buffer| b.content.iter().map(|c| c.symbol()).collect::<String>();
                assert!(text(&buf).contains("~15s intros from queued songs"));
                assert!(text(&buf).contains("Preload lyrics & Related"));
                assert!(
                    text(&buf).contains("Public comments preload via your account as songs play")
                );
                assert!(text(&buf).contains("Agree & sign in"));
                assert!(text(&buf).contains("Decline & exit"));
                assert!(
                    text(&buf)
                        .contains("I have provider permission for these tools and this music.")
                );
                let mut waiting = Buffer::empty(buf.area);
                let next = draw(
                    &mut waiting,
                    &config,
                    false,
                    true,
                    access,
                    Stage::Manual(&link),
                    &Interaction::default(),
                )
                .unwrap();
                assert_eq!(next.hit(start), None);
                assert!(text(&waiting).contains(&link));
                assert!(!text(&waiting).contains("Agree & sign in"));
                for row in controls.rows {
                    assert_eq!(buf[row.as_position()], waiting[row.as_position()]);
                }
            }
        }
    }
}
