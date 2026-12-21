//! The account handoff stays in the same frame through the channel check.
use super::{Palette, logo, prompt_border, surface};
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
        if self.terms.contains(point) {
            return Some(Target::Terms);
        }
        self.rows
            .iter()
            .position(|row| row.contains(point))
            .map(Target::Details)
    }
}

impl Access {
    fn summary(&self, radio: bool, audio_cache: bool) -> [[&'static str; 3]; 3] {
        let library = [
            "Your library",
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
                    "Radio uses up to 5 recent song IDs when the queue ends."
                } else {
                    "Play through the queue. Automatic radio is off."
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
                "Public comments",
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
    let p = Palette::new(config.ui.theme, config, mono, false);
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
    if usize::from(area.width) < required || area.height < 24 {
        buf.set_stringn(
            area.x,
            area.y,
            format!(
                "Resize to {required}x24 to continue or press {}",
                key(Cancel)
            ),
            usize::from(area.width),
            p.focus,
        );
        return None;
    }
    let w = area.width.saturating_sub(6).min(124).max(required as u16);
    let h = area.height.saturating_sub(4).clamp(24, 33);
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    let left = x + 3;
    let plain = config.ui.plain;
    let graphics = graphics && !plain && !mono && !config.ui.follow_terminal;
    buf.set_string(x, y, "vibes", p.text.bold());
    buf.set_string(x + 6, y, if plain { ">" } else { "›" }, p.brand);
    buf.set_string(
        x + 8,
        y,
        if matches!(stage, Stage::Consent { expired: true }) {
            "Access expired or revoked. Please sign in again."
        } else if access.remember {
            "Remember & renew sign-in for up to 7 days"
        } else {
            "Sign in"
        },
        p.soft,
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
    let mut controls = Controls::default();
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
    let rule = |i: u16| first_rule + (card.bottom() - 1 - first_rule) * i / 3;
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
            let terms = "YouTube Terms & vibes privacy notice";
            buf.set_string(left, top, "I accept the ", p.soft);
            buf.set_string(left + 13, top, terms, p.marked);
            buf.set_string(left + 13 + terms.width() as u16, top, ".", p.soft);
            buf.set_string(
                left,
                top + 1,
                if access.private_audio {
                    "I have provider permission for these tools and this music."
                } else if access.remember {
                    "Use the OS keyring to skip sign-in on future launches."
                } else {
                    "Tokens stay in memory. Google may retain access."
                },
                p.soft,
            );
            controls.terms = Rect::new(left + 13, top, terms.width() as u16, 1);
        }
        Stage::Retry(message) => {
            buf.set_string(left, top, message, p.focus);
        }
        Stage::Launching => {
            buf.set_string(
                left,
                top,
                "Opening your browser for Google sign-in...",
                p.focus,
            );
        }
        Stage::Browser => {
            buf.set_string(
                left,
                top,
                "Finish signing in with Google in your browser.",
                p.focus,
            );
            buf.set_string(
                left,
                top + 1,
                "Your playlists will open here automatically.",
                p.soft,
            );
        }
        Stage::Manual(link) => {
            buf.set_string(
                left,
                top,
                "No browser window? Open this one-time link within 2 minutes.",
                p.focus,
            );
            buf.set_stringn(left, top + 1, link, usize::from(w - 6), p.playing);
        }
        Stage::Connecting => {
            buf.set_string(left, top, "Completing Google sign-in...", p.focus);
        }
        Stage::Opening => {
            buf.set_string(left, top, "Signed in. Opening your playlists...", p.playing);
        }
    }
    if actionable {
        let agree = if idle { "Agree & sign in" } else { "Retry" };
        let decline = if idle { "Decline & exit" } else { "Exit" };
        let (start, row) = if inline {
            (x + w - 3 - pair_width, top)
        } else {
            (x + (w - pair_width) / 2, top + 2)
        };
        controls.accept = Rect::new(start, row, BUTTON_WIDTH, 3);
        controls.exit = Rect::new(start + BUTTON_WIDTH + BUTTON_GAP, row, BUTTON_WIDTH, 3);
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
    if let Some((target @ (Target::Terms | Target::Details(_)), pressed)) =
        interaction.pointer.active()
    {
        let rect = controls.area(target);
        if !rect.is_empty() {
            p.feedback(buf, rect, pressed);
        }
    }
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
pub fn details(buf: &mut Buffer, config: &Config, mono: bool, access: Access, page: usize) -> bool {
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
                "Music for search, Top Picks, radio, lyrics and Related.",
                "Discovery reads releases and trends.",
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
                "vibes reads comments for the current song in the Comments tab.",
                "Submit publishes a comment or reply under your channel.",
                "Public posts remain on YouTube after sign-out.",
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
    super::login(buf, config, mono, title, lines, &hints, None)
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
            assert!(details(&mut buf, &config, false, access, 1));
            let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
            assert_eq!(text.contains("Store permitted audio"), requested && cache);
            assert_eq!(text.contains("No songs saved"), !(requested && cache));
        }
    }

    #[test]
    fn text_only_buttons_keep_the_panel_background() {
        let config = Config::default();
        let p = Palette::new(config.ui.theme, &config, false, false);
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
        for theme in crate::config::Theme::ALL {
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
            let p = Palette::new(theme, &config, false, false);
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
    fn gatefold_layout_keeps_decision_and_link_in_bounds() {
        let config = Config::default();
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let link = format!("http://127.0.0.1:65535/{}", "a".repeat(43));
        for w in [1, 75, 76, 80, 110, 112, 115, 116, 118, 123, 124, 132, 180] {
            for h in [1, 23, 24, 28, 29, 30, 31, 33, 36, 38, 39, 50] {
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
                assert_eq!(controls.is_some(), w >= 76 && h >= 24);
                let Some(controls) = controls else { continue };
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
