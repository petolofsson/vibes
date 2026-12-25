//! The account handoff stays in the same frame through the channel check.
use super::{Palette, logo, prompt_border, surface};
use crate::app::{MIN_HEIGHT, MIN_WIDTH, info::wrap};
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
    pub personal: bool,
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
    // Keep the same section at the top as the terminal width changes.
    anchor: (usize, u16),
}

pub const PRIVACY: usize = 3;
pub const SECTION_COUNT: usize = PRIVACY + 1;
const CARD_HEIGHT: u16 = 3 + 4 * SECTION_COUNT as u16;

#[derive(Default)]
pub struct Controls {
    pub surfaces: super::Surfaces,
    rows: [Rect; SECTION_COUNT],
    starts: [u16; SECTION_COUNT],
    offset: u16,
    limit: u16,
    visible: u16,
    terms: Rect,
    remember: Rect,
    accept: Rect,
    exit: Rect,
}

impl Controls {
    pub fn scroll(&self, interaction: &mut Interaction, forward: bool, page: bool) -> bool {
        let amount = if page { self.visible } else { 1 };
        let next = if forward {
            self.offset.saturating_add(amount).min(self.limit)
        } else {
            self.offset.saturating_sub(amount)
        };
        if next == self.offset {
            return false;
        }
        let section = self.starts.partition_point(|&start| start <= next) - 1;
        interaction.anchor = (section, next - self.starts[section]);
        interaction.pointer = Feedback::Idle;
        // A scrolled-away detail must never become an implicit Agree.
        if let Some(Target::Details(i)) = interaction.focus {
            // The row immediately before a section is its divider.
            let first = self.starts.partition_point(|&start| start <= next + 1) - 1;
            let last = self
                .starts
                .partition_point(|&start| start < next + self.visible)
                .saturating_sub(1);
            interaction.focus = Some(Target::Details(i.clamp(first, last)));
        }
        true
    }

    pub fn step(&self, interaction: &mut Interaction, backwards: bool) {
        let order = [
            Target::Accept,
            Target::Exit,
            Target::Details(0),
            Target::Details(1),
            Target::Details(2),
            Target::Details(PRIVACY),
            Target::Remember,
        ];
        let count = if self.remember.is_empty() {
            2
        } else {
            order.len()
        };
        let index = order
            .iter()
            .position(|&t| Some(t) == interaction.focus)
            .unwrap_or_default();
        let next = order[(index + if backwards { count - 1 } else { 1 }) % count];
        interaction.focus = Some(next);
        if let Target::Details(i) = next {
            interaction.anchor = (i, 0);
        }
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

const PERSONAL: &str = "Personalized Music / suspension risk";
const TERMS: &str = "YouTube Terms & Vibes privacy notice";

fn stage_style(stage: Stage<'_>, p: Palette) -> ratatui::style::Style {
    match stage {
        Stage::Retry(_) => p.error,
        Stage::Opening => p.success,
        _ => p.info.bold(),
    }
}

fn status(stage: Stage<'_>) -> (&str, &str) {
    match stage {
        Stage::Consent { .. } => unreachable!("consent has its own layout"),
        Stage::Retry(message) => (message, ""),
        Stage::Launching => ("Opening your browser for Google sign-in...", ""),
        Stage::Browser => (
            "Finish signing in with Google in your browser.",
            if cfg!(target_os = "linux") {
                "If the browser is behind Vibes, switch to it with Alt+Tab."
            } else {
                "Switch to your browser if it opened behind Vibes."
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
        if self.private_audio || self.personal {
            "I have provider permission for these tools and this music."
        } else if self.remember {
            "Use the OS keyring to skip sign-in on future launches."
        } else {
            "Tokens stay in memory. Google may retain access."
        }
    }

    fn summary(&self, radio: bool, audio_cache: bool) -> Summary {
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
        let music = if self.personal {
            [
                if self.private_audio {
                    "In-app audio, lyrics & ~15s queue intros"
                } else {
                    "YouTube Music in your browser"
                },
                "Browse, searches & Related use your Music account.",
                if !self.private_audio {
                    "Playback uses your browser and its own account."
                } else if radio {
                    "Preload Related. Radio sends up to 5 recent song IDs."
                } else {
                    "Preload Related by song ID. Automatic radio is off."
                },
            ]
        } else if self.private_audio {
            [
                "In-app audio & lyrics / ~15s intros from queued songs",
                "Open source tools use song links, searches and song IDs.",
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
                "Vibes displays a track link for you to open.",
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
                "Your posts appear publicly under your channel name.",
                "Google grants more access than Vibes uses.",
            ]
        } else {
            [
                "Private notes",
                "Read-only access. Notes stay in this session.",
                "Public comments and replies are off.",
            ]
        };
        let privacy = [
            "Security and Privacy",
            "Our promise is forever. We never collect telemetry.",
            "We never sell your data or share it for ads or analytics.",
        ];
        [library, music, activity, privacy]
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
        let decline = match (idle, controls.exit.width) {
            (false, _) => "Exit",
            (true, ..18) => "Decline",
            _ => "Decline & exit",
        };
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
        let status = if remember && row.width < 37 {
            "YouTube / OS keyring up to 7d"
        } else if remember {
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
        (true, 0..=37) => "  Expired / 7d",
        (false, 0..=36) => "  OS keyring 7d",
        (true, 38..=55) => "  Expired / keyring 7d",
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

fn sign_in_padding(width: u16) -> u16 {
    if width < 42 { 2 } else { 3 }
}

type Summary = [[&'static str; 3]; SECTION_COUNT];

/// Clip each wrapped section and its click target to the same viewport.
fn permissions(
    buf: &mut Buffer,
    controls: &mut Controls,
    (card, col): (Rect, u16),
    (p, plain): (Palette, bool),
    (personal, summary): (bool, Summary),
    interaction: &Interaction,
    idle: bool,
) {
    let width = card.right() - col - sign_in_padding(card.width);
    let sections = summary.map(|[name, a, b]| {
        [
            wrap(name, width - 6),
            wrap(a, width - 4),
            wrap(b, width - 4),
        ]
    });
    // Each section owns a rule, its wrapped text and any spare padding.
    let heights = sections
        .each_ref()
        .map(|section| section.iter().map(|lines| lines.len() as u16).sum::<u16>());
    let needed = 3 + SECTION_COUNT as u16 + heights.iter().sum::<u16>();
    let extra = card.height.saturating_sub(needed);
    let first_rule = card.y + 2 + (extra + 2) / (2 * SECTION_COUNT as u16);
    let heading = card.y + (first_rule - card.y).div_ceil(2);
    let arrow = if plain { ">" } else { "›" };
    if personal {
        buf.set_string(col, heading, PERSONAL, p.warning.bold());
    } else {
        buf.set_string(col, heading, "Sign in to YouTube Music", p.text.bold());
    }
    let rule = if plain { "-" } else { "─" }.repeat(width.into());
    buf.set_string(col, first_rule, &rule, p.rule);
    let top = first_rule + 1;
    let visible = card.bottom() - 1 - top;
    let limit = needed.saturating_sub(card.height);
    let (anchor, line) = interaction.anchor;
    let section_start = |i: usize| heights[..i].iter().sum::<u16>() + i as u16;
    let mut offset = (section_start(anchor) + line.min(heights[anchor])).min(limit);
    // Reflow can move the keyboard selection outside the old viewport.
    if let Some(Target::Details(i)) = interaction.focus
        && limit > 0
    {
        let start = section_start(i);
        if offset >= start + heights[i] || offset + visible <= start {
            offset = start.min(limit);
        }
    }
    controls.visible = visible;
    controls.offset = offset;
    controls.limit = limit;
    let spare = extra - (first_rule - card.y - 2);
    let mut start = 0;
    for (i, section) in sections.into_iter().enumerate() {
        let allocated = |n: usize| u32::from(spare) * n as u32 / SECTION_COUNT as u32;
        let padding = (allocated(i + 1) - allocated(i)) as u16;
        let end = start + heights[i] + padding;
        controls.starts[i] = start;
        if i > 0 && (offset + 1..offset + visible).contains(&(start - 1)) {
            buf.set_string(col, top + (start - 1 - offset), &rule, p.rule);
        }
        let first = start.max(offset);
        let last = end.min(offset + visible);
        if first < last {
            let bounds = Rect::new(col - 1, top + (first - offset), width + 2, last - first);
            let target = Target::Details(i);
            let focused = idle && interaction.focus == Some(target);
            if idle {
                controls.rows[i] = bounds;
            }
            let mut line = start + padding / 2;
            if line < last {
                let row = top + line.saturating_sub(offset);
                if line >= offset {
                    buf.set_string(col, row, format!("0{}", i + 1), p.brand);
                    if idle {
                        buf.set_string(col + width - 1, row, arrow, p.marked);
                    }
                }
                if focused {
                    buf.set_string(bounds.x, row, arrow, p.marked);
                }
            }
            for (j, paragraph) in section.into_iter().enumerate() {
                let style = if j > 0 {
                    p.soft
                } else if focused {
                    p.focus
                } else {
                    p.text.bold()
                };
                for text in paragraph {
                    if (first..last).contains(&line) {
                        buf.set_string(col + 4, top + (line - offset), text, style);
                    }
                    line += 1;
                }
            }
        }
        start = end + 1;
    }
    if limit > 0 {
        let height = (visible * visible / (visible + limit)).max(1);
        let thumb = (offset * (visible - height) + limit / 2) / limit;
        for row in thumb..thumb + height {
            buf.set_string(
                card.right() - 1,
                top + row,
                if plain { "#" } else { "┃" },
                p.soft,
            );
        }
    }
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
    if area.width < MIN_WIDTH || area.height < 16 {
        buf.set_stringn(
            area.x,
            area.y,
            format!("Resize to {MIN_WIDTH}x{MIN_HEIGHT} or {} exit", key(Cancel)),
            area.width.into(),
            p.warning,
        );
        return None;
    }
    let graphics =
        graphics && !config.ui.plain && !mono && config.ui.theme != crate::config::Theme::Terminal;
    let w = area.width.saturating_sub(6).max(76).min(area.width);
    let h = area
        .height
        .saturating_sub(4)
        .max(CARD_HEIGHT + 9)
        .min(area.height);
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    let pad = sign_in_padding(w);
    let left = x + pad;
    let body = w - 2 * pad;
    let plain = config.ui.plain;
    let button = ((body - BUTTON_GAP) / 2).min(BUTTON_WIDTH);
    let pair_width = 2 * button + BUTTON_GAP;
    let primary_width = if idle { button.max(19) } else { button };
    let inline = body >= 58 + BUTTON_GAP + pair_width;
    let agreement = format!("I accept the {TERMS}.");
    let terms = if agreement.width() > usize::from(body) {
        vec!["I accept the YouTube Terms", "and Vibes privacy notice."]
    } else {
        vec![agreement.as_str()]
    };
    let condition = wrap(access.agreement(), body);
    let consent_rows = (terms.len() + condition.len()) as u16;
    // Keep both panels stable during browser launch. Reserve the full URL even
    // when it has to wrap and the instructions take another row.
    let mut status_lines = Vec::new();
    if !idle {
        let (message, note) = status(stage);
        status_lines.extend(
            wrap(message, body)
                .into_iter()
                .map(|line| (line, stage_style(stage, p))),
        );
        if !note.is_empty() {
            let note = wrap(note, body);
            let manual = matches!(stage, Stage::Manual(_));
            if manual && note.len() > 1 {
                status_lines.push(("Copy both rows as one link.", p.soft));
            }
            status_lines.extend(
                note.into_iter()
                    .map(|line| (line, if manual { p.info } else { p.soft })),
            );
        }
    }
    let ribbon_height = if inline { 5 } else { 5 + consent_rows };
    let ribbon_height = ribbon_height
        .max(2 + status_lines.len() as u16 + if actionable && !inline { 3 } else { 0 });
    // Even below the supported minimum, leave room for the title, rule and two lines.
    if h < ribbon_height + 8 {
        buf.set_stringn(
            area.x,
            area.y,
            format!("Resize to {MIN_WIDTH}x{MIN_HEIGHT} or {} exit", key(Cancel)),
            area.width.into(),
            p.warning,
        );
        return None;
    }
    buf.set_string(x, y, "vibes", p.text.bold());
    buf.set_string(x + 6, y, if plain { ">" } else { "›" }, p.brand);
    let end = if access.private_audio && w >= 94 {
        x + w - 26
    } else if w >= 48 {
        x + w - 8
    } else {
        x + w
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
    if w >= 48 {
        buf.set_string(x + w - 7, y, "YOUTUBE", p.pause.bold());
    }

    let available = h - ribbon_height - 2; // Header and footer.
    let spare = available.saturating_sub(CARD_HEIGHT);
    let card_top = y + 1 + u16::from(spare > 0);
    // Keep the first three sections intact at 80×24.
    let gap = u16::from(
        spare > 1 || (h >= MIN_HEIGHT && available < CARD_HEIGHT && (available != 15 || w < 76)),
    );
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
    let art_width = if plain || w < 106 || card.height < 15 {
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
    permissions(
        buf,
        &mut controls,
        (card, col),
        (p, plain),
        (
            access.personal,
            access.summary(config.ui.album_radio, config.ui.audio_cache),
        ),
        interaction,
        idle,
    );
    let limit = controls.limit;
    let top = ribbon.y + 1;
    if idle {
        if terms.len() == 1 {
            buf.set_string(left, top, &agreement, p.soft);
            buf.set_string(left + 13, top, TERMS, p.marked);
            controls.terms = Rect::new(left + 13, top, TERMS.width() as u16, 1);
        } else {
            controls.terms = Rect::new(left, top, body, terms.len() as u16);
            for (i, line) in terms.iter().enumerate() {
                buf.set_string(left, top + i as u16, line, p.marked);
            }
        }
        for (i, line) in condition.into_iter().enumerate() {
            buf.set_string(left, top + terms.len() as u16 + i as u16, line, p.soft);
        }
    } else {
        for (i, (line, style)) in status_lines.into_iter().enumerate() {
            buf.set_string(left, top + i as u16, line, style);
        }
    }
    if actionable {
        let (start, row) = if inline {
            (x + w - pad - pair_width, top)
        } else {
            (x + (w - pair_width) / 2, ribbon.bottom() - 4)
        };
        controls.accept = Rect::new(start, row, primary_width, 3);
        controls.exit = Rect::new(
            controls.accept.right() + BUTTON_GAP,
            row,
            pair_width - primary_width - BUTTON_GAP,
            3,
        );
    }
    finish(buf, &mut controls, p, plain, graphics, interaction, idle);
    let mut pos = x;
    let gap = if w < 60 { 2 } else { 4 };
    let exit = format!(
        "{} {}",
        key(Cancel),
        if actionable { "exit" } else { "cancel" }
    );
    let footer = y + h - 1;
    let right = x + w - exit.width().min(usize::from(w)) as u16;
    for (shortcut, label, show) in [
        (format!("{}/{}", key(Up), key(Down)), "scroll", limit > 0),
        (key(Focus), "move", actionable && (limit == 0 || w >= 60)),
        (key(Open), "select", actionable),
        (key(Help), if w < 46 { "info" } else { "details" }, idle),
        (key(Quit), "quit", !actionable),
    ] {
        let len = shortcut.width() as u16;
        let size = len + 1 + label.len() as u16 + gap;
        if show && len > 0 && size <= right.saturating_sub(pos) {
            buf.set_string(pos, footer, shortcut, p.text.bold());
            buf.set_string(pos + len + 1, footer, label, p.soft);
            pos += size;
        }
    }
    buf.set_stringn(right, footer, exit, w.into(), p.soft);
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
            "01 / Your library",
            &[
                "Vibes uses YouTube API Services to load owned playlists.",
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
                "Use vibes login --no-cache to skip the cache.",
            ],
        ),
        PRIVACY => (
            "04 / Security and Privacy",
            &[
                "Our promise is forever.",
                "We never collect telemetry.",
                "Vibes never sends your searches, listening history or",
                "sign-in credentials to its developers.",
                "We never sell your data or share it with advertisers,",
                "data brokers or analytics providers.",
                "",
                "Google handles your password. Google's privacy policy",
                "covers your activity on YouTube.",
                if access.remember {
                    "Your OS keyring saves a sign-in token for up to 7 days."
                } else {
                    "This session keeps its Google sign-in tokens in memory."
                },
                if access.cache {
                    "To clear local caches, quit and run vibes cache clear."
                } else {
                    "Caching is off. Existing local caches are left alone."
                },
                "Run vibes logout to remove a saved sign-in from this device.",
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
                "Open source tools include yt-dlp, mpv and ytmusicapi.",
                "yt-dlp and YouTube get song requests across your queue.",
                "Stream links stay briefly in memory. mpv stops on sign-out.",
                "Up to 4 unavailable songs can be skipped. Retry in Queue.",
                "Vibes plays only audio. Some streams use more data.",
                if access.cache && config.ui.audio_cache {
                    "Store permitted audio locally for 7 days, up to 1 GiB."
                } else {
                    "Audio stays in memory. No songs saved to disk."
                },
                "After this song loads, queue intros use up to 8 MiB RAM.",
                "ytmusicapi sends searches and song IDs to YouTube Music",
                "for search, Picks and radio. Discovery reads trends.",
                "Even with Info closed, Vibes preloads anonymous lyrics",
                "for this song and the next, plus Related for this song.",
                if config.ui.album_radio {
                    "Radio sends up to 5 recent song IDs to continue the queue."
                } else {
                    "Automatic radio is off."
                },
                "Set ui.album_radio = false to stop at the end of the queue.",
                "Audio requests stay anonymous.",
                "For browser audio use vibes --youtube --browser-player.",
            ],
        ),
        1 => (
            "02 / YouTube Music in your browser",
            &[
                "Choose a song to open its link in YouTube Music.",
                "The browser uses its own account and playback controls.",
                "Your browser and desktop can keep a record of the link.",
                "Closing Vibes leaves the browser player running.",
                "",
                "The catalog uses open source tools and needs separate permission.",
                "Keep using your playlists if you decline catalog access.",
            ],
        ),
        _ if access.comments => (
            "03 / Public comments and replies",
            &[
                "Google will request youtube.force-ssl. This permission also",
                "allows editing and deleting other content on your channel.",
                "Vibes never uses that extra access.",
                if access.private_audio {
                    "As songs play, Vibes sends each song ID to YouTube under"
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
                "Vibes will not read public threads or publish comments.",
            ],
        ),
    };
    let personal;
    let lines = if page == 1 && access.personal {
        personal = [
            lines,
            &[
                "Personalized Music uses the session from --music-home.",
                "ytmusicapi can act as you. Use only with provider",
                "permission. Your account could be suspended.",
                "Browse, searches, Related and radio send queries or song IDs",
                "under your Music account. Omit --music-home for public reads.",
            ],
        ]
        .concat();
        &personal[..]
    } else {
        lines
    };
    let area = buf.area;
    let rect = super::login_rect(area, title, lines, &hints);
    if (rect.width <= area.width && rect.height <= area.height)
        || area.width < MIN_WIDTH
        || area.height < 6
    {
        *part = 0;
        return usize::from(super::login(buf, config, mono, title, lines, &hints, None));
    }
    let p = Palette::new(config.ui.theme, config, mono);
    buf.set_style(area, p.base);
    let plain = config.ui.plain;
    let card = Rect::new(area.x, area.y, area.width, area.height - 1);
    Block::bordered()
        .border_set(prompt_border(plain))
        .border_style(p.rule)
        .render(card, buf);
    let col = card.x + 2;
    let width = card.width - 4;
    let per_page = usize::from(card.height - 4);
    let wrapped: Vec<_> = lines.iter().flat_map(|line| wrap(line, width)).collect();
    let pages = wrapped.len().div_ceil(per_page);
    *part = (*part).min(pages - 1);
    buf.set_string(col, card.y + 1, title, p.focus);
    buf.set_string(
        col,
        card.y + 2,
        if plain { "-" } else { "─" }.repeat(width.into()),
        p.rule,
    );
    for (row, line) in wrapped
        .iter()
        .skip(*part * per_page)
        .take(per_page)
        .enumerate()
    {
        buf.set_string(col, card.y + 3 + row as u16, line, p.text);
    }
    let footer = format!(
        "{}/{} pages  {} section  {} back",
        key(Up),
        key(Down),
        key(Focus),
        key(Cancel)
    );
    let counter = format!("{}/{}", *part + 1, pages);
    let space = usize::from(area.width) - counter.width();
    buf.set_stringn(area.x, card.bottom(), footer, space - 1, p.soft);
    buf.set_string(area.x + space as u16, card.bottom(), counter, p.text.bold());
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
                personal: false,
                private_audio: true,
                comments: true,
                cache,
                remember: false,
            };
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
            assert_eq!(details(&mut buf, &config, false, access, 1, &mut 0), 1);
            let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains("Open source tools"));
            assert!(text.contains("for this song and the next, plus Related for this song."));
            assert_eq!(text.contains("Store permitted audio"), requested && cache);
            assert_eq!(text.contains("No songs saved"), !(requested && cache));
        }
    }

    #[test]
    fn privacy_explains_the_promise_and_current_storage_choices() {
        let config = Config::default();
        for remember in [false, true] {
            for cache in [false, true] {
                let access = Access {
                    personal: false,
                    private_audio: true,
                    comments: true,
                    cache,
                    remember,
                };
                for (width, height, pages) in [(40, 20, 2), (80, 24, 1)] {
                    let mut notice = String::new();
                    for mut part in 0..pages {
                        let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
                        assert_eq!(
                            details(&mut buf, &config, false, access, PRIVACY, &mut part),
                            pages
                        );
                        let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
                        assert!(text.contains("04 / Security and Privacy"));
                        if part == 0 {
                            assert!(text.contains("Our promise is forever."));
                            assert!(text.contains("We never sell your data"));
                        }
                        notice.push_str(&text);
                    }
                    assert!(notice.contains("We never collect telemetry."));
                    assert_eq!(notice.contains("OS keyring"), remember);
                    assert_eq!(notice.contains("in memory"), !remember);
                    assert_eq!(notice.contains("vibes cache clear"), cache);
                    assert_eq!(notice.contains("Caching is off"), !cache);
                    assert!(notice.contains("vibes logout"));
                    assert!(notice.contains("policies.google.com/privacy"));
                }
            }
        }
    }

    #[test]
    fn compact_details_reflow_and_clamp_after_resize() {
        let config = Config::default();
        let access = Access {
            personal: false,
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
            personal: false,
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
                        anchor: (0, 0),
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
            personal: false,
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
                        anchor: (0, 0),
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
                Target::Details(PRIVACY),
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
    fn scrolling_gatefold_keeps_both_frames_and_tracks_the_focused_section() {
        let config = Config::default();
        let access = Access {
            personal: false,
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let render = |interaction: &Interaction| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 40, 20));
            let controls = draw(
                &mut buf,
                &config,
                false,
                false,
                access,
                Stage::Consent { expired: false },
                interaction,
            )
            .unwrap();
            let screen = buf
                .content
                .chunks(40)
                .map(|row| {
                    row.iter()
                        .map(|c| c.symbol())
                        .collect::<String>()
                        .trim_end()
                        .to_owned()
                })
                .collect::<Vec<_>>()
                .join("\n");
            (screen, controls)
        };
        let mut interaction = Interaction::default();
        let (first, mut controls) = render(&interaction);
        insta::assert_snapshot!("signin_40_20", first);
        let buttons = (controls.accept, controls.exit);
        assert!(controls.rows[1].is_empty());
        assert!(controls.scroll(&mut interaction, true, true));
        let (second, next) = render(&interaction);
        insta::assert_snapshot!("signin_scroll_40_20", second);
        controls = next;
        while controls.scroll(&mut interaction, true, false) {
            controls = render(&interaction).1;
            assert_eq!(buttons, (controls.accept, controls.exit));
        }
        assert!(!controls.rows[PRIVACY].is_empty());
        assert!(controls.rows[0].is_empty());
        interaction.focus = Some(Target::Details(PRIVACY));
        for expected in (0..controls.limit).rev() {
            assert!(controls.scroll(&mut interaction, false, false));
            controls = render(&interaction).1;
            assert_eq!(controls.offset, expected);
            assert!(!controls.area(interaction.focus.unwrap()).is_empty());
        }
        interaction.focus = None;
        for target in [
            Target::Exit,
            Target::Details(0),
            Target::Details(1),
            Target::Details(2),
            Target::Details(PRIVACY),
            Target::Remember,
            Target::Accept,
        ] {
            controls.step(&mut interaction, false);
            controls = render(&interaction).1;
            let rect = controls.area(target);
            assert!(!rect.is_empty());
            assert_eq!(interaction.focus, Some(target));
            assert_eq!(controls.hit(rect.as_position()), Some(target));
        }
    }

    #[test]
    fn compact_login_wraps_disclosures_and_keeps_actions_in_sync() {
        let config = Config::default();
        let access = Access {
            personal: false,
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
        for (w, h) in [(40, 20), (40, 24), (60, 16), (75, 23), (100, 19)] {
            let (text, controls) = render(w, h, consent);
            let controls = controls.unwrap_or_else(|| panic!("{w}x{h}: {text}"));
            assert!(text.contains("[ ] Remember me"));
            assert!(text.contains("Agree & sign in"));
            for (i, row) in controls.rows.iter().enumerate() {
                if !row.is_empty() {
                    assert_eq!(controls.hit(row.as_position()), Some(Target::Details(i)));
                    assert!(row.bottom() <= controls.terms.y);
                }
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
        assert!(render(60, 10, consent).0.contains("Resize to 40x20"));
        let (text, controls) = render(60, 16, Stage::Manual(&link));
        assert!(controls.is_some() && text.replace(['│', ' '], "").contains(&link));
        assert!(render(75, 16, Stage::Manual(&link)).0.contains(&link));
    }

    #[test]
    fn minimum_fits_every_permission_combination_and_browser_handoff() {
        let mut config = Config::default();
        let link = format!("http://127.0.0.1:65535/{}", "a".repeat(43));
        for bits in 0..128 {
            let access = Access {
                personal: bits & 1 != 0,
                private_audio: bits & 2 != 0,
                comments: bits & 4 != 0,
                cache: bits & 8 != 0,
                remember: bits & 16 != 0,
            };
            config.ui.album_radio = bits & 32 != 0;
            config.ui.audio_cache = bits & 64 != 0;
            for w in [40, 41, 42, 59, 60, 75, 80] {
                let mut buf = Buffer::empty(Rect::new(2, 1, w, 20));
                let controls = draw(
                    &mut buf,
                    &config,
                    false,
                    false,
                    access,
                    Stage::Consent { expired: true },
                    &Interaction::default(),
                );
                let text: String = buf.content.iter().map(|c| c.symbol()).collect();
                assert!(controls.is_some(), "{bits} {w} {text}");
                assert!(text.contains("Agree & sign in") && text.contains("Decline"));
                assert_eq!(text.contains(PERSONAL), access.personal);
                assert!(text.contains("YouTube Terms") && text.contains("privacy notice"));
            }
            for stage in [
                Stage::Launching,
                Stage::Manual(&link),
                Stage::Browser,
                Stage::Retry("Please sign in again."),
                Stage::Connecting,
                Stage::Opening,
            ] {
                let mut buf = Buffer::empty(Rect::new(0, 0, 40, 20));
                assert!(
                    draw(
                        &mut buf,
                        &config,
                        false,
                        false,
                        access,
                        stage,
                        &Interaction::default()
                    )
                    .is_some()
                );
                if matches!(stage, Stage::Manual(_)) {
                    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
                    assert!(text.replace(['│', ' '], "").contains(&link));
                }
            }
        }
    }

    #[test]
    fn gatefold_layout_keeps_decision_and_link_in_bounds() {
        let mut config = Config::default();
        config.ui.theme = crate::config::Theme::Rose;
        let access = Access {
            personal: false,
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
                    if row.is_empty() {
                        assert_eq!(i, PRIVACY);
                        assert!(controls.limit > 0);
                        continue;
                    }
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
                let mut privacy = Buffer::empty(buf.area);
                let scrolled = draw(
                    &mut privacy,
                    &config,
                    false,
                    true,
                    access,
                    Stage::Consent { expired: false },
                    &Interaction {
                        focus: Some(Target::Details(PRIVACY)),
                        anchor: (PRIVACY, 0),
                        ..Default::default()
                    },
                )
                .unwrap();
                assert!(text(&privacy).contains("04  Security and Privacy"));
                assert_eq!(
                    scrolled.hit(scrolled.rows[PRIVACY].as_position()),
                    Some(Target::Details(PRIVACY))
                );
                assert_eq!(controls.accept, scrolled.accept);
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
