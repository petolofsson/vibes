use crossterm::event::KeyCode;
use ratatui::{buffer::Buffer, layout::Rect};
use vibes::{
    actions::Action,
    app::App,
    config::{Config, Theme},
    playback::{Levels, MeterStyle, Status, Update},
    ui,
};

fn session() -> App {
    let tracks = (0..64)
        .map(|i| format!("東京 e\u{301} Night drive {i}"))
        .collect();
    let mut a = App::local(tracks, true, false);
    a.resize(120, 35);
    a.player.status = Status::Playing;
    a
}

fn press(a: &mut App, key: KeyCode) {
    a.input(key.into(), 0);
    a.notice.clear();
}

fn sample(a: &mut App, millis: u32, bands: [u8; 3]) -> Update {
    let intent = a.player.intent();
    let update = Update {
        levels: Some(Levels { millis, bands }),
        generation: intent.generation,
        seek: intent.seek,
        status: Status::Playing,
        seconds: millis / 1000,
        duration: 240,
    };
    if !a.player.apply_levels(update) {
        a.player.apply(update);
    }
    update
}

fn screen(a: &App, mono: bool) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
    ui::render(&mut buf, a, mono);
    buf
}

fn binding(layout: &str, keys: &str) -> Config {
    Config::parse(&format!(
        "schema_version=1\n[ui]\nkeymap='{layout}'\n[keys]\n{keys}"
    ))
    .expect("valid effect shortcuts")
}

#[test]
fn meter_cycles_independently_of_vibes_mode_and_skips_external_players() {
    for layout in ["left", "vim"] {
        let mut a = session();
        a.config = binding(layout, "");
        let initial = a.player.intent();
        assert!(a.config.keys.aliases(Action::VibesMode).is_empty());
        press(&mut a, KeyCode::Char('e'));
        assert_eq!(a.player.effects.meter, MeterStyle::Spectrum);
        assert!(a.player.intent().analyze);
        a.reconfigure(Ok(binding(layout, "vibes_mode=['F9']")));
        press(&mut a, KeyCode::F(9));
        assert!(a.player.effects.mode);
        for style in [
            MeterStyle::Echo,
            MeterStyle::Tide,
            MeterStyle::Off,
            MeterStyle::Spectrum,
        ] {
            press(&mut a, KeyCode::Char('e'));
            assert_eq!(a.player.effects.meter, style);
            assert!(a.player.effects.mode && a.player.intent().analyze);
        }
        a.reconfigure(Ok(binding(layout, "theme='e'")));
        assert!(a.config.keys.aliases(Action::Meter).is_empty());
        assert_eq!(a.player.intent(), initial);
        assert!(!a.player.effects.mode);
        let mut direct = App::music(binding(layout, ""), true);
        press(&mut direct, KeyCode::Char('e'));
        assert_eq!(direct.player.effects.meter, MeterStyle::Spectrum);
        for mut external in [
            App::music(binding(layout, ""), false),
            App::spotify(binding(layout, "")),
            App::default(),
        ] {
            press(&mut external, KeyCode::Char('e'));
            assert!(!external.player.intent().analyze);
        }
    }
}

#[test]
fn meter_spans_the_playbar_and_rejects_stale_audio() {
    let mut a = session();
    a.config.ui.theme = Theme::Rose;
    sample(&mut a, 0, [0; 3]);
    let normal = screen(&a, false);
    press(&mut a, KeyCode::Char('e'));
    assert_eq!(screen(&a, false), normal);
    let stale = sample(&mut a, 100, [84, 50, 28]);
    let bars = screen(&a, false);
    let changes = normal.diff(&bars);
    assert!(changes.len() > 120);
    let middle = changes.iter().map(|(_, y, _)| *y).min().unwrap() + 1;
    assert!(changes.iter().all(|(x, y, c)| y.abs_diff(middle) <= 1
        && (*y == middle || normal[(*x, *y)].symbol() == c.symbol())));
    assert!(changes.iter().any(|(x, _, _)| *x < 6));
    assert!(changes.iter().any(|(x, _, _)| *x > 114));
    sample(&mut a, 200, [20, 90, 10]);
    assert_ne!(screen(&a, false), bars);
    a.player.seek_to(75);
    let after_seek = screen(&a, false);
    a.player.apply(stale);
    assert_eq!(screen(&a, false), after_seek);
    sample(&mut a, 75100, [70, 40, 30]);
    a.player.toggle();
    let paused = screen(&a, false);
    for _ in 0..3 {
        press(&mut a, KeyCode::Char('e'));
        assert_eq!(screen(&a, false), paused);
    }
    assert!(!a.player.intent().analyze);
}

#[test]
fn terminal_theme_keeps_its_background_with_vibes_mode_and_the_meter() {
    use ratatui::style::Color;
    let mut a = session();
    a.config = binding("left", "vibes_mode='F9'");
    sample(&mut a, 0, [0; 3]);
    press(&mut a, KeyCode::Char('e'));
    press(&mut a, KeyCode::F(9));
    for i in 1..=16 {
        sample(&mut a, i * 100, [94, 85, 77]);
    }
    assert!(a.player.effects.dancing());
    for mono in [false, true] {
        let frame = screen(&a, mono);
        assert!(frame.content.iter().all(|cell| cell.bg == Color::Reset
            && !matches!(cell.fg, Color::Rgb(..))
            && (!mono || cell.fg == Color::Reset)));
    }
}

#[test]
fn mode_scrambles_every_letter_at_matching_width_and_restores_the_original_frame() {
    let mut a = session();
    a.config = binding("vim", "vibes_mode='F9'");
    a.config.ui.theme = Theme::Rose;
    let theme = a.theme();
    sample(&mut a, 0, [0; 3]);
    press(&mut a, KeyCode::F(9));
    for i in 1..=16 {
        sample(&mut a, i * 100, [94, 85, 77]);
    }
    let mut baseline = session();
    baseline.config = a.config.clone();
    sample(&mut baseline, 1600, [0; 3]);
    let normal = screen(&baseline, false);
    let animated = screen(&a, false);
    use unicode_width::UnicodeWidthStr;
    let mut letters = 0;
    for (before, after) in normal.content.iter().zip(&animated.content) {
        assert_eq!(before.symbol().width(), after.symbol().width());
        if before.symbol().starts_with(char::is_alphanumeric) {
            assert_ne!(before.symbol(), after.symbol());
            letters += 1;
        }
    }
    assert!(letters > 100);
    // Sustained sound must keep turning the reels without another onset.
    sample(&mut a, 1700, [94, 85, 77]);
    let next = screen(&a, false);
    let turning = next
        .diff(&animated)
        .into_iter()
        .filter(|(x, y, c)| c.symbol() != next[(*x, *y)].symbol())
        .count();
    assert!(turning > letters * 9 / 10);
    assert_eq!(a.theme(), theme);
    assert_ne!(animated[(0, 0)].bg, normal[(0, 0)].bg);
    for (w, h) in [(80, 24), (68, 16), (40, 10), (20, 10), (120, 35)] {
        a.resize(w, h);
        let mono = screen(&a, true);
        assert!(
            mono.content
                .iter()
                .all(|cell| cell.fg == ratatui::style::Color::Reset)
        );
    }
    press(&mut a, KeyCode::F(9));
    assert_eq!(screen(&a, false), next);
    for i in 18..=33 {
        sample(&mut a, i * 100, [94, 85, 77]);
    }
    sample(&mut baseline, 3300, [0; 3]);
    assert_eq!(screen(&a, false), screen(&baseline, false));
    assert!(!a.player.intent().analyze);
    assert_eq!(a.theme(), theme);
    press(&mut a, KeyCode::F(9));
    press(&mut a, KeyCode::Char('/'));
    assert!(a.layer.is_some());
    let dialog = screen(&a, false);
    sample(&mut a, 3400, [95; 3]);
    assert_eq!(screen(&a, false), dialog);
    press(&mut a, KeyCode::Char('e'));
    assert_eq!(a.player.effects.meter, MeterStyle::Off);
}

#[test]
fn quiet_passages_settle_and_navigation_keeps_the_same_song() {
    let mut a = session();
    a.config = binding("left", "vibes_mode='F9'");
    let track = a.player.playing();
    press(&mut a, KeyCode::F(9));
    for i in 0..16 {
        sample(&mut a, i * 100, [80, 70, 60]);
    }
    press(&mut a, KeyCode::Down);
    assert_eq!(a.view().cursor, 1);
    assert_eq!(a.player.playing(), track);
    let active = screen(&a, false);
    for i in 16..40 {
        sample(&mut a, i * 100, [0; 3]);
    }
    let settled = screen(&a, false);
    assert_ne!(active, settled);
    press(&mut a, KeyCode::F(9));
    assert_eq!(settled, screen(&a, false));
}

#[test]
fn compact_plain_meter_leaves_the_percentage_in_place() {
    let mut a = session();
    a.config.ui.plain = true;
    press(&mut a, KeyCode::Char('e'));
    for (w, h) in [(40, 10), (80, 16), (120, 35)] {
        a.resize(w, h);
        sample(&mut a, 100, [90, 60, 30]);
        let before = screen(&a, true);
        sample(&mut a, 200, [10, 20, 90]);
        let after = screen(&a, true);
        let changes = before.diff(&after);
        assert!(changes.len() >= 2);
        assert!(
            changes
                .iter()
                .all(|(_, _, c)| c.symbol().is_ascii() && c.symbol() != "%")
        );
    }
}

#[test]
fn cycling_preserves_playback_and_restores_the_original_frame() {
    for (w, h) in [(120, 35), (80, 24), (80, 16), (40, 10)] {
        let mut a = session();
        a.resize(w, h);
        sample(&mut a, 0, [0; 3]);
        let original = screen(&a, false);
        let intent = a.player.intent();
        press(&mut a, KeyCode::Char('e'));
        for i in 1..=8 {
            sample(&mut a, i * 100, [84, 64, 47]);
        }
        let spectrum = screen(&a, false);
        let active = a.player.intent();
        assert_ne!(spectrum, original);
        press(&mut a, KeyCode::Char('e'));
        let echo = screen(&a, false);
        assert_ne!(echo, spectrum);
        assert_ne!(echo, original);
        assert_eq!(a.player.intent(), active);
        press(&mut a, KeyCode::Char('e'));
        let tide = screen(&a, false);
        assert_ne!(tide, echo);
        assert_ne!(tide, spectrum);
        assert_ne!(tide, original);
        assert_eq!(a.player.intent(), active);
        press(&mut a, KeyCode::Char('e'));
        assert_eq!(a.player.intent(), intent);
        assert_eq!(original, screen(&a, false));
    }
}

#[test]
fn echo_travels_left_and_clears_after_silence_or_seek() {
    let mut a = session();
    sample(&mut a, 0, [0; 3]);
    let original = screen(&a, false);
    for _ in 0..2 {
        press(&mut a, KeyCode::Char('e'));
    }
    sample(&mut a, 25, [90, 20, 0]);
    let first = screen(&a, false);
    assert!(original.diff(&first).iter().all(|(x, _, _)| *x > 110));
    for i in 2..=17 {
        sample(&mut a, i * 25, [0; 3]);
    }
    let center = screen(&a, false);
    let changes = original.diff(&center);
    assert!(!changes.is_empty());
    assert!(changes.iter().all(|(x, _, _)| (50..70).contains(x)));
    for i in 18..=34 {
        sample(&mut a, i * 25, [0; 3]);
    }
    assert_eq!(screen(&a, false), original);
    sample(&mut a, 900, [90, 0, 0]);
    a.player.seek_to(75);
    let clean = screen(&a, false);
    sample(&mut a, 75000, [0; 3]);
    assert_eq!(screen(&a, false), clean);
}

#[test]
fn mode_cycles_all_six_backgrounds_over_sustained_audio() {
    let mut a = session();
    a.config = binding("left", "vibes_mode='F9'");
    a.config.ui.theme = Theme::Rose;
    press(&mut a, KeyCode::F(9));
    let mut backgrounds = Vec::new();
    for i in 0..16 {
        sample(&mut a, i * 100, [81, 70, 43]);
    }
    for i in 0..6 {
        for j in 0..14 {
            sample(&mut a, (16 + 14 * i + j) * 100, [81, 70, 43]);
        }
        let bg = screen(&a, false)[(0, 0)].bg;
        assert!(!backgrounds.contains(&bg));
        backgrounds.push(bg);
    }
    press(&mut a, KeyCode::F(9));
    assert!(!a.player.effects.mode);
}

#[test]
fn pixel_meters_leave_the_text_alone_and_hide_on_pause() {
    let mut a = session();
    a.config.ui.theme = Theme::Rose;
    let render = |a: &App, mono| {
        let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
        let surfaces = ui::render_frame(&mut buf, a, mono, &mut Default::default(), true);
        (buf, surfaces.meter)
    };
    sample(&mut a, 0, [0; 3]);
    let original = render(&a, false);
    let mut frames = Vec::new();
    for i in 1..=3 {
        press(&mut a, KeyCode::Char('e'));
        for j in 0..3 {
            sample(
                &mut a,
                i * 100 + j * 20,
                [[91, 78, 59], [82, 72, 48], [80, 66, 50]][j as usize],
            );
        }
        let (buf, frame) = render(&a, false);
        let frame = frame.unwrap();
        let controls = frame.rect.inner(ratatui::layout::Margin::new(1, 1));
        for pos in controls.positions() {
            assert_eq!(buf[pos], original.0[pos]);
        }
        assert_eq!(frame.rect.height, 5);
        assert!(frame.rect.width > 110);
        let pixels = frame.rgba();
        assert_eq!(
            pixels.len(),
            ui::MeterFrame::WIDTH * ui::MeterFrame::HEIGHT * 4
        );
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
        assert!(pixels.chunks_exact(4).any(|p| p[3] == 0));
        assert!(!frames.contains(&pixels));
        frames.push(pixels);
        assert!(render(&a, true).1.is_none());
    }
    a.player.toggle();
    assert!(render(&a, false).1.is_none());
}

#[test]
fn meter_peaks_reach_both_borders_in_expanded_and_compact_players() {
    let mut a = session();
    a.config.ui.theme = Theme::Rose;
    press(&mut a, KeyCode::Char('e'));
    press(&mut a, KeyCode::Char('e'));
    sample(&mut a, 100, [100; 3]);
    for (width, height, rows, pad) in [(120, 35, 5, 0), (80, 24, 5, 0), (40, 16, 4, 8)] {
        a.resize(width, height);
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
        let surfaces = ui::render_frame(&mut buf, &a, false, &mut Default::default(), true);
        let frame = surfaces.meter.unwrap();
        assert_eq!(frame.rect, surfaces.player.unwrap().rect);
        assert_eq!(frame.rect.height, rows);
        let pixels = frame.rgba();
        let lit: Vec<_> = pixels
            .chunks_exact(ui::MeterFrame::WIDTH * 4)
            .map(|row| row.chunks_exact(4).any(|p| p[3] > 0))
            .collect();
        assert_eq!(lit.len(), ui::MeterFrame::HEIGHT + 2 * pad);
        for (y, active) in lit.into_iter().enumerate() {
            assert_eq!(active, (pad..pad + ui::MeterFrame::HEIGHT).contains(&y));
        }
    }
}

#[test]
fn mode_fades_both_ways_and_reverses_without_resetting_the_meter() {
    let mut a = session();
    a.config = binding("left", "vibes_mode='F9'");
    press(&mut a, KeyCode::Char('e'));
    let original = screen(&a, true);
    let coverage = |app: &App| {
        let frame = screen(app, true);
        original
            .content
            .iter()
            .zip(&frame.content)
            .filter(|(before, after)| {
                before.symbol().starts_with(char::is_alphanumeric)
                    && before.symbol() != after.symbol()
            })
            .count()
    };
    press(&mut a, KeyCode::F(9));
    let mut rising = vec![coverage(&a)];
    for i in 1..=8 {
        sample(&mut a, i * 100, [60, 55, 30]);
        let current = coverage(&a);
        assert!(current > *rising.last().unwrap());
        rising.push(current);
    }
    press(&mut a, KeyCode::F(9));
    assert_eq!(coverage(&a), rising[8]);
    sample(&mut a, 900, [60, 55, 30]);
    assert_eq!(coverage(&a), rising[7]);
    press(&mut a, KeyCode::F(9));
    sample(&mut a, 1000, [60, 55, 30]);
    assert!(coverage(&a).abs_diff(rising[8]) <= 2);
    press(&mut a, KeyCode::F(9));
    for i in 11..=18 {
        sample(&mut a, i * 100, [60, 55, 30]);
    }
    assert!(!a.player.effects.dancing());
    assert_eq!(a.player.effects.meter, MeterStyle::Spectrum);
    assert!(a.player.intent().analyze);
}
