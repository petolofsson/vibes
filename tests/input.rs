use crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers,
    MouseButton::{Left, Right},
    MouseEvent,
    MouseEventKind::{self, *},
};
use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use vibes::{
    actions::{Action, Keymap},
    app::{App, Comment, Editor, Layer},
    config::{Config, InputOptions, Theme, files::Source},
    navigation::{Pane, Route},
    provider::{Item, WINDOW},
    ui,
};

fn left(w: u16, h: u16) -> App {
    let mut a = App::default();
    a.resize(w, h);
    a
}

fn enable_range(a: &mut App) {
    a.config.keys = Config::parse("schema_version=1\n[keys]\nrange='Shift+V'")
        .expect("valid range shortcut")
        .keys;
}

fn press(a: &mut App, key: KeyCode) {
    a.input(key.into(), 0);
    a.resolve_pending();
}

fn type_text(a: &mut App, text: &str) {
    for c in text.chars() {
        press(a, KeyCode::Char(c));
    }
}

fn ctrl(a: &mut App, c: char) {
    a.input(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL), 0);
}

fn add_selection(a: &mut App) {
    ctrl(a, 'a');
    press(a, KeyCode::Tab);
}

fn screen(a: &App) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
    ui::render(&mut buf, a, false);
    buf
}

fn locate(a: &App, text: &str) -> (u16, u16) {
    let buf = screen(a);
    for y in (0..a.height).rev() {
        // Ratatui reserves empty cells after wide glyphs. Skip those cells
        // before measuring the prefix, so mouse clicks land on the rendered text.
        let mut line = String::new();
        let mut x = 0;
        while x < a.width {
            let symbol = buf[(x, y)].symbol();
            line.push_str(symbol);
            x += unicode_width::UnicodeWidthStr::width(symbol).max(1) as u16;
        }
        if let Some(i) = line.find(text) {
            return (unicode_width::UnicodeWidthStr::width(&line[..i]) as u16, y);
        }
    }
    panic!("Missing control {text:?} in {buf:?}")
}

fn outlined_search(a: &App, text: &str) -> (u16, u16) {
    let (x, y) = locate(a, text);
    let buf = screen(a);
    let left = x - 2;
    let right = (x..a.width)
        .find(|&col| buf[(col, y - 1)].symbol() == "╮")
        .expect("search outline should have a top-right corner");
    for (col, corners) in [(left, ["╭", "│", "╰"]), (right, ["╮", "│", "╯"])] {
        for (row, glyph) in (y - 1..=y + 1).zip(corners) {
            assert_eq!(buf[(col, row)].symbol(), glyph);
        }
    }
    for col in left + 1..right {
        assert_eq!(buf[(col, y - 1)].symbol(), "─");
        assert_eq!(buf[(col, y + 1)].symbol(), "─");
    }
    (x, y)
}

fn pointer(a: &mut App, kind: MouseEventKind, x: u16, y: u16, ms: u64) -> bool {
    let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
    let map = ui::render(&mut buf, a, false);
    let handled = a.mouse(
        &map,
        MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
        ms,
    );
    a.resolve_pending();
    handled == vibes::app::mouse::MouseEffect::Action
}

fn click(a: &mut App, label: &str) {
    let (x, y) = locate(a, label);
    assert!(pointer(a, Down(Left), x, y, 0), "{label} at {x},{y}");
    assert!(!pointer(a, Up(Left), x, y, 0));
}

#[test]
fn pointer_feedback_does_not_select_or_repeat_draws() {
    use vibes::app::mouse::MouseEffect;
    let mut a = left(120, 35);
    a.config.ui.theme = Theme::Rose;
    let initial = screen(&a);
    let (x, y) = locate(&a, "Info");
    let mut buf = Buffer::empty(initial.area);
    let hits = ui::render(&mut buf, &a, false);
    let event = |column, row| MouseEvent {
        kind: Moved,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    let before = a.player.intent();
    let focus = a.focus;
    assert_eq!(a.mouse(&hits, event(x, y), 0), MouseEffect::Paint);
    assert_ne!(screen(&a)[(x, y)].bg, initial[(x, y)].bg);
    for i in 0..100 {
        assert_eq!(a.mouse(&hits, event(x + i % 4, y), 1), MouseEffect::None);
    }
    let (hint, row) = locate(&a, "quit");
    assert_eq!(a.mouse(&hits, event(hint, row), 2), MouseEffect::Paint);
    assert_eq!(a.mouse(&hits, event(hint + 1, row), 3), MouseEffect::None);
    assert_eq!(initial, screen(&a));
    assert_eq!(focus, a.focus);
    assert_eq!(a.player.intent(), before);
    a.config.ui.mouse = false;
    assert_eq!(a.mouse(&hits, event(x, y), 4), MouseEffect::None);
}

#[test]
fn terminal_palette_follows_the_emulator_and_honors_role_overrides() {
    let mut a = App::default();
    a.resize(120, 35);
    enable_range(&mut a);
    type_text(&mut a, "5sVsVw");
    assert_eq!(a.theme(), Theme::Terminal);
    let check = |a: &App, focus, selection, playing, marked| {
        let buf = screen(a);
        for (label, color) in [
            ("vibes", Color::Reset),
            ("Sleepers", Color::Reset),
            ("[+ Playlist]", focus),
            ("Signal Lights", selection),
            ("⏸", Color::Red),
            ("2 marked", marked),
        ] {
            assert_eq!(buf[locate(a, label)].fg, color, "{label}");
        }
        assert!(buf.content.iter().all(|cell| {
            cell.bg == Color::Reset
                && [
                    Color::Reset,
                    Color::DarkGray,
                    Color::Red,
                    focus,
                    selection,
                    playing,
                    marked,
                ]
                .contains(&cell.fg)
        }));
    };
    check(&a, Color::Cyan, Color::Magenta, Color::Green, Color::Yellow);
    a.reconfigure(Config::parse(
        "schema_version=1\n[ui]\nfollow_terminal=true\n[roles]\nfocus='magenta'\nselection='blue'\nplaying='yellow'\nmarked='red'",
    ));
    check(&a, Color::Magenta, Color::Blue, Color::Yellow, Color::Red);
    click(&mut a, "⏸");
    assert_eq!(screen(&a)[locate(&a, " ▶ ")].fg, Color::Yellow);
    type_text(&mut a, "?");
    assert_eq!(screen(&a)[locate(&a, "▂▄▆▃")].fg, Color::Magenta);
}

#[test]
fn sign_in_menus_use_terminal_colors_and_respect_no_color() {
    let mut config = Config::default();
    let draw = |config: &Config, mono| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
        assert!(ui::login(
            &mut buf,
            config,
            mono,
            "Library",
            &["> Album"],
            &[],
            Some(0)
        ));
        buf
    };
    assert_eq!(config.ui.theme, Theme::Terminal);
    let buf = draw(&config, false);
    assert!(buf.content.iter().all(|cell| cell.bg == Color::Reset));
    assert!(
        buf.content
            .iter()
            .any(|cell| cell.symbol() == ">" && cell.fg == Color::Magenta)
    );
    config.ui.theme = Theme::Rose;
    assert!(
        draw(&config, false)
            .content
            .iter()
            .any(|cell| matches!(cell.bg, Color::Rgb(..)))
    );
    assert!(
        draw(&config, true)
            .content
            .iter()
            .all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset)
    );
    config.ui.plain = true;
    for mono in [false, true] {
        let buf = draw(&config, mono);
        assert!(buf.content.iter().all(|cell| cell.symbol().is_ascii()));
        assert_eq!(
            buf.content
                .iter()
                .filter(|cell| cell.symbol() == "+")
                .count(),
            4
        );
    }
}

#[test]
fn left_is_the_default_and_vim_movement_is_opt_in() {
    let mut app = App::default();
    assert_eq!(app.config.ui.keymap, Keymap::Left);
    let at = app.player.seconds;
    for key in ["j", "k", "h", "l", "g g", "G", "t", "q", "n", "p", "<", ">"] {
        assert_eq!(app.config.keys.find(key), None, "{key}");
    }
    type_text(&mut app, "sj");
    assert_eq!(app.view().cursor, 1);
    type_text(&mut app, "k");
    assert_eq!(app.view().cursor, 1);
    app.resize(120, 35);
    type_text(&mut app, "wa");
    assert_eq!(app.focus, Pane::Browse);
    type_text(&mut app, "d");
    assert_eq!(app.focus, Pane::List);
    type_text(&mut app, "d");
    assert_eq!(app.focus, Pane::Lyrics);
    type_text(&mut app, "a");
    assert_eq!(app.focus, Pane::List);
    assert_eq!((app.view().cursor, app.player.seconds), (0, at));
    type_text(&mut app, "A");
    assert_eq!(app.player.seconds, at - 5);
    type_text(&mut app, "D");
    assert_eq!(app.player.seconds, at);
    type_text(&mut app, "E");
    assert_eq!(app.player.current(), 1);
    type_text(&mut app, "Q ");
    assert_eq!(app.player.current(), 0);
    assert!(app.player.paused);
    type_text(&mut app, "/qwsad");
    ctrl(&mut app, 'c');
    assert!(!app.quit);
    locate(&app, "QUIT VIBES?");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.layer,Some(Layer::Edit(Editor::Filter,ref text,0)) if text=="qwsad"));
    ctrl(&mut app, 'c');
    press(&mut app, KeyCode::Enter);
    assert!(app.quit);
}

#[test]
fn signed_in_playlist_destination_uses_filtered_index_and_live_bindings() {
    use vibes::app::music::MusicRequest;
    let mut a = App::music(Config::default(), true);
    a.enable_public_comments();
    a.resize(120, 35);
    a.show_music(signed_page(false));
    a.show_music(signed_page(true));
    let frame: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
    assert!(!frame.contains("[+ Playlist"));
    ctrl(&mut a, 'a');
    locate(&a, "YouTube Music");
    locate(&a, "Confirm to save on YouTube.");
    press(&mut a, KeyCode::Esc);
    assert!(a.take_music_request().is_none());
    add_selection(&mut a);
    type_text(&mut a, "/late");
    outlined_search(&a, "⌕ Filter late_");
    locate(&a, "│ 1 match");
    click(&mut a, "Late evening walk");
    assert!(a.layer.is_none());
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 2,
            tracks: vec![11],
            from_playback: false,
        })
    );
    assert!(a.player.queue().is_empty());
    type_text(&mut a, "?");
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nappend='Alt+Y'\ndown='e'\n",
    ));
    locate(&a, "Alt+Y");
    locate(&a, "5E moves five rows");
    press(&mut a, KeyCode::Esc);
    type_text(&mut a, "s");
    assert_eq!(a.view().cursor, 0);
    type_text(&mut a, "e");
    assert_eq!(a.view().cursor, 1);
}

#[test]
fn playlist_picker_tracks_the_destination_across_filter_refresh_and_resize() {
    use vibes::app::music::MusicRequest;
    for filtered in [false, true] {
        let mut a = signed_picker();
        if filtered {
            type_text(&mut a, "/evening");
        } else {
            press(&mut a, KeyCode::Down);
        }
        press(&mut a, KeyCode::Down);
        ctrl(&mut a, 'c');
        refresh_playlists(&mut a, &[2, 0, 1]);
        a.resize(40, 24);
        press(&mut a, KeyCode::Esc);
        locate(&a, "Late evening walk");
        a.resize(120, 35);
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Add {
                collection: 0,
                index: 0,
                tracks: vec![11],
                from_playback: false,
            })
        );
    }
}

#[test]
fn removed_destination_requires_a_fresh_choice_without_losing_the_query() {
    use vibes::app::music::MusicRequest;
    let mut a = signed_picker();
    type_text(&mut a, "/evening");
    refresh_playlists(&mut a, &[0, 2]);
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
    a.resize(20, 10);
    locate(&a, "Pick again");
    a.resize(19, 9);
    press(&mut a, KeyCode::Down);
    a.resize(32, 16);
    locate(&a, "Choose again");
    locate(&a, "evening_");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert!(matches!(
        a.take_music_request(),
        Some(MusicRequest::Add { index: 1, .. })
    ));
}

#[test]
fn playlist_click_requires_a_new_frame_after_refresh_or_resize() {
    for resize in [false, true] {
        let mut a = signed_picker();
        let (column, row) = locate(&a, "Late evening walk");
        let hits = ui::render(&mut screen(&a), &a, false);
        let expected = if resize {
            a.resize(112, 32);
            2
        } else {
            refresh_playlists(&mut a, &[2, 0, 1]);
            0
        };
        let _ = a.mouse(
            &hits,
            MouseEvent {
                kind: Down(Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            },
            0,
        );
        assert!(a.take_music_request().is_none());
        click(&mut a, "Late evening walk");
        assert!(matches!(
            a.take_music_request(),
            Some(vibes::app::music::MusicRequest::Add { index, .. }) if index == expected
        ));
    }
}

fn signed_picker() -> App {
    let mut a = App::music(Config::default(), true);
    a.enable_public_comments();
    a.resize(120, 35);
    a.show_music(signed_page(false));
    a.show_music(signed_page(true));
    add_selection(&mut a);
    a
}

fn refresh_playlists(a: &mut App, order: &[usize]) {
    let original = signed_page(false);
    let mut page = (*original).clone();
    let mut remap = vec![None; original.rows.len()];
    page.rows = order
        .iter()
        .enumerate()
        .map(|(i, &old)| {
            let mut row = original.rows[old].clone();
            row.item = Item::Playlist(i as u16);
            remap[old] = Some(i as u16);
            row
        })
        .collect();
    a.refresh_music(&page.into(), &remap);
}

#[test]
fn default_bindings_leave_text_intact_and_use_left_hand_movement() {
    let mut a = left(120, 35);
    for label in ["WASD nav", "↵ select", "/ filter", "V sort", "⌃C quit"] {
        assert_eq!(locate(&a, label).1, 33);
    }
    locate(&a, "⌃A add");
    type_text(&mut a, "3swjk");
    assert_eq!(a.view().cursor, 2);
    type_text(&mut a, "/wsq Q n ");
    assert!(matches!(a.layer,Some(Layer::Edit(Editor::Filter,ref text,0)) if text=="wsq Q n "));
    assert!(!a.quit && !a.player.paused);
    press(&mut a, KeyCode::Esc);
    type_text(&mut a, "t");
    assert!(!a.view().sorted && a.layer.is_none());
    type_text(&mut a, "v");
    assert!(a.view().sorted);
    type_text(&mut a, "a");
    assert_eq!(a.focus, Pane::Browse);
    assert!(a.pins.browse);
    type_text(&mut a, "R");
    assert!(!a.reload);
    type_text(&mut a, "T");
    assert!(a.layer.is_none());
    ctrl(&mut a, 'c');
    press(&mut a, KeyCode::Enter);
    assert!(a.quit);

    let mut tiny = left(30, 8);
    type_text(&mut tiny, "q");
    assert!(!tiny.quit && tiny.layer.is_none());
    ctrl(&mut tiny, 'c');
    press(&mut tiny, KeyCode::Enter);
    assert!(tiny.quit);
}

#[test]
fn classic_is_a_legacy_name_for_the_left_hand_default() {
    use clap::ValueEnum;
    assert_eq!(Keymap::value_variants(), &[Keymap::Left, Keymap::Vim]);
    let default = Config::default();
    assert_eq!(default.ui.keymap, Keymap::Left);
    let legacy = "schema_version=1\n[ui]\nkeymap='classic'";
    let old = Config::parse(legacy).unwrap();
    assert_eq!(old.ui.keymap, Keymap::Left);
    for &action in Action::ALL {
        assert_eq!(old.keys.aliases(action), default.keys.aliases(action));
    }
    for key in ["q", "Ctrl+B", "Ctrl+R", "Ctrl+T"] {
        assert_eq!(old.keys.find(key), None);
    }
    let custom = Config::parse(&format!("{legacy}\n[keys]\nfilter='q'")).unwrap();
    assert_eq!(custom.keys.find("q"), Some(Action::Filter));
}

#[test]
fn left_remaps_validate_against_the_effective_keymap() {
    let base = "schema_version=1\n[ui]\nkeymap='left'\n[keys]\n";
    for bad in [
        "help=['w']",
        "sort=['s']",
        "help=['Ctrl+Q']",
        "quit=['Shift+E']",
        "filter=['Ctrl+C']",
    ] {
        assert!(Config::parse(&format!("{base}{bad}")).is_err());
    }
    let mut a = left(120, 35);
    a.config = Config::parse(&format!("{base}filter=['e']")).unwrap();
    a.config.ui.plain = true;
    assert!(
        screen(&a)
            .content
            .iter()
            .all(|cell| cell.symbol().is_ascii())
    );
    let (x, y) = locate(&a, "E filter");
    assert!(!pointer(&mut a, Down(Left), x, y, 0));
    assert!(a.layer.is_none());
    press(&mut a, KeyCode::Char('e'));
    assert!(a.layer.is_some());
    let config = Source::Explicit("examples/config.toml".into())
        .load(
            InputOptions {
                keymap: Some(Keymap::Left),
                no_mouse: true,
                ..Default::default()
            },
            true,
        )
        .unwrap();
    assert_eq!(config.keys.find("/"), Some(Action::Filter));
    assert!(!config.ui.mouse);
    a.reconfigure(Ok(config));
    assert!(!pointer(&mut a, Down(Left), 8, 32, 1));
    assert!(!a.player.paused);
}

#[test]
fn overlapping_shortcuts_are_opt_in_for_both_presets() {
    for preset in ["left", "vim"] {
        let config = format!("schema_version=1\n[ui]\nkeymap='{preset}'\n");
        let mut a = left(120, 35);
        a.reconfigure(Config::parse(&config));
        let optional = [
            (Action::Browse, "b"),
            (Action::Context, "C"),
            (Action::Reload, "R"),
            (Action::Refresh, "Alt+R"),
            (Action::Playlists, "g p"),
            (Action::Home, "g h"),
            (Action::Library, "g l"),
            (Action::AddSelection, "Alt+A"),
            (Action::Theme, "T"),
            (Action::Transliteration, "g t"),
            (Action::MarkScope, "Alt+M"),
            (Action::Related, "g e"),
            (Action::Follow, "F"),
            (Action::Lyrics, "L"),
            (Action::Artist, "i"),
            (Action::Range, "V"),
        ];
        for (action, key) in optional {
            assert!(a.config.keys.aliases(action).is_empty());
            assert_eq!(a.config.keys.find(key), None);
        }
        assert_eq!(a.config.keys.find("v"), Some(Action::Sort));
        type_text(&mut a, "V");
        assert!(a.view().range.is_none());
        type_text(&mut a, "?/range");
        locate(&a, "No matches");
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "/add_selection");
        locate(&a, "No matches");
        let mut restored = config + "[keys]\n";
        for (action, key) in optional {
            restored.push_str(&format!("{}='{key}'\n", action.id()));
        }
        a.reconfigure(Config::parse(&restored));
        locate(&a, "Alt+A");
        for (action, key) in optional {
            assert_eq!(a.config.keys.find(key), Some(action));
        }
        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "b");
        assert_eq!(a.focus, Pane::Browse);
        type_text(&mut a, "bC");
        assert_eq!(a.focus, Pane::Lyrics);
        type_text(&mut a, "Cgl");
        assert_eq!(a.view().route(), &Route::Library);
        type_text(&mut a, "gh");
        assert_eq!(a.view().route(), &Route::Home);
    }
}

#[test]
fn shortcuts_share_one_format_and_remap_across_terminal_sizes() {
    for mut a in [left(120, 35), left(80, 24)] {
        type_text(&mut a, "sjk");
        assert_eq!(a.view().cursor, 1);
        type_text(&mut a, "w?");
        assert_eq!(a.config.format_key("Alt+Right"), "Alt+→");
        type_text(&mut a, "/shift+tab");
        locate(&a, "⇧Tab");
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "/add_to_playlist");
        locate(&a, "⌃A");
        a.reconfigure(Config::parse(
            "schema_version=1\n[keys]\nadd_to_playlist=['Ctrl+E','g x']",
        ));
        locate(&a, "⌃E, G X");
        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "gx");
        assert!(matches!(a.layer, Some(Layer::Playlists(0))));
    }
    let mut vim = App::default();
    vim.reconfigure(Config::parse("schema_version=1\n[ui]\nkeymap='vim'"));
    type_text(&mut vim, "js");
    assert_eq!(vim.view().cursor, 1);
    type_text(&mut vim, "k");
    assert_eq!(vim.view().cursor, 0);
}

#[test]
fn search_defaults_to_ctrl_space_and_follows_the_config() {
    for preset in ["left", "vim"] {
        let config = Config::parse(&format!("schema_version=1\n[ui]\nkeymap='{preset}'")).unwrap();
        assert_eq!(config.keys.aliases(Action::Filter), &["/"]);
        assert_eq!(config.keys.find("f"), None);
        assert_eq!(config.keys.find("Ctrl+Space"), Some(Action::MusicSearch));
        assert_eq!(config.keys.find("Space"), Some(Action::Pause));
        assert_eq!(config.keys.find("g s"), None);
        for (action, old) in [
            (Action::Recommendations, "g r"),
            (Action::Radio, "g a"),
            (Action::Discovery, "g d"),
            (Action::Comments, "g c"),
            (Action::WriteComment, "g m"),
        ] {
            assert!(config.keys.aliases(action).is_empty());
            assert_eq!(config.keys.key(action), "");
            assert_eq!(config.keys.find(old), None);
        }
        let mut a = App::music(config, true);
        a.resize(80, 24);
        ctrl(&mut a, ' ');
        type_text(&mut a, "two words");
        assert!(
            matches!(&a.layer, Some(Layer::Edit(Editor::MusicSearch, text, _)) if text == "two words")
        );
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn music_sidebar_aligns_search_groups_and_mixes_without_account_controls() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    for (width, height, gap) in [(80, 24, 1), (120, 35, 2)] {
        let mut a = App::music(Config::default(), true);
        a.resize(width, height);
        a.pins.info = false;
        a.set_browse_groups(&["Home", "Explore", "Charts"]);
        a.show_music(signed_page(false));
        let (x, y) = locate(&a, "Search");
        let browse = y + 1 + gap;
        let home = browse + gap;
        let mixes = home + 2 + gap;
        for (label, row) in [
            ("Home", home),
            ("Explore", home + 1),
            ("Charts", home + 2),
            ("Top Picks", mixes + gap),
            ("Radio", mixes + gap + 1),
            ("Discovery", mixes + gap + 2),
        ] {
            assert_eq!(locate(&a, label), (x, row), "{label}");
        }
        let buf = screen(&a);
        assert!(
            !buf.content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .contains("Account")
        );
        assert_eq!(locate(&a, "Playlists"), (x, y + 1));
        assert_eq!(buf[(x, y)].style(), buf[(x, y + 1)].style());
        assert_eq!(locate(&a, "BROWSE"), (x, browse));
        assert_eq!(locate(&a, "MIXES"), (x, mixes));
        assert!(!pointer(&mut a, Down(Left), x, browse, 0));
        assert!(!pointer(&mut a, Down(Left), x, mixes, 0));
        type_text(&mut a, "a");
        press(&mut a, KeyCode::End);
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Catalog(CatalogQuery::Discovery))
        );
    }
}

#[test]
fn search_shortcut_and_header_keep_the_popup_even_with_browse_focused() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    a.pins.info = false;
    a.set_browse_groups(&["For You", "Explore", "Charts"]);
    a.show_music(signed_page(false));
    let search = locate(&a, "Search");
    click(&mut a, "For You");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Sections { group: 0 })
    );
    a.show_sections(0, (0..30).map(|i| format!("Section {i}")).collect());
    assert_eq!(locate(&a, "Section 0").0, search.0 + 2);
    press(&mut a, KeyCode::End);
    let last = locate(&a, "Discovery");
    ctrl(&mut a, ' ');
    type_text(&mut a, "seaside");
    locate(&a, "SEARCH   /   YouTube Music");
    locate(&a, "Search seaside_");
    assert!(a.take_music_request().is_none());
    press(&mut a, KeyCode::Esc);
    assert_eq!(locate(&a, "Discovery"), last);
    press(&mut a, KeyCode::Home);
    let (x, y) = locate(&a, "Playlists  Search");
    let x = x + "Playlists  ".len() as u16;
    assert!(pointer(&mut a, Down(Left), x, y, 0));
    assert!(!pointer(&mut a, Up(Left), x, y, 0));
    a.paste("seaside");
    locate(&a, "SEARCH   /   YouTube Music");
    // Both the sidebar and the popup now have a Search label.
    let buf = screen(&a);
    for (i, ch) in "Search".chars().enumerate() {
        assert_eq!(
            buf[(search.0 + i as u16, search.1)].symbol(),
            ch.to_string()
        );
    }
    a.resize(60, 15);
    locate(&a, "SEARCH   /   YouTube Music");
    locate(&a, "Search seaside_");
    a.resize(80, 24);
    locate(&a, "SEARCH   /   YouTube Music");
    locate(&a, "Search seaside_");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Search(
            "seaside".into()
        )))
    );
    assert!(a.layer.is_none() && a.take_music_request().is_none());
}

#[test]
fn sidebar_and_header_open_the_same_provider_search_popup() {
    for (mut a, title) in [
        (
            App::music(Config::default(), true),
            "SEARCH   /   YouTube Music",
        ),
        (App::spotify(Config::default()), "SEARCH   /   Spotify"),
    ] {
        a.resize(120, 35);
        a.show_music(signed_page(false));
        click(&mut a, "Search");
        assert_eq!(a.focus, Pane::Browse);
        locate(&a, title);
        a.paste("an especially long title with 風");
        let popup = screen(&a);
        a.resize(60, 15);
        locate(&a, title);
        locate(&a, "with 風");
        a.resize(120, 35);
        assert_eq!(screen(&a), popup);
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.focus, Pane::Browse);
        let (header, row) = locate(&a, "Playlists  Search");
        let col = header + "Playlists  ".len() as u16;
        assert!(pointer(&mut a, Down(Left), col, row, 0));
        a.paste("an especially long title with 風");
        assert_eq!(screen(&a), popup);
        press(&mut a, KeyCode::Esc);
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn sidebar_search_submits_once_with_the_shortcut_disabled() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    a.pins.info = false;
    a.show_music(signed_page(false));
    type_text(&mut a, "a");
    assert!(a.take_music_request().is_none());
    a.reconfigure(Config::parse("schema_version=1\n[keys]\nmusic_search=[]"));
    a.pins.browse = false;
    click(&mut a, "Search");
    assert!(a.browse_visible() && !a.pins.browse);
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
    a.paste("  seaside  ");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Search(
            "seaside".into()
        )))
    );
    assert!(a.layer.is_none() && a.take_music_request().is_none());
}

#[test]
fn search_help_tracks_remaps_and_explicitly_disabled_shortcuts() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    type_text(&mut a, "?/music_search");
    let (_, y) = locate(&a, "Search YouTube Music");
    assert_eq!(locate(&a, "⌃␣").1, y);
    a.reconfigure(Config::parse("schema_version=1\n[keys]\nmusic_search=[]"));
    assert!(a.config.keys.aliases(Action::MusicSearch).is_empty());
    assert_eq!(locate(&a, "Unbound").1, y);
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nmusic_search='F3'\ncomments=[]",
    ));
    assert_eq!(locate(&a, "F3").1, y);
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Esc);
    ctrl(&mut a, ' ');
    assert!(a.layer.is_none());
    press(&mut a, KeyCode::F(3));
    assert!(matches!(
        a.layer,
        Some(Layer::Edit(Editor::MusicSearch, ..))
    ));
    assert!(Config::parse("schema_version=1\n[keys]\nhelp='Ctrl+Space'").is_err());
}

#[test]
fn drag_previews_then_seeks_once_even_if_released_outside_the_bar() {
    for (w, h, start, dot) in [(60, 15, 1, "•"), (80, 24, 12, "•"), (120, 35, 12, "")] {
        let mut a = left(w, h);
        a.config.ui.nerd_font = dot == "";
        type_text(&mut a, " ");
        let (x, y) = locate(&a, dot);
        let before = a.player.intent();
        for kind in [Down(Right), Drag(Left), Up(Left), ScrollUp] {
            assert!(!pointer(&mut a, kind, x, y, 0));
        }
        assert!(pointer(&mut a, Down(Left), x, y, 0));
        assert!(pointer(&mut a, Up(Left), x, y, 0));
        assert_eq!(a.player.intent().seek, before.seek);
        assert!(pointer(&mut a, Down(Left), x, y, 0));
        assert!(pointer(&mut a, Drag(Left), w / 2, y - 2, 1));
        assert_eq!(locate(&a, dot), (w / 2, y));
        assert!(pointer(&mut a, Drag(Left), w - 1, y + 1, 2));
        assert_eq!(locate(&a, dot), (w - 1 - start, y));
        if w >= 80 {
            assert_eq!(locate(&a, "04:17"), (5, y));
            assert_eq!(locate(&a, "−00:01"), (w - 11, y));
        } else {
            locate(&a, "04:17 / 04:18");
        }
        assert_eq!(
            (a.player.seconds, a.player.intent().seek),
            (78, before.seek)
        );
        assert!(pointer(&mut a, Up(Left), w - 1, y + 1, 3));
        assert_eq!(
            (a.player.seconds, a.player.intent().seek),
            (257, before.seek + 1)
        );
        assert!(a.player.paused);
        assert_eq!(a.focus, Pane::List);
        assert!(pointer(&mut a, Down(Left), start, y, 4));
        assert!(pointer(&mut a, Up(Left), 0, y, 5));
        assert_eq!(a.player.seconds, 0);
        assert_eq!(locate(&a, dot), (start, y));
        assert!(pointer(&mut a, Down(Left), x, y, 6));
        a.resize(w + 1, h);
        assert!(!pointer(&mut a, Up(Left), x, y, 7));
        assert_eq!(a.player.seconds, 0);
        a.config.ui.mouse = false;
        assert!(!pointer(&mut a, Down(Left), x, y, 8));
    }
}

#[test]
fn signed_in_progress_needs_a_duration_and_never_seeks_a_different_song() {
    use vibes::playback::{Status, Update};
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    press(&mut a, KeyCode::Enter);
    let intent = a.player.intent();
    let (_, y) = locate(&a, "•");
    assert!(!pointer(&mut a, Down(Left), 50, y, 0));
    a.player.apply_single(Update {
        levels: None,
        generation: intent.generation,
        seek: intent.seek,
        status: Status::Playing,
        seconds: 0,
        duration: 200,
    });
    assert!(pointer(&mut a, Down(Left), 50, y, 0));
    assert!(pointer(&mut a, Up(Left), 50, y, 1));
    assert_eq!(a.player.seconds, 80);
    assert!(!a.player.paused);
    assert!(pointer(&mut a, Down(Left), 80, y, 2));
    a.player.skip(1);
    let next = a.player.intent();
    assert_ne!(intent.generation, next.generation);
    a.player.apply_single(Update {
        levels: None,
        generation: next.generation,
        seek: next.seek,
        status: Status::Playing,
        seconds: 0,
        duration: 180,
    });
    assert!(!pointer(&mut a, Up(Left), 80, y, 3));
    assert_eq!(a.player.seconds, 0);
}

#[test]
fn paused_stream_drag_commits_once_and_ignores_late_position_updates() {
    use vibes::playback::{Status, Update};
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char(' '));
    let start = a.player.intent();
    assert!(start.paused);
    let old = Update {
        levels: None,
        generation: start.generation,
        seek: start.seek,
        status: Status::Paused,
        seconds: 10,
        duration: 240,
    };
    a.player.apply(old);
    let (x, y) = locate(&a, "•");
    assert!(pointer(&mut a, Down(Left), x, y, 0));
    for (ms, col) in [(1, 50), (2, 107), (3, 88)] {
        assert!(pointer(&mut a, Drag(Left), col, y, ms));
        assert_eq!(locate(&a, "•"), (col, y));
        assert_eq!(a.player.intent().seek, start.seek);
        assert_eq!(a.player.seconds, 10);
    }
    assert!(pointer(&mut a, Up(Left), 88, y, 4));
    let target = a.player.intent();
    assert_eq!((target.seek, target.seconds), (start.seek + 1, 192));
    a.player.apply(old);
    assert_eq!(a.player.intent(), target);
    assert!(target.paused);
    assert_eq!(locate(&a, "•"), (88, y));
}

#[test]
fn keyboard_hints_marks_and_metadata_are_inert() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = left(w, h);
        enable_range(&mut a);
        type_text(&mut a, "5sVV");
        let before = a.view().clone();
        let mut labels = vec![
            "vibes",
            "⌃N append",
            "WASD nav",
            "↵ select",
            "help",
            "quit",
            "1 marked",
            if w == 80 {
                "Window Seat · North Ferry"
            } else {
                "Window Seat  ·  North Ferry"
            },
            "01:18",
            "× 06",
        ];
        if a.wide() {
            labels.push("ARTIST");
        }
        for label in labels {
            let (x, y) = locate(&a, label);
            for kind in [Down(Left), Down(Right), ScrollUp, Drag(Left), Moved] {
                assert!(!pointer(&mut a, kind, x, y, 0), "{label} {kind:?}");
            }
        }
        for x in 0..w {
            assert!(!pointer(&mut a, Down(Left), x, h - 2, 0));
            assert!(!pointer(&mut a, Down(Left), x, h - 1, 0));
        }
        assert_eq!(a.view(), &before);
        assert!(a.layer.is_none() && !a.quit);
        assert_eq!((a.player.volume(), a.player.seconds), (80, 78));
        assert_eq!(a.focus, Pane::List);
        type_text(&mut a, "?");
        let (x, y) = locate(&a, "⌃N");
        assert!(!pointer(&mut a, Down(Left), x, y, 0));
        assert!(matches!(a.layer, Some(Layer::Help(_))));
        press(&mut a, KeyCode::Esc);
        add_selection(&mut a);
        assert!(matches!(a.layer, Some(Layer::Playlists(0))));
        assert!(!pointer(&mut a, Down(Left), 8, h - 3, 0));
        assert!(!pointer(&mut a, Down(Left), 2, 0, 0));
        click(&mut a, "[×]");
        assert!(!a.player.paused && a.layer.is_none());
    }
}

#[test]
fn header_uses_one_text_color_for_the_whole_name() {
    for (w, h) in [(120, 35), (80, 24), (60, 15)] {
        let a = left(w, h);
        let buf = screen(&a);
        let (x, y) = locate(&a, "vibes");
        assert_eq!((x, y), if w >= 80 { (2, 1) } else { (1, 0) });
        let text_color = buf[locate(&a, "Browse")].fg;
        for col in x..x + 5 {
            assert_eq!(buf[(col, y)].fg, text_color);
        }
    }
}

#[test]
fn volume_meter_preserves_block_colors_and_shape_at_every_step() {
    let mut a = left(80, 24);
    let (x, y) = locate(&a, "▮▮▮▮▮▮▮▮▮▮");
    let initial = screen(&a);
    let active = initial[(x, y)].fg;
    let dim = initial[(x + 9, y)].fg;
    assert_ne!(active, dim);
    a.player.set_volume(0);
    for step in 0..=30_u16 {
        let color = screen(&a);
        let mut mono = Buffer::empty(color.area);
        ui::render(&mut mono, &a, true);
        for i in 0..10 {
            let at = (x + i, y);
            let fill = step.saturating_sub(i * 3).min(3);
            let symbol = ["▮", "·", "▪", "▮"][usize::from(fill)];
            assert_eq!(color[at].symbol(), symbol);
            assert_eq!(color[at].fg, if fill == 0 { dim } else { active });
            assert_eq!(mono[at].symbol(), if fill == 0 { "▯" } else { symbol });
        }
        a.player.adjust_volume(1);
    }
    type_text(&mut a, "m");
    assert_eq!(locate(&a, "MUTED 100%"), (x + 5, y));
}

#[test]
fn volume_wheel_respects_mute_limits_and_focus() {
    for (w, h) in [(120, 35), (80, 24), (60, 15)] {
        let mut a = left(w, h);
        let (x, y) = locate(
            &a,
            if w >= 80 {
                "▮▮▮▮▮▮▮▮▮▮"
            } else {
                "VOL 80%"
            },
        );
        let before = a.view().clone();
        for kind in [Down(Left), Down(Right), Drag(Left), ScrollLeft, ScrollRight] {
            assert!(!pointer(&mut a, kind, x, y, 0));
        }
        assert!(pointer(&mut a, ScrollUp, x, y, 0));
        assert_eq!(a.player.volume(), 83);
        if w >= 80 {
            assert_eq!(locate(&a, "▮▮▮▮▮▮▮▮·▮"), (x, y));
        }
        // One notch can arrive as several reports, including over the percentage.
        for ms in [0, 1, 5, 19] {
            assert!(!pointer(&mut a, ScrollUp, x + 6, y, ms));
            assert_eq!(a.player.volume_step(), 25);
        }
        assert!(pointer(&mut a, ScrollUp, x, y, 20));
        assert_eq!(a.player.volume(), 87);
        if w >= 80 {
            assert_eq!(locate(&a, "▮▮▮▮▮▮▮▮▪▮"), (x, y));
        }
        assert!(pointer(&mut a, ScrollDown, x, y, 21));
        assert_eq!(a.player.volume(), 83);
        assert!(pointer(&mut a, ScrollDown, x + 6, y, 41));
        assert_eq!(a.player.volume(), 80);
        type_text(&mut a, "m");
        a.player.set_volume(97);
        assert!(pointer(&mut a, ScrollUp, x, y, 60));
        if w >= 80 {
            assert_eq!(locate(&a, "MUTED 100%"), (x + 5, y));
        } else {
            assert_eq!(locate(&a, "MUTED 100%"), (x, y));
        }
        a.player.set_volume(3);
        assert!(pointer(&mut a, ScrollDown, x, y, 80));
        assert_eq!(a.player.volume(), 0);
        assert!(a.player.muted);
        assert_eq!(a.view(), &before);
        assert_eq!(a.focus, Pane::List);

        add_selection(&mut a);
        assert!(!pointer(&mut a, ScrollUp, x, y, 0));
        press(&mut a, KeyCode::Esc);
        a.config.ui.mouse = false;
        assert!(!pointer(&mut a, ScrollUp, x, y, 0));
        assert_eq!(a.player.volume(), 0);
    }
    let mut a = left(59, 15);
    assert!(!pointer(&mut a, ScrollUp, 47, 12, 0));
    assert!(pointer(&mut a, ScrollUp, 48, 12, 0));
    assert_eq!(a.player.volume(), 83);
}

#[test]
fn separate_playbar_keeps_its_gaps_corners_and_volume_alignment() {
    for (w, h, rows) in [(80, 24, 9), (120, 35, 18)] {
        let mut a = left(w, h);
        a.config.ui.theme = Theme::Rose;
        a.config.ui.nerd_font = true;
        for padded in [true, false] {
            a.config.ui.padding = padded;
            let pad = u16::from(padded);
            let top = h - pad - 7;
            let right = w - pad - 1;
            let buf = screen(&a);
            assert_eq!(a.page(), rows + if padded { 0 } else { 2 });
            let outer = buf[(0, 0)].bg;
            let fill = buf[(5, top + 2)].bg;
            assert_ne!(outer, fill);
            for (x, y, glyph) in [
                (pad, top, "╭"),
                (right, top, "╮"),
                (pad, top + 4, "╰"),
                (right, top + 4, "╯"),
            ] {
                assert_eq!(buf[(x, y)].symbol(), glyph);
                assert_eq!(buf[(x, y)].bg, outer);
            }
            for x in pad + 1..right {
                for y in [top - 1, top + 2, top + 5] {
                    assert_eq!(buf[(x, y)].symbol(), " ");
                }
                for y in [top, top + 4] {
                    assert_ne!(buf[(x, y)].bg, outer);
                    assert_ne!(buf[(x, y)].bg, fill);
                    assert_eq!(buf[(x, y)].bg, buf[(pad, top + 1)].bg);
                }
                for y in top + 1..top + 4 {
                    assert_eq!(buf[(x, y)].bg, fill);
                }
            }
            assert_eq!(locate(&a, "01:18"), (pad + 4, top + 1));
            assert_eq!(locate(&a, "󰒮"), (pad + 4, top + 3));
            assert_eq!(locate(&a, "−03:00"), (right - 9, top + 1));
            let end = (right - 12, top + 3);
            assert_eq!(locate(&a, "󰑖"), (end.0 + 4, end.1));
            assert_eq!(locate(&a, "󰒝"), (end.0 + 7, end.1));
            for volume in [0, 100, 80] {
                a.player.set_volume(volume);
                assert_eq!(locate(&a, "%"), end);
            }
            type_text(&mut a, "?");
            let help = screen(&a);
            for y in top..=top + 4 {
                for x in pad..=right {
                    assert_eq!(buf[(x, y)], help[(x, y)]);
                }
            }
            press(&mut a, KeyCode::Esc);
        }
    }
}

#[test]
fn compact_player_keeps_title_and_time_when_comments_resize() {
    use vibes::playback::{Status, Update};
    let mut a = App::music(Config::default(), true);
    a.resize(66, 41);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    a.play_music(11);
    a.refresh_side();
    click(&mut a, "Comments");
    a.display_comments(
        Some(11),
        vec![Comment {
            author: "@reader".into(),
            text: "A quiet song for a winter evening.".into(),
            replies: 3,
        }],
        "",
    );
    let before = a.player.intent();
    for (w, h) in [(66, 41), (52, 41), (64, 23), (64, 24), (64, 23)] {
        a.resize(w, h);
        let (x, y) = locate(&a, "Loading");
        assert_eq!(locate(&a, "風と波").1, y, "{w}×{h}");
        assert_eq!(locate(&a, "[+]").1, y);
        assert!(x < locate(&a, "風と波").0);
        assert!(locate(&a, "@reader").1 < y);
        assert_eq!(a.focus, Pane::Comments);
        assert_eq!(a.player.intent(), before);
        locate(&a, "--:--");
        if h >= 24 {
            let buf = screen(&a);
            let edge = u16::from(w >= 60);
            let top = y - if w >= 60 { 3 } else { 2 };
            for (col, first, last) in [(edge, "╭", "╰"), (w - edge - 1, "╮", "╯")] {
                for (row, glyph) in [(top, first), (y + 1, last)] {
                    assert_eq!(buf[(col, row)].symbol(), glyph);
                    assert_eq!(buf[(col, row)].bg, buf[(0, 0)].bg);
                }
            }
        }
    }
    for (seconds, duration, time) in [
        (6001, 7200, "100:01 / 120:00"),
        (60001, 72000, "1000:01/1200:00"),
    ] {
        a.player.apply(Update {
            levels: None,
            generation: before.generation,
            seek: before.seek,
            status: Status::Playing,
            seconds,
            duration,
        });
        let (_, y) = locate(&a, time);
        assert_eq!(locate(&a, "風と波").1, y);
        assert_eq!(locate(&a, "VOL 80%").1, y);
    }
}

#[test]
fn short_player_preserves_the_title_when_paused() {
    use vibes::playback::Status;
    let mut a = App::music(Config::default(), true);
    a.show_music(signed_page(true));
    a.play_music(12);
    for (w, h) in [(40, 24), (52, 41), (64, 23), (64, 24)] {
        a.resize(w, h);
        a.player.paused = false;
        a.player.status = Status::Playing;
        let title = locate(&a, "Winter sun");
        assert_eq!(title.1, locate(&a, "⏸").1, "{w}×{h}");
        a.player.paused = true;
        a.player.status = Status::Paused;
        assert_eq!(locate(&a, "Winter sun"), title);
    }
}

#[test]
fn missing_channel_and_long_unicode_titles_leave_the_meter_clear() {
    use vibes::playback::Status;
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    let mut page = signed_page(true);
    let row = &mut std::sync::Arc::make_mut(&mut page).rows[1];
    row.title = "波と風".repeat(12);
    row.channel = None;
    a.show_music(page);
    a.play_music(12);
    a.player.status = Status::Playing;
    let (x, y) = (20, 19);
    let buf = screen(&a);
    assert_eq!(buf[(x, y)].symbol(), "波");
    assert_eq!(buf[(x + 2, y)].symbol(), "と");
    assert_eq!(buf[(x + 4, y)].symbol(), "風");
    assert_eq!(buf[(45, y)].symbol(), "…");
    assert_eq!(locate(&a, "[+]"), (48, y));
    assert!((x..52).all(|col| buf[(col, y)].symbol() != "·"));
    assert_eq!(buf[(52, y)].symbol(), "▮");
    assert_eq!(locate(&a, "--:--").1, y - 2);
}

#[test]
fn play_pause_follows_navigation_across_panes_and_uses_the_configured_key() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(signed_page(false));
    for keys in ["", "a", "dd", "z"] {
        type_text(&mut a, keys);
        locate(&a, "WASD nav   ␣ play/pause");
    }
    a.reconfigure(Config::parse("schema_version=1\n[keys]\npause='F7'"));
    type_text(&mut a, "a");
    locate(&a, "WASD nav   F7 play/pause");

    for plain in [false, true] {
        let mut demo = left(40, 10);
        demo.config.ui.plain = plain;
        let key = if plain { "Space" } else { "␣" };
        locate(&demo, &format!("WASD nav   {key} play/pause"));
        locate(&demo, "quit");
    }
    let mut browser = App::music(Config::default(), false);
    browser.resize(120, 35);
    browser.show_music(signed_page(true));
    let text: String = screen(&browser)
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(!text.contains("play/pause"));
}

#[test]
fn selection_hint_stays_the_same_for_playlists_songs_browse_and_queue() {
    let mut music = App::music(Config::default(), true);
    music.resize(80, 24);
    music.show_music(signed_page(false));
    let hints = "WASD nav   ␣ play/pause   ↵ select";
    locate(&music, hints);
    music.show_music(signed_page(true));
    locate(&music, hints);
    music.play_music(11);
    for mut app in [
        music,
        left(80, 24),
        App::local(vec!["first".into()], true, false),
    ] {
        app.resize(80, 24);
        for keys in ["", "a", "dz"] {
            type_text(&mut app, keys);
            locate(&app, hints);
        }
        app.reconfigure(Config::parse("schema_version=1\n[keys]\nopen='F8'"));
        type_text(&mut app, "a");
        locate(&app, "WASD nav   ␣ play/pause   F8 select");
    }
}

#[test]
fn signed_in_song_shortcuts_survive_resizing_without_a_playlist_hint() {
    use vibes::app::music::MusicRequest;
    for direct in [true, false] {
        let mut a = App::music(Config::default(), direct);
        a.show_music(signed_page(false));
        a.show_music(signed_page(true));
        let prefix = if direct {
            "WASD nav   ␣ play/pause   ↵ select"
        } else {
            "WASD nav   ↵ select"
        };
        let mut wide = None;
        for (w, h) in [(160, 50), (160, 20), (80, 24), (60, 15), (160, 35)] {
            a.resize(w, h);
            let (_, y) = locate(&a, prefix);
            let buf = screen(&a);
            let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
            assert!(!row.contains("G P") && !row.contains("playlists"), "{row}");
            if w == 160 {
                let hints = row.split_whitespace().collect::<Vec<_>>().join(" ");
                assert_eq!(wide.get_or_insert_with(|| hints.clone()), &hints);
            }
        }
        click(&mut a, "Playlists");
        assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
    }
}

#[test]
fn delayed_shortcut_hints_omit_playlists_but_the_binding_still_works() {
    use vibes::app::music::MusicRequest;
    let mut music = App::music(Config::default(), true);
    music.show_music(signed_page(true));
    for mut app in [music, left(160, 35)] {
        app.resize(160, 35);
        app.reconfigure(Config::parse(
            "schema_version=1\n[keys]\nplaylists='g p'\nrelated='g e'",
        ));
        type_text(&mut app, "g");
        assert!(app.on_time(350));
        let (_, y) = locate(&app, "E Related");
        let buf = screen(&app);
        let row: String = (0..app.width).map(|x| buf[(x, y)].symbol()).collect();
        assert!(!row.contains("Playlists"), "{row}");
        type_text(&mut app, "p");
        if app.music_page().is_some() {
            assert_eq!(app.take_music_request(), Some(MusicRequest::LoadPlaylists));
        } else {
            assert_eq!(app.view().route(), &Route::Playlists);
        }
    }
}

#[test]
fn clicks_change_player_content_without_duplicating_controls_or_resetting_playback() {
    use vibes::app::music::MusicRequest;
    let mut a = App::music(Config::default(), true);
    a.resize(160, 40);
    a.show_music(signed_page(true));
    a.play_music(12);
    a.player.status = vibes::playback::Status::Playing;
    a.set_browse_groups(&["Explore"]);
    let header = locate(&a, "Playlists  Search  YOUTUBE");
    let track = locate(&a, "Winter sun  ·  Sundown");
    let tabs = locate(&a, "Lyrics | Comments | Related | Queue");
    let check = |a: &App| {
        let text: String = screen(a).content.iter().map(|c| c.symbol()).collect();
        for label in [
            "Playlists  Search  YOUTUBE",
            "Explore",
            "Lyrics | Comments | Related | Queue",
            "Winter sun  ·  Sundown",
            "WASD nav   ␣ play/pause   ↵ select",
        ] {
            assert_eq!(text.matches(label).count(), 1, "{label}");
        }
        assert_eq!(locate(a, "Playlists  Search  YOUTUBE"), header);
        assert_eq!(locate(a, "Winter sun  ·  Sundown"), track);
        assert_eq!(locate(a, "Lyrics | Comments | Related | Queue"), tabs);
        assert_eq!(a.player.playing().track.get(), 12);
    };
    check(&a);
    click(&mut a, "Explore");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Sections { group: 0 })
    );
    a.show_sections(0, vec!["Fresh albums".into()]);
    check(&a);
    click(&mut a, "Fresh albums");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Shelf { group: 0, index: 0 })
    );
    let mut shelf = signed_page(true);
    let page = std::sync::Arc::make_mut(&mut shelf);
    page.key = Some(2);
    page.title = "Fresh selections".into();
    page.rows[0].title = "New arrival".into();
    for (id, row) in (21..).zip(&mut page.rows) {
        row.item = Item::Track(id);
    }
    a.show_music(shelf);
    locate(&a, "New arrival");
    check(&a);
    click(&mut a, "Queue");
    assert_eq!(a.focus, Pane::Queue);
    check(&a);
    click(&mut a, "Playlists  Search");
    assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
    a.show_music(signed_page(false));
    locate(&a, "Late evening walk");
    check(&a);
}

#[test]
fn pausing_keeps_the_playbar_title_in_place() {
    use vibes::playback::Status;

    for (w, h) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        a.show_music(signed_page(true));
        a.play_music(12);
        for (plain, nerd) in [(false, false), (false, true), (true, false)] {
            a.config.ui.plain = plain;
            a.config.ui.nerd_font = nerd;
            a.player.status = Status::Playing;
            a.player.paused = false;
            let (pause, play) = if plain {
                ("I", ">")
            } else if nerd {
                ("󰏤", "󰐊")
            } else {
                ("⏸", "▶")
            };
            let toggle = (if w == 120 { 12 } else { 11 }, h - 5);
            let label = if plain {
                "Winter sun  /  Sundown"
            } else {
                "Winter sun  ·  Sundown"
            };
            let title = locate(&a, label);
            // At 80 columns the title shifts left to clear [+] and volume.
            assert_eq!(title, (if w == 80 { 24 } else { (w - 22) / 2 }, h - 5));
            let filter = locate(&a, "filter");
            let before = screen(&a);
            let key = if plain {
                "Space"
            } else if nerd {
                "\u{f1050}"
            } else {
                "␣"
            };
            locate(&a, &format!("WASD nav   {key} play/pause"));
            let footer: String = (0..w).map(|x| before[(x, h - 2)].symbol()).collect();
            assert!(!footer.contains("details"));
            assert_eq!(before[toggle].symbol(), pause);
            a.player.status = Status::Paused;
            a.player.paused = true;
            locate(&a, &format!("WASD nav   {key} play/pause"));
            assert_eq!(locate(&a, label), title);
            assert_eq!(locate(&a, "filter"), filter);
            let after = screen(&a);
            assert_eq!(after[toggle].symbol(), play);
            for pos in before.area.positions().filter(|pos| pos.y >= h - 8) {
                if pos.y != toggle.1 || pos.x.abs_diff(toggle.0) > 2 {
                    assert_eq!(before[pos], after[pos], "{pos:?}");
                }
            }
        }
    }
}

#[test]
fn rose_transport_keeps_plain_controls_and_unboxed_click_targets() {
    for (w, h) in [(40, 10), (59, 15), (60, 15), (80, 24), (120, 35)] {
        let mut a = left(w, h);
        a.reconfigure(Config::parse(
            "schema_version=1\n[ui]\ntheme='rose'\nnerd_font=true",
        ));
        let (prev, pause, play, next) = if w >= 80 {
            ("󰒮", "󰏤", "󰐊", "󰒭")
        } else {
            ("", "", "", "")
        };
        let (x, y) = locate(&a, pause);
        let (spacing, pad) = if w < 60 {
            (4, 1)
        } else if w == 80 {
            (6, 2)
        } else {
            (7, 2)
        };
        assert_eq!(locate(&a, prev), (x - spacing, y));
        assert_eq!(locate(&a, next), (x + spacing, y));
        for (glyph, color, edge) in [
            (pause, Color::Rgb(222, 117, 104), x - pad),
            (play, Color::Rgb(163, 184, 152), x + pad),
        ] {
            let buf = screen(&a);
            assert_eq!(buf[(x, y)].symbol(), glyph);
            assert_eq!(buf[(x, y)].fg, color);
            assert_eq!(
                buf[(x, y)]
                    .modifier
                    .contains(ratatui::style::Modifier::BOLD),
                w >= 80
            );
            for col in x - pad..=x + pad {
                let fill = if w >= 80 {
                    Color::Rgb(48, 32, 32)
                } else {
                    Color::Rgb(78, 48, 48)
                };
                assert_eq!(buf[(col, y)].bg, fill);
            }
            assert!(pointer(&mut a, Down(Left), edge, y, 0));
            assert!(!pointer(&mut a, Up(Left), edge, y, 0));
            assert!(!pointer(&mut a, Moved, 0, 0, 0)); // Check the resting palette next.
        }
        assert!(!a.player.paused);
        click(&mut a, next);
        assert_eq!(a.player.current(), 1);
        click(&mut a, prev);
        assert_eq!(a.player.current(), 0);
        let mut mono = screen(&a);
        ui::render(&mut mono, &a, true);
        assert_eq!(mono[(x, y)].symbol(), pause);
        assert_eq!(mono[(x, y)].fg, Color::Reset);
        assert_eq!(mono[(x, y)].bg, Color::Reset);
        a.config.ui.plain = true;
        click(&mut a, "II ");
        assert!(a.player.paused);
        let gap = " ".repeat(usize::from(if w < 80 { 3u16 } else { spacing - 1 }));
        locate(&a, &format!(" <{gap}>{gap}> "));
    }
}

fn click_pin(a: &mut App, x: u16, y: u16) {
    // Dividers defer the click until release to distinguish a drag.
    let down = pointer(a, Down(Left), x, y, 0);
    let up = pointer(a, Up(Left), x, y, 1);
    assert_ne!(down, up);
}

fn toggle_info(a: &mut App) {
    let buf = screen(a);
    let (x, y) = (2..a.height - 2)
        .find_map(|y| {
            (a.width / 3..a.width)
                .rev()
                .find(|&x| matches!(buf[(x, y)].symbol(), "<" | ">"))
                .map(|x| (x, y))
        })
        .expect("Info handle");
    click_pin(a, x, y);
}

#[test]
fn collapsed_panes_follow_focus_in_both_directions_even_in_compact_layouts() {
    for mut a in [
        App::default(),
        App::music(Config::default(), false),
        App::music(Config::default(), true),
    ] {
        a.pins.browse = false;
        a.pins.info = false;
        let pins = a.pins;
        for (w, h) in [
            (40, 10),
            (60, 15),
            (80, 24),
            (100, 24),
            (100, 30),
            (120, 35),
        ] {
            a.resize(w, h);
            for (key, pane) in [
                ("a", Pane::Browse),
                ("a", Pane::Browse),
                ("d", Pane::List),
                ("d", Pane::Lyrics),
                ("d", Pane::Lyrics),
                ("a", Pane::List),
            ] {
                type_text(&mut a, key);
                assert_eq!(a.focus, pane, "{key} at {w}x{h}");
                assert_eq!(a.browse_visible(), pane == Pane::Browse);
                assert_eq!(a.visible_context(), (pane == Pane::Lyrics).then_some(pane));
                assert_eq!(a.pins, pins);
                screen(&a);
            }
        }
        a.reconfigure(Config::parse(
            "schema_version=1\n[keys]\nprev_focus='F7'\nfocus='F8'",
        ));
        type_text(&mut a, "ad");
        assert_eq!(a.focus, Pane::List);
        press(&mut a, KeyCode::F(7));
        press(&mut a, KeyCode::F(7));
        assert_eq!(a.focus, Pane::Browse);
        press(&mut a, KeyCode::Esc);
        assert!(!a.browse_visible());
        press(&mut a, KeyCode::F(8));
        press(&mut a, KeyCode::F(8));
        assert_eq!(a.visible_context(), Some(Pane::Lyrics));
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.visible_context(), None);
    }
}

#[test]
fn outward_steps_keep_pinned_selections_and_the_info_return_pane() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.set_browse_groups(&["Home", "Explore", "Charts"]);
    a.show_music(signed_page(true));
    a.play_music(11);
    assert!(a.pins.browse && a.pins.info);
    let pins = a.pins;
    type_text(&mut a, "as");
    let browse = screen(&a);
    type_text(&mut a, "aa");
    press(&mut a, KeyCode::BackTab);
    assert_eq!(a.focus, Pane::Browse);
    assert_eq!(screen(&a), browse);

    // Queue opened from Browse. Pressing right at the edge must preserve Esc's destination.
    type_text(&mut a, "zs");
    let queue = screen(&a);
    type_text(&mut a, "dd");
    press(&mut a, KeyCode::Tab);
    assert_eq!((a.focus, a.queue_cursor), (Pane::Queue, 1));
    assert_eq!(screen(&a), queue);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.focus, Pane::Browse);
    type_text(&mut a, "d");
    assert_eq!(a.focus, Pane::List);
    type_text(&mut a, "d");
    assert_eq!((a.focus, a.queue_cursor), (Pane::Queue, 1));
    type_text(&mut a, "a");
    assert_eq!(a.focus, Pane::List);
    assert_eq!(a.pins, pins);
    assert!(a.take_music_request().is_none());
}

#[test]
fn arrows_pin_temporary_panes_independently_and_preserve_the_queue() {
    fn arrow(a: &mut App, browse: bool, expected: &str) {
        let mut buf = screen(a);
        let panels = ui::render_into(&mut buf, a, false, &mut Default::default());
        let x = if browse {
            panels.browse.map_or(1, |s| s.rect.right() - 1)
        } else {
            panels.info.map_or(a.width - 2, |s| s.rect.x)
        };
        let y = (a.height - 7) / 2;
        assert_eq!(buf[(x, y)].symbol(), expected);
        click_pin(a, x, y);
    }

    let mut a = App::music(Config::default(), true);
    a.config.ui.theme = Theme::Rose;
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.play_music(11);
    let playing = a.player.playing();
    arrow(&mut a, true, "<");
    arrow(&mut a, false, ">");
    assert!(!a.browse_visible() && a.visible_context().is_none());
    type_text(&mut a, "a");
    assert!(a.browse_visible());
    click(&mut a, "Winter sun");
    assert_eq!(a.focus, Pane::List);
    assert!(!a.browse_visible());
    type_text(&mut a, "d");
    assert_eq!(a.lyrics_target(), Some(11));
    assert!(
        screen(&a)[locate(&a, "Lyrics")]
            .modifier
            .contains(ratatui::style::Modifier::UNDERLINED)
    );
    click_queue_tab(&mut a);
    type_text(&mut a, "sa");
    assert_eq!(a.visible_context(), None);
    type_text(&mut a, "d");
    assert_eq!((a.focus, a.queue_cursor), (Pane::Queue, 1));
    arrow(&mut a, false, "<");
    type_text(&mut a, "aa");
    assert_eq!(a.visible_context(), Some(Pane::Queue));
    arrow(&mut a, true, ">");
    type_text(&mut a, "d");
    assert_eq!(a.focus, Pane::List);
    assert!(a.browse_visible() && a.pins.browse && a.pins.info);
    a.resize(60, 15);
    assert!(!a.browse_visible() && a.visible_context() == Some(Pane::Queue));
    assert_eq!(a.focus, Pane::List);
    type_text(&mut a, "d");
    assert_eq!(
        (a.visible_context(), a.queue_cursor),
        (Some(Pane::Queue), 1)
    );
    press(&mut a, KeyCode::Esc);
    a.resize(120, 35);
    assert!(a.browse_visible() && a.visible_context().is_some());
    arrow(&mut a, true, "<");
    assert!(!a.browse_visible() && a.visible_context().is_some());
    arrow(&mut a, true, ">");
    arrow(&mut a, false, ">");
    assert!(a.browse_visible() && a.visible_context().is_none());
    type_text(&mut a, "az");
    arrow(&mut a, true, "<");
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.focus, Pane::List);
    assert!(!a.browse_visible());
    assert_eq!(a.player.playing(), playing);
    assert!(a.take_music_request().is_none());
}

fn click_queue_tab(a: &mut App) {
    let (left, row) = locate(a, "Related");
    let buf = screen(a);
    let x = (left..a.width)
        .find(|&x| buf[(x, row)].symbol() == "Q")
        .expect("Queue tab");
    assert!(pointer(a, Down(Left), x, row, 0));
}

#[test]
fn info_has_consistent_tabs_and_rounded_edges_across_split_and_stacked_widths() {
    for w in [40, 79, 80, 90, 99, 100, 110, 117, 119, 120, 160] {
        let mut a = App::music(Config::default(), true);
        a.config.ui.theme = Theme::Rose;
        a.resize(w, 30);
        a.show_music(signed_page(true));
        a.play_music(11);
        let (_, tabs) = locate(&a, "Lyrics | Comments | Related | Queue");
        let panels = |a: &App| {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, a.height));
            ui::render_into(&mut buf, a, false, &mut Default::default())
        };
        let initial = panels(&a);
        let info = initial.info.unwrap();
        let player = initial.player.unwrap();
        assert_eq!(info.rect.right(), player.rect.right());
        assert_eq!(info.has_handle, a.split());
        if !a.split() {
            assert_eq!(info.rect.top(), tabs);
            assert_eq!(info.rect.left(), player.rect.left());
        }
        click_queue_tab(&mut a);
        assert_eq!(a.focus, Pane::Queue);
        assert_eq!(panels(&a), initial);
        if a.split() {
            assert_eq!(locate(&a, "2 tracks").1, tabs + 1);
        } else {
            assert!(locate(&a, "TRACKS").1 < tabs);
        }
        let text: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
        assert!(!text.contains("Playback order"));
        toggle_info(&mut a);
        assert!(panels(&a).info.is_none());
    }
}

#[test]
fn queue_shares_info_tabs_collapse_and_restore_without_touching_playback() {
    for (width, height) in [(80, 24), (100, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(width, height);
        a.show_music(signed_page(true));
        a.play_music(11);
        let view = a.view().clone();
        let playing = a.player.playing();
        if !a.split() {
            toggle_info(&mut a);
        }
        click_queue_tab(&mut a);
        assert_eq!(a.focus, Pane::Queue);
        locate(&a, "2 tracks");
        let header = screen(&a);
        let info = &header[locate(&a, "Playlists")];
        assert_eq!(
            info.modifier,
            header[locate(&a, "Playlists  Search")].modifier
        );
        assert!(!info.modifier.contains(ratatui::style::Modifier::UNDERLINED));
        assert_eq!(info.fg, header[locate(&a, "Search  YOUTUBE")].fg);
        click(&mut a, "Comments");
        assert_eq!(a.focus, Pane::Comments);
        click(&mut a, "Lyrics");
        assert_eq!(a.lyrics_target(), Some(11));
        click_queue_tab(&mut a);
        assert_eq!(a.lyrics_target(), None);
        type_text(&mut a, "s");
        toggle_info(&mut a);
        assert_eq!((a.focus, a.visible_context()), (Pane::List, None));
        toggle_info(&mut a);
        assert_eq!(
            (a.visible_context(), a.queue_cursor),
            (Some(Pane::Queue), 1)
        );
        locate(&a, "2 tracks");
        if a.split() {
            let buf = screen(&a);
            let (x, y) = (0..height)
                .find_map(|y| {
                    (width / 3..width)
                        .find(|&x| buf[(x, y)].symbol() == ">")
                        .map(|x| (x, y))
                })
                .unwrap();
            click_pin(&mut a, x, y);
            assert_eq!((a.focus, a.visible_context()), (Pane::List, None));
            assert_eq!(screen(&a)[(width - 2, y)].symbol(), "<");
        } else {
            click(&mut a, "‹ Back");
            assert_eq!(a.focus, Pane::List);
        }
        toggle_info(&mut a);
        if a.split() {
            click_queue_tab(&mut a);
        }
        assert_eq!((a.focus, a.queue_cursor), (Pane::Queue, 1));
        type_text(&mut a, "c");
        assert_eq!(a.queue_cursor, a.player.current());
        type_text(&mut a, "z");
        assert_eq!(a.focus, Pane::List);
        assert!(a.pins.info);
        assert_eq!(a.visible_context(), a.split().then_some(Pane::Queue));
        assert_eq!(a.view(), &view);
        assert_eq!(a.player.playing(), playing);
    }
}

#[test]
fn transport_and_menu_navigation() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = left(w, h);
        click(&mut a, "⏸");
        assert!(a.player.paused);
        click(&mut a, " ▶ ");
        assert!(!a.player.paused);
        click(&mut a, " > ");
        assert_eq!(a.player.current(), 1);
        click(&mut a, " < ");
        assert_eq!(a.player.playing().track.get(), WINDOW);
        let info = if a.split() { "Lyrics" } else { "Info" };
        click(&mut a, info);
        assert_eq!(a.focus, Pane::Lyrics);
        if !a.split() {
            click(&mut a, "‹ Back");
            assert_eq!(a.focus, Pane::List);
            click(&mut a, "Info");
        }
        click_queue_tab(&mut a);
        assert_eq!(a.focus, Pane::Queue);
        let (tab, _) = locate(&a, "Lyrics");
        let x = tab + 3;
        let buf = screen(&a);
        let row = (0..h)
            .find(|&y| buf[(tab, y)].symbol() == "0" && buf[(tab + 1, y)].symbol() == "2")
            .unwrap();
        assert!(pointer(&mut a, Down(Left), x, row, 0));
        assert_eq!(a.queue_cursor, 1);
        assert_eq!(a.player.current(), 0);
        assert!(pointer(&mut a, Down(Left), x, row, 300));
        assert_eq!(a.player.current(), 1);
        press(&mut a, KeyCode::Esc);
        if !a.wide() {
            click(&mut a, "Browse");
        }
        click(&mut a, "Library");
        assert_eq!(*a.view().route(), Route::Library);
        let (x, y) = locate(&a, "Night Lines");
        assert!(pointer(&mut a, ScrollDown, x, y, 400));
        assert_eq!(a.view().cursor, 1);
        assert!(pointer(&mut a, Down(Left), x, y, 500));
        assert!(pointer(&mut a, Down(Left), x, y, 1000));
        assert_eq!(*a.view().route(), Route::Library);
        assert!(pointer(&mut a, Down(Left), x, y, 1200));
        assert!(matches!(*a.view().route(), Route::Collection(_)));
        a.resize(13, 5);
        assert!(!pointer(&mut a, Down(Left), 2, 3, 1250));
    }
}

#[test]
fn playlist_picker_adds_directly_without_changing_the_queue() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = left(w, h);
        click(&mut a, "East Platform");
        click(&mut a, "[+ Playlist]");
        press(&mut a, KeyCode::Esc);
        assert!(a.notice.is_empty());
        click(&mut a, "[+ Playlist]");
        click(&mut a, "Bus rides");
        assert!(a.notice.contains("Added 1 to Bus rides"));
        add_selection(&mut a);
        press(&mut a, KeyCode::Enter);
        assert!(a.notice.contains("Already in Bus rides"));
        if !a.wide() {
            click(&mut a, "Browse");
        }
        // The confirmation notice also contains the playlist name.
        type_text(&mut a, "w");
        click(&mut a, "Bus rides");
        assert_eq!(a.view().rows.len(), 9);
        assert_eq!(a.view().rows.last(), Some(&Item::Track(2)));
        assert_eq!(a.player.queue().len(), 3);
        assert_eq!(a.player.playing().track.get(), WINDOW);
        let mut fresh = App::default();
        fresh.nav.push(Route::Collection(Item::Playlist(0)));
        assert_eq!(fresh.view().rows.len(), 8);
    }
}

#[test]
fn playlist_respects_hidden_marks_and_restores_parent() {
    let mut a = left(80, 24);
    enable_range(&mut a);
    type_text(&mut a, "VsV/east");
    press(&mut a, KeyCode::Enter);
    locate(&a, "1 outside filter");
    a.resize(30, 12);
    click(&mut a, "[matches]");
    click(&mut a, "[all]");
    a.resize(80, 24);
    click(&mut a, "matching only");
    add_selection(&mut a);
    locate(&a, "1 matching only");
    press(&mut a, KeyCode::Enter);
    assert!(a.layer.is_none());
    assert_eq!(a.view().marks.iter().copied().collect::<Vec<_>>(), [1]);
    let original = a.view().clone();
    click(&mut a, "Playlists");
    press(&mut a, KeyCode::Enter);
    assert!(a.view().rows.contains(&Item::Track(2)));
    assert!(!a.view().rows.contains(&Item::Track(1)));
    type_text(&mut a, "v/east");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().selected(), Some(Item::Track(2)));
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.view(), &original);
}

#[test]
fn mixed_input_returns_to_the_filtered_row() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = left(w, h);
        a.nav.push(Route::Search("night".into()));
        press(&mut a, KeyCode::End);
        press(&mut a, KeyCode::Enter);
        type_text(&mut a, "/ferry");
        press(&mut a, KeyCode::Enter);
        for _ in 0..35 {
            assert!(pointer(&mut a, ScrollDown, 30, 8, 0));
        }
        let original = a.view().clone();
        assert_eq!(original.cursor, 35);
        assert!(original.top > 0);
        let y = if a.wide() { 7 } else { 5 } + (original.cursor - original.top) as u16;
        for ms in [100, 300] {
            assert!(pointer(&mut a, Down(Left), 30, y, ms));
        }
        click(&mut a, "Signal Lights");
        enable_range(&mut a);
        type_text(&mut a, "VsV");
        ctrl(&mut a, 'n');
        assert!(a.layer.is_none());
        assert_eq!(a.player.queue().len(), 5);
        let info = if a.split() { "Lyrics" } else { "Info" };
        click(&mut a, info);
        assert_eq!(a.focus, Pane::Lyrics);
        press(&mut a, KeyCode::Esc);
        let (x, y) = locate(&a, "‹ ");
        assert_eq!(y, 1);
        assert!(pointer(&mut a, Down(Left), x, y, 500));
        assert_eq!(a.view(), &original);
        assert_eq!(a.player.playing().track.get(), WINDOW);
    }
}

#[test]
fn help_distinguishes_queue_view_end_and_next_in_every_preset() {
    for preset in ["left", "vim"] {
        let mut a = App::default();
        a.resize(80, 24);
        a.reconfigure(Config::parse(&format!(
            "schema_version=1\n[ui]\nkeymap='{preset}'"
        )));
        assert_eq!(a.config.keys.key(Action::Quit), "Ctrl+C");
        assert_eq!(a.config.keys.key(Action::AddToPlaylist), "Ctrl+A");
        type_text(&mut a, "?");
        let row = locate(&a, "Focus Queue or return").1;
        for (offset, key, label) in [
            (0, "Z", "Focus Queue or return"),
            (1, "⌃Q", "Play next in queue"),
            (2, "⌃N", "Add to end of queue"),
        ] {
            let (x, y) = locate(&a, label);
            assert_eq!(y, row + offset);
            let buf = screen(&a);
            let right = locate(&a, "⌃Q").0 + 2;
            let aliases: String = (x + label.len() as u16..right)
                .map(|col| buf[(col, y)].symbol())
                .collect();
            assert_eq!(aliases.trim().to_ascii_uppercase(), key);
        }
        locate(&a, "Esc close");
        a.resize(40, 15);
        locate(&a, "Play next in queue");
        a.resize(80, 24);
        press(&mut a, KeyCode::Enter);
        let before = a.player.queue().to_vec();
        type_text(&mut a, "z");
        assert_eq!(a.focus, Pane::Queue);
        assert_eq!(a.player.queue(), before);
        type_text(&mut a, "z");
        press(&mut a, KeyCode::Down);
        let Some(Item::Track(first)) = a.view().selected() else {
            panic!()
        };
        ctrl(&mut a, 'n');
        assert!(a.layer.is_none());
        assert_eq!(a.player.queue().last().unwrap().track.get(), first);
        press(&mut a, KeyCode::Down);
        let Some(Item::Track(second)) = a.view().selected() else {
            panic!()
        };
        ctrl(&mut a, 'q');
        assert!(a.layer.is_none());
        assert_eq!(a.player.queue()[a.player.current() + 1].track.get(), second);
        assert_eq!(a.player.queue().last().unwrap().track.get(), first);
        assert_eq!(a.player.queue().len(), before.len() + 2);
    }
}

#[test]
fn editors_use_only_the_active_nonprinting_bindings() {
    let mut a = App::default();
    a.resize(100, 30);
    a.reconfigure(Ok(Config::parse("schema_version=1\n[keys]\nopen='F2'\ncancel='F3'\nerase='F4'\nfirst='F5'\nlast='F6'\ndown='F7'\nup='F8'").unwrap()));
    type_text(&mut a, "5");
    press(&mut a, KeyCode::F(3));
    assert!(!a.prefix.active());
    add_selection(&mut a);
    type_text(&mut a, "/");
    press(&mut a, KeyCode::F(6));
    for old in [KeyCode::Home, KeyCode::Up, KeyCode::Esc, KeyCode::Enter] {
        press(&mut a, old);
        assert!(matches!(a.layer, Some(Layer::Edit(Editor::Destination, _, n)) if n > 0));
    }
    press(&mut a, KeyCode::F(5));
    press(&mut a, KeyCode::End);
    press(&mut a, KeyCode::Down);
    assert!(matches!(a.layer, Some(Layer::Edit(_, _, 0))));
    press(&mut a, KeyCode::F(7));
    assert!(matches!(a.layer, Some(Layer::Edit(_, _, 1))));
    press(&mut a, KeyCode::F(8));
    assert!(matches!(a.layer, Some(Layer::Edit(_, _, 0))));
    type_text(&mut a, "ws");
    press(&mut a, KeyCode::Backspace);
    press(&mut a, KeyCode::F(4));
    assert!(matches!(a.layer, Some(Layer::Edit(_, ref text, _)) if text == "w"));
    a.resize(30, 8);
    locate(&a, "F3 cancel");
    press(&mut a, KeyCode::F(3));
    assert!(a.layer.is_none());
    a.resize(100, 30);
    type_text(&mut a, "/night");
    press(&mut a, KeyCode::F(2));
    assert_eq!(a.view().filter, "night");
}

#[test]
fn remaps_work_in_menus_and_leave_editor_text_alone() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = left(w, h);
        let config = Config::parse(
            r#"
schema_version = 1
[ui]
keymap = "left"
[keys]
open = "o"
cancel = "x"
up = "g u"
down = "d"
focus = "Tab"
add_to_playlist = ["Alt+E", "Alt+A"]
seek = "e"
help = "F2"
theme = "Shift+Y"
quit = "r"
"#,
        )
        .unwrap();
        a.reconfigure(Ok(config));
        type_text(&mut a, "d");
        locate(&a, "O select");
        locate(&a, "R quit");
        a.input(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::ALT), 1);
        locate(&a, "X cancel");
        assert!(a.config.keys.aliases(Action::AddSelection).is_empty());
        locate(&a, "O add");
        locate(&a, "G U up");
        type_text(&mut a, "d");
        assert!(matches!(a.layer, Some(Layer::Playlists(1))));
        type_text(&mut a, "guo");
        assert!(a.notice.contains("Added"));
        a.input(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT), 0);
        type_text(&mut a, "xY");
        locate(&a, "O keep   X revert");
        type_text(&mut a, "x");
        press(&mut a, KeyCode::F(2));
        locate(&a, "5D moves");
        type_text(&mut a, "x/oxgurda");
        assert!(
            matches!(a.layer, Some(Layer::Edit(Editor::Filter, ref text, _)) if text == "oxgurda")
        );
        locate(&a, "Esc cancel");
        locate(&a, "↵ apply");
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "ro");
        assert!(a.quit);
    }
}

#[test]
fn live_remap_preserves_focus_and_invalid_edits_keep_the_old_map() {
    let mut a = App::default();
    type_text(&mut a, "s?");
    let view = a.view().clone();
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nhelp='Ctrl+E'\nfilter='g w'\n",
    ));
    locate(&a, "⌃E");
    locate(&a, "G W");
    assert_eq!(&view, a.view());
    press(&mut a, KeyCode::Esc);
    for invalid in [
        "help='w'\nfilter='w'",
        "help='Ctrl+C'",
        "help='Shift+A'",
        "open='Up'",
        "filter='F13'",
        "filter='F+1'",
        "filter='g Esc'",
        "filter='g F3'\ncancel='F3'",
        "filter='g Ctrl+C'",
        "quit='Ctrl+A'",
        "filter=[",
    ] {
        let rejected = Config::parse(&format!("schema_version=1\n[keys]\n{invalid}"));
        assert!(rejected.is_err(), "{invalid}");
        a.reconfigure(rejected);
        assert_eq!(a.config.keys.key(Action::Help), "Ctrl+E");
    }
    type_text(&mut a, "g");
    assert!(a.on_time(351));
    locate(&a, "W Filter focused pane");
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nopen='o'\ncancel='x'",
    ));
    assert!(!a.prefix.active());
    a.nav.push(Route::Search("night".into()));
    press(&mut a, KeyCode::End);
    assert_eq!(a.config.keys.find("Enter"), None);
    a.input(KeyCode::Char('o').into(), 0);
    locate(&a, "X Cancel");
    a.complete(a.pending.clone().unwrap(), Err(()));
    locate(&a, "O to retry, X to dismiss");
    type_text(&mut a, "o");
    press(&mut a, KeyCode::End);
    locate(&a, "O to load");
}

#[test]
fn divider_collapses_and_restores_the_same_pane() {
    for (w, h) in [(100, 28), (120, 35), (160, 50)] {
        for padded in [true, false] {
            let mut a = left(w, h);
            a.config.ui.padding = padded;
            enable_range(&mut a);
            type_text(&mut a, "3sVVds");
            assert_eq!(a.focus, Pane::Lyrics);
            let line = a.lyric.unwrap();
            let view = a.view().clone();
            let y = if h < 30 { (h - 8) / 2 } else { (h - 7) / 2 };
            let buf = screen(&a);
            let x = (w / 2..w)
                .find(|&col| buf[(col, y)].symbol() == ">")
                .unwrap();
            for row in [y - 1, y + 1] {
                assert_eq!(buf[(x, row)].symbol(), "│");
                assert!(!pointer(&mut a, Down(Left), x, row, u64::from(row) * 500));
                assert!(!pointer(&mut a, Up(Left), x, row, u64::from(row) * 500 + 1));
            }
            for kind in [Down(Right), ScrollDown, Drag(Left)] {
                assert!(!pointer(&mut a, kind, x, y, 0));
            }
            click_pin(&mut a, x, y);
            assert_eq!((a.visible_context(), a.focus), (None, Pane::List));
            let edge = w - 1 - u16::from(padded);
            assert_eq!(screen(&a)[(edge, y)].symbol(), "<");
            add_selection(&mut a);
            assert!(!pointer(&mut a, Down(Left), edge, y, 0));
            press(&mut a, KeyCode::Esc);
            assert!(pointer(&mut a, Down(Left), edge, y, 0));
            assert_eq!(a.visible_context(), Some(Pane::Lyrics));
            assert_eq!(a.lyric, Some(line));
            assert_eq!(a.view(), &view);
            assert_eq!(a.player.seconds, 78);
            assert_eq!(screen(&a)[(x, y)].symbol(), ">");

            type_text(&mut a, "zsa");
            assert_eq!(a.focus, Pane::List);
            assert_eq!(a.visible_context(), Some(Pane::Queue));
            click_pin(&mut a, x, y);
            assert_eq!(a.visible_context(), None);
            assert!(pointer(&mut a, Down(Left), edge, y, 0));
            assert_eq!(
                (a.visible_context(), a.queue_cursor),
                (Some(Pane::Queue), 1)
            );
            click_pin(&mut a, x, y);
            type_text(&mut a, "d");
            assert_eq!(a.visible_context(), Some(Pane::Queue));
            a.config.ui.mouse = false;
            assert!(!pointer(&mut a, Down(Left), x, y, 0));
        }
    }
}

#[test]
fn padding_is_inert_and_live_changes_keep_the_selected_row_visible() {
    for (w, h) in [(80, 24), (100, 28), (120, 35)] {
        let mut a = App::default();
        a.resize(w, h);
        let clipped_page = a.page();
        for key in ["", "d", "?", "a"] {
            type_text(&mut a, key);
            let buf = screen(&a);
            for pos in buf.area.positions() {
                if pos.x == 0 || pos.x == w - 1 || pos.y == 0 || pos.y == h - 1 {
                    assert_eq!(buf[pos].symbol(), " ");
                    assert_eq!(buf[pos].bg, buf[(0, 0)].bg);
                }
            }
            assert!(!pointer(&mut a, Down(Left), 0, h / 2, 0));
            assert!(!pointer(&mut a, Down(Left), w - 1, h / 2, 0));
            if !key.is_empty() {
                press(&mut a, KeyCode::Esc);
            }
        }
        a.reconfigure(Config::parse("schema_version=1\n[ui]\npadding=false"));
        assert_eq!(a.page(), clipped_page + 2);
        assert_eq!(locate(&a, "vibes"), (1, 0));
        type_text(&mut a, "G");
        let selected = a.view().selected();
        a.reconfigure(Config::parse("schema_version=1\n[ui]\npadding=true"));
        assert_eq!(a.page(), clipped_page);
        assert_eq!(locate(&a, "vibes"), (2, 1));
        assert_eq!(a.view().selected(), selected);
        assert!(a.view().cursor < a.view().top + a.page());
        click(&mut a, "⏸");
        assert!(a.player.paused);
    }
    for (w, h) in [(59, 24), (80, 23)] {
        let a = left(w, h);
        assert_eq!(locate(&a, "vibes"), (1, 0));
    }
}

#[test]
fn playlist_header_opens_the_filterable_main_list() {
    for (w, h) in [(80, 24), (120, 35)] {
        let mut a = left(w, h);
        let (x, y) = locate(&a, "Playlists  Browse");
        assert!(pointer(&mut a, Down(Left), x, y, 0));
        assert!(a.layer.is_none());
        assert_eq!(a.view().route(), &Route::Playlists);
        let depth = a.nav.parents.len();
        type_text(&mut a, "/RaIn");
        press(&mut a, KeyCode::Enter);
        a.reconfigure(Config::parse("schema_version=1\n[keys]\nplaylists='g p'"));
        type_text(&mut a, "gp");
        assert_eq!(a.view().rows.len(), 1);
        assert_eq!(a.nav.parents.len(), depth);
        press(&mut a, KeyCode::Enter);
        assert!(matches!(
            *a.view().route(),
            Route::Collection(Item::Playlist(2))
        ));
        assert_eq!(a.focus, Pane::List);
        assert!(a.layer.is_none());
        press(&mut a, KeyCode::Esc);
        assert!(a.view().filter.is_empty());
        assert_eq!(a.view().rows.len(), 3);
        assert_eq!(a.view().selected(), Some(Item::Playlist(2)));
        assert_eq!(a.view().top, 0);
    }
}

fn signed_page(entries: bool) -> std::sync::Arc<vibes::app::music::MusicPage> {
    use vibes::app::music::{MusicPage, MusicRow};
    let names = if entries {
        ["風と波", "Winter sun", "Unavailable"]
    } else {
        ["Cafe", "Evening", "Late evening walk"]
    };
    MusicPage {
        key: Some(usize::from(entries)),
        search_folders: Default::default(),
        positions: Default::default(),
        collection: entries.then_some(0),
        mix: None,
        title: if entries { "Evening" } else { "Your playlists" }.into(),
        rows: names
            .iter()
            .enumerate()
            .map(|(i, name)| MusicRow {
                song_key: None,
                item: if entries {
                    Item::Track(i as u16 + 11)
                } else {
                    Item::Playlist(i as u16)
                },
                title: (*name).into(),
                duration: None,
                channel: entries.then(|| "Sundown".into()),
                available: !entries || i != 2,
            })
            .collect(),
    }
    .into()
}

#[test]
fn playback_states_keep_their_words_and_theme_roles() {
    use vibes::playback::Status;
    let mut a = App::local(vec!["track.flac".into()], false, false);
    for (width, height) in [(120, 35), (64, 24), (39, 41)] {
        a.resize(width, height);
        for (status, label, color) in [
            (Status::Loading, "Loading", Color::Blue),
            (Status::Buffering(32), "Buffering 32%", Color::Blue),
            (Status::Recovering, "Recovering", Color::Yellow),
        ] {
            a.player.status = status;
            let (x, y) = locate(&a, label);
            assert_eq!(screen(&a)[(x, y)].fg, color);
            let mut mono = Buffer::empty(Rect::new(0, 0, width, height));
            ui::render(&mut mono, &a, true);
            for (offset, ch) in label.chars().enumerate() {
                let cell = &mono[(x + offset as u16, y)];
                assert_eq!(cell.symbol(), ch.to_string());
                assert_eq!(cell.fg, Color::Reset);
            }
        }
    }
}

#[test]
fn retry_stays_visible_and_bound_through_resize_and_theme_changes() {
    use vibes::playback::Status;
    let config = Config::parse("schema_version=1\n[keys]\npause='F6'").unwrap();
    let mut a = App::music(config, true);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.play_music(11);
    a.player.status = Status::Failed("Audio link denied (403)");
    a.player.seconds = 73;
    a.player.paused = true;
    let before = a.player.intent();
    for (width, height) in [(120, 35), (64, 24), (39, 41), (20, 10), (120, 35)] {
        a.resize(width, height);
        let retry = locate(&a, "F6 retry");
        if width >= 39 {
            let reason = locate(&a, "Audio link denied (403)");
            assert_eq!(screen(&a)[reason].fg, Color::Red);
        }
        let mut mono = Buffer::empty(Rect::new(0, 0, width, height));
        ui::render(&mut mono, &a, true);
        assert_eq!(mono[retry].symbol(), "F");
        assert!(
            mono.content
                .iter()
                .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
        );
        assert_eq!(a.player.intent(), before);
    }
    a.config.ui.theme = Theme::Rose;
    assert_eq!(
        screen(&a)[locate(&a, "Audio link denied")].fg,
        Color::Rgb(222, 117, 104)
    );
    press(&mut a, KeyCode::Char(' '));
    assert_eq!(a.player.intent(), before);
    press(&mut a, KeyCode::F(6));
    let after = a.player.intent();
    assert_eq!(after.entry, before.entry);
    assert_eq!(after.generation, before.generation + 1);
    assert_eq!(after.seconds, 73);
}

#[test]
fn retry_click_uses_the_rendered_target_in_plain_mode() {
    use vibes::playback::Status;
    let mut a = App::local(vec!["missing.flac".into(), "next.ogg".into()], false, false);
    a.config = Config::parse("schema_version=1\n[keys]\npause='y'").unwrap();
    a.config.ui.plain = true;
    for (width, height) in [(40, 24), (20, 10), (120, 35)] {
        a.resize(width, height);
        a.player.status = Status::Failed("File not found. Check path");
        a.player.paused = true;
        a.player.seconds = 13;
        let before = a.player.intent();
        click(&mut a, "Y retry");
        let after = a.player.intent();
        assert_eq!(after.entry, before.entry);
        assert_eq!(after.generation, before.generation + 1);
        assert_eq!(after.seconds, 13);
    }
}

#[test]
fn opening_a_failed_song_retries_from_its_position_only_for_that_entry() {
    use vibes::playback::{Status, Update};
    for queue in [false, true] {
        let mut a = App::music(Config::default(), true);
        a.resize(120, 35);
        a.show_music(signed_page(true));
        a.play_music(11);
        let before = a.player.intent();
        a.player.apply(Update {
            levels: None,
            generation: before.generation,
            seek: before.seek,
            status: Status::Failed("Audio connection lost"),
            seconds: 73,
            duration: 180,
        });
        if queue {
            click_queue_tab(&mut a);
        }
        press(&mut a, KeyCode::Enter);
        let retry = a.player.intent();
        assert_eq!(retry.entry, before.entry);
        assert_eq!(retry.generation, before.generation + 1);
        assert_eq!(retry.seconds, 73);
        assert!(!retry.paused);
        a.player.status = Status::Failed("Audio connection lost");
        type_text(&mut a, "s");
        press(&mut a, KeyCode::Enter);
        assert_ne!(a.player.playing(), before.entry);
        assert_eq!(a.player.seconds, 0);
    }
}

#[test]
fn selected_song_has_one_playback_icon_and_no_extra_cursor_in_color() {
    let mut a = App::music(Config::default(), true);
    a.config.ui.theme = Theme::Rose;
    a.config.ui.nerd_font = true;
    a.resize(119, 41);
    a.show_music(signed_page(true));
    type_text(&mut a, "s");
    a.play_music(12);
    a.player.status = vibes::playback::Status::Playing;
    a.player.paused = false;
    let buf = screen(&a);
    let (x, y) = locate(&a, "");
    assert_eq!(locate(&a, "CHANNEL").1, y - 2);
    assert_eq!(buf[(x, y)].fg, Color::Rgb(163, 184, 152));
    assert_eq!(buf[locate(&a, "YOUTUBE")].fg, Color::Rgb(222, 117, 104));
    assert_eq!(buf[(x - 1, y)].symbol(), " ");
    assert_eq!(buf[(x - 1, y)].bg, buf[(x + 8, y)].bg);
    assert_ne!(buf[(x, y)].bg, buf[(x, y - 1)].bg);
    assert_eq!(buf[(x, y + 1)].symbol(), "!");
    assert_eq!(buf[(x, y + 1)].fg, buf[locate(&a, "N/A")].fg);
    a.player.paused = true;
    assert_eq!(locate(&a, ""), (x, y));
    assert_eq!(screen(&a)[(x, y)].fg, Color::Rgb(222, 117, 104));
    a.config.ui.plain = true;
    assert_eq!(screen(&a)[(x - 1, y)].symbol(), ">");
}

#[test]
fn search_and_destination_picker_keep_the_visible_rounded_panels() {
    let surfaces = |a: &App| {
        let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
        ui::render_into(&mut buf, a, false, &mut Default::default())
    };
    for (width, height) in [(80, 24), (119, 41), (120, 35), (170, 45)] {
        let mut a = App::music(Config::default(), true);
        a.config.ui.theme = Theme::Rose;
        a.resize(width, height);
        a.pins.info = width >= 114;
        a.show_music(signed_page(true));
        a.play_music(12);
        let panels = surfaces(&a);
        assert!(panels.browse.is_some() && panels.player.is_some());
        assert_eq!(panels.info.is_some(), width >= 100);
        assert!(panels.dialog.is_none());
        click(&mut a, "Search");
        a.paste("ocean");
        outlined_search(&a, "⌕ Search ocean_");
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
        let mut hits = Default::default();
        let search = ui::render_into(&mut buf, &a, false, &mut hits);
        assert_eq!(search.browse, panels.browse);
        assert_eq!(search.info, panels.info);
        assert_eq!(search.player, panels.player);
        assert!(search.dialog.is_some());
        let click_cell = |a: &mut App, (column, row)| {
            a.mouse(
                &hits,
                MouseEvent {
                    kind: Down(Left),
                    column,
                    row,
                    modifiers: KeyModifiers::NONE,
                },
                1,
            ) == vibes::app::mouse::MouseEffect::Action
        };
        let info = locate(&a, "Playlists");
        assert_eq!(buf[info].symbol(), "P");
        assert!(!click_cell(&mut a, info));
        let (x, y) = locate(&a, "[×]");
        let close = (x + 1, y);
        assert_eq!(buf[close].symbol(), "×");
        assert!(click_cell(&mut a, close));
        assert!(a.layer.is_none());
        assert_eq!(a.focus, Pane::Browse);
        press(&mut a, KeyCode::Home);
        press(&mut a, KeyCode::Enter);
        assert!(matches!(
            a.layer,
            Some(Layer::Edit(Editor::MusicSearch, ..))
        ));
        a.paste("Seaside");
        assert_eq!(surfaces(&a), search);
        press(&mut a, KeyCode::Esc);
        assert_eq!(surfaces(&a), panels);
        a.show_destinations(signed_page(false));
        let picker = surfaces(&a);
        assert_eq!(picker.browse, panels.browse);
        assert_eq!(picker.info, panels.info);
        assert_eq!(picker.player, panels.player);
        assert!(picker.dialog.is_some());
        press(&mut a, KeyCode::Esc);
        assert_eq!(surfaces(&a), panels);
        if a.split() {
            click_queue_tab(&mut a);
            assert_eq!(a.focus, Pane::Queue);
            assert_eq!(surfaces(&a), panels);
            toggle_info(&mut a);
            let closed = surfaces(&a);
            assert!(closed.info.is_none());
            assert_eq!(closed.browse, panels.browse);
            assert_eq!(closed.player, panels.player);
        }
    }
}

#[test]
fn open_search_preserves_panel_choices_across_layout_thresholds() {
    let widths = [
        1, 19, 20, 29, 30, 39, 40, 60, 79, 80, 99, 100, 111, 112, 119, 120, 160,
    ];
    let heights = [1, 9, 10, 15, 19, 20, 23, 24, 27, 28, 29, 30, 34, 35, 50];
    let sizes = widths
        .into_iter()
        .map(|w| (w, 35))
        .chain(heights.into_iter().map(|h| (120, h)))
        .chain([(60, 15), (1, 1), (80, 24), (100, 30), (119, 41), (160, 50)]);
    for (left, right) in [(true, true), (false, true), (true, false), (false, false)] {
        for direct in [true, false] {
            let mut a = App::music(
                Config::parse("schema_version=1\n[keys]\nmusic_search='F6'").unwrap(),
                direct,
            );
            a.config.ui.theme = Theme::Rose;
            a.resize(120, 35);
            a.show_music(signed_page(true));
            a.pins = vibes::app::SidebarPins {
                browse: left,
                info: right,
            };
            press(&mut a, KeyCode::F(6));
            a.paste("風🎵");
            let mut hits = Default::default();
            let mut minimal = false;
            for padding in [true, false] {
                a.config.ui.padding = padding;
                let sizes = sizes.clone();
                for (w, h) in sizes.clone().chain(sizes.rev()) {
                    a.resize(w, h);
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                    let panels = ui::render_into(&mut buf, &a, false, &mut hits);
                    minimal = w < 60 || minimal && w < 64;
                    if a.small() {
                        assert_eq!(panels, ui::Surfaces::default());
                        continue;
                    }
                    let expanded = direct && !minimal && h >= 24;
                    assert_eq!(
                        panels.browse.is_some(),
                        expanded && left && (w >= 119 || w >= 74 && !right)
                    );
                    assert_eq!(
                        panels.info.is_some(),
                        a.visible_context().is_some() && (expanded || !a.split())
                    );
                    assert_eq!(panels.player.is_some(), expanded || minimal && h >= 16);
                    let dialog = panels.dialog.expect("shortcut opens the popup");
                    if let Some(player) = panels.player {
                        assert!(!dialog.rect.intersects(player.rect));
                    }
                    assert_eq!(dialog.rect.intersection(buf.area), dialog.rect);
                }
            }
            assert!(
                matches!(&a.layer, Some(Layer::Edit(Editor::MusicSearch, text, _)) if text == "風🎵")
            );
            press(&mut a, KeyCode::Esc);
            assert!(a.layer.is_none());
            assert!(a.take_music_request().is_none());
        }
    }
}

#[test]
fn destination_picker_and_sidebars_share_fill_and_border_in_every_theme() {
    let mut a = App::music(Config::default(), true);
    a.show_destinations(signed_page(false));
    for (w, h) in [(119, 41), (80, 24)] {
        a.resize(w, h);
        for theme in Theme::PRESETS {
            a.config.ui.theme = theme;
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let panels = ui::render_into(&mut buf, &a, false, &mut Default::default());
            let sidebar = panels.browse.or(panels.info).unwrap();
            let dialog = panels.dialog.unwrap();
            assert_eq!(dialog.inside, sidebar.inside);
            assert_eq!(dialog.stroke, sidebar.stroke);
            if w >= 100 {
                assert_eq!(panels.info.unwrap().inside, sidebar.inside);
            }
        }
    }
}

#[test]
fn panel_edges_follow_sidebar_visibility_and_honor_text_only_modes() {
    let mut a = App::music(Config::default(), true);
    a.config.ui.theme = Theme::Rose;
    a.resize(119, 41);
    a.show_music(signed_page(true));
    let surfaces = |a: &App, mono| {
        let mut buf = Buffer::empty(Rect::new(0, 0, a.width, a.height));
        ui::render_into(&mut buf, a, mono, &mut Default::default())
    };
    let initial = surfaces(&a, false);
    assert!(initial.player.is_some() && initial.info.is_some() && initial.browse.is_some());
    let browse = initial.browse.expect("browse panel").rect;
    let y = browse.y + (browse.height - 1) / 2;
    let x = browse.right() - 1;
    assert_eq!(screen(&a)[(x, y)].symbol(), "<");
    click_pin(&mut a, x, y);
    assert!(surfaces(&a, false).browse.is_none());
    assert_eq!(screen(&a)[(1, y)].symbol(), ">");
    assert!(pointer(&mut a, Down(Left), 1, y, 0));
    assert_eq!(surfaces(&a, false), initial);
    let x = initial.info.expect("info panel").rect.x;
    assert_eq!(screen(&a)[(x, y)].symbol(), ">");
    click_pin(&mut a, x, y);
    assert!(surfaces(&a, false).info.is_none());
    assert_eq!(surfaces(&a, true), ui::Surfaces::default());
    a.config.ui.theme = Theme::Terminal;
    assert_eq!(surfaces(&a, false), ui::Surfaces::default());
    a.config.ui.theme = Theme::Rose;
    a.config.ui.plain = true;
    assert_eq!(surfaces(&a, false), ui::Surfaces::default());
}

#[test]
fn playlist_preload_follows_only_a_visible_main_list_row() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    assert_eq!(a.highlighted_playlist(), None);
    a.show_music(signed_page(false));
    assert_eq!(a.highlighted_playlist(), Some((0, 0)));
    press(&mut a, KeyCode::Char('s'));
    assert_eq!(a.highlighted_playlist(), Some((0, 1)));
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(a.highlighted_playlist(), None);
    type_text(&mut a, "d/late");
    assert_eq!(a.highlighted_playlist(), None);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.highlighted_playlist(), Some((0, 2)));
    a.resize(10, 5);
    assert_eq!(a.highlighted_playlist(), None);
    a.resize(120, 35);
    type_text(&mut a, "/xyz");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.highlighted_playlist(), None);
    a.show_music(signed_page(true));
    assert_eq!(a.highlighted_playlist(), None);
}

#[test]
fn queue_remove_never_opens_account_access() {
    use vibes::app::music::MusicRequest;
    for (keys, remove) in [
        ("", KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        ("remove='F4'", KeyCode::F(4).into()),
    ] {
        let config =
            Config::parse(&format!("schema_version=1\n[keys]\nrevoke='F8'\n{keys}")).unwrap();
        let mut a = App::music(config, true);
        a.resize(80, 24);
        a.show_music(signed_page(true));
        a.play_music(11);
        a.input(remove, 0);
        assert_eq!(a.take_music_request(), None);
        assert_eq!(a.player.queue().len(), 2);
        type_text(&mut a, "z");
        assert_eq!(a.focus, Pane::Queue);
        a.input(remove, 1);
        assert_eq!(a.take_music_request(), None);
        assert_eq!(a.player.queue().len(), 1);
        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::F(8));
        assert_eq!(a.take_music_request(), Some(MusicRequest::Revoke));
    }
}

#[test]
fn signed_in_sidebar_header_and_remapped_shortcuts_open_one_playlist_index() {
    use vibes::app::music::MusicRequest;
    for (w, h) in [(80, 24), (120, 35)] {
        for direct in [true, false] {
            let config =
                Config::parse("schema_version=1\n[keys]\nlibrary='F3'\nplaylists='F4'\n").unwrap();
            let mut a = App::music(config, direct);
            a.resize(w, h);
            a.show_music(signed_page(false));
            let frame: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
            assert!(!frame.contains("Library"));
            assert!(!frame.contains("Home"));
            assert_eq!(
                frame.matches("Playlists").count(),
                1 + usize::from(a.browse_visible())
            );
            let header = locate(&a, "Playlists  Search  YOUTUBE");
            click(&mut a, "Playlists  Search");
            assert!(a.take_music_request().is_none());
            a.show_music(signed_page(true));
            assert_eq!(locate(&a, "Playlists  Search"), header);
            click(&mut a, "Playlists  Search");
            assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
            a.show_music(signed_page(false));
            assert!(a.layer.is_none());
            assert!(!a.music_page().unwrap().songs());
            press(&mut a, KeyCode::Esc);
            assert!(a.music_page().unwrap().songs());
            click(&mut a, "Playlists  Search");
            assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
            for key in [3, 4] {
                press(&mut a, KeyCode::F(key));
                assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
            }
        }
    }
}

#[test]
fn signed_in_help_groups_all_playlist_bindings_on_one_row() {
    let config =
        Config::parse("schema_version=1\n[keys]\nhome='F2'\nlibrary='F3'\nplaylists='F4'\n")
            .unwrap();
    let mut a = App::music(config, true);
    a.resize(120, 45);
    a.show_music(signed_page(false));
    type_text(&mut a, "?");
    let (_, row) = locate(&a, "F4, F3, F2");
    assert_eq!(locate(&a, "Open Playlists").1, row);
    a.resize(40, 45);
    a.reconfigure(Ok(Config::default()));
    press(&mut a, KeyCode::PageDown);
    type_text(&mut a, "/open playlists");
    locate(&a, "No matches");
    a.reconfigure(Config::parse("schema_version=1\n[keys]\nhome='F2'"));
    assert_eq!(locate(&a, "F2").1, locate(&a, "Open Playlists").1);
}

#[test]
fn double_click_does_not_follow_a_reused_row() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    let page = signed_page(true);
    a.show_music(page.clone());
    let before = a.player.intent();
    let (x, y) = locate(&a, "風と波");
    assert!(pointer(&mut a, Down(Left), x, y, 0));
    pointer(&mut a, Up(Left), x, y, 30);

    let mut updated = (*page).clone();
    updated.rows.remove(0);
    a.refresh_music(&updated.into(), &[]);
    let (x, new_y) = locate(&a, "Winter sun");
    assert_eq!(y, new_y);
    assert!(pointer(&mut a, Down(Left), x, y, 100));
    pointer(&mut a, Up(Left), x, y, 130);
    assert_eq!(a.player.intent(), before);
    assert!(pointer(&mut a, Down(Left), x, y, 200));
    assert_eq!(a.player.intent().entry.track.get(), 12);
}

#[test]
fn double_click_starts_on_second_press_and_keeps_pending_audio() {
    use vibes::playback::Status;
    for (w, h) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        a.show_music(signed_page(true));
        let (x, y) = locate(&a, "Winter sun");
        let before = a.player.intent();
        assert!(pointer(&mut a, Down(Left), x, y, 0));
        pointer(&mut a, Up(Left), x, y, 30);
        pointer(&mut a, Moved, x + 1, y, 40);
        assert_eq!(a.player.intent(), before);
        assert!(pointer(&mut a, Down(Left), x + 1, y, 60));
        let pending = a.player.intent();
        assert_eq!(pending.entry.track.get(), 12);
        assert!(!pending.paused);
        assert_eq!(a.player.status, Status::Loading);
        pointer(&mut a, Up(Left), x + 1, y, 90);
        for (start, status) in [(110, Status::Loading), (350, Status::Buffering(10))] {
            a.player.status = status;
            for ms in [start, start + 80] {
                assert!(pointer(&mut a, Down(Left), x, y, ms));
                pointer(&mut a, Up(Left), x, y, ms + 30);
            }
            assert_eq!(a.player.intent(), pending);
            assert_eq!(a.player.status, status);
        }
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.player.intent(), pending);
        a.player.status = Status::Playing;
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.player.intent().generation, pending.generation + 1);
        a.play_music(11);
        assert_eq!(a.player.playing().track.get(), 11);
        assert!(!a.player.paused);
    }
}

#[test]
fn signed_in_playlists_and_transport_share_the_main_hit_map() {
    use vibes::app::music::MusicRequest;
    for (w, h) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        let initial = screen(&a);
        let header: String = (0..w).map(|x| initial[(x, 1)].symbol()).collect();
        let left = header.find("Playlists").unwrap();
        assert!(left < header.find("Search").unwrap());
        let x = unicode_width::UnicodeWidthStr::width(&header[..left]) as u16;
        assert!(pointer(&mut a, Down(Left), x, 1, 0));
        assert_eq!(a.take_music_request(), Some(MusicRequest::LoadPlaylists));
        a.show_music(signed_page(false));
        type_text(&mut a, "/even");
        press(&mut a, KeyCode::Enter);
        press(&mut a, KeyCode::PageDown);
        assert!(a.take_music_request().is_none());
        click(&mut a, "Evening");
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Entries {
                collection: 0,
                index: 1
            })
        );
        a.show_music(signed_page(true));
        assert!(a.player.queue().is_empty());
        let (x, y) = locate(&a, "Winter sun");
        for ms in [50, 120] {
            assert!(pointer(&mut a, Down(Left), x, y, ms));
        }
        assert_eq!(a.player.playing().track.get(), 12);
        assert_eq!(a.player.queue().len(), 2);
        click(&mut a, "⏸");
        assert!(a.player.paused);
        let (x, y) = locate(&a, "80%");
        assert!(pointer(&mut a, ScrollUp, x, y, 200));
        assert_eq!(a.player.volume(), 83);
        click(&mut a, " < ");
        assert_eq!(a.player.playing().track.get(), 11);
        click(&mut a, " > ");
        assert_eq!(a.player.playing().track.get(), 12);
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn signed_in_transport_follows_explicit_page_selection_until_queue_is_edited() {
    let mut a = App::music(Config::default(), true);
    let first = signed_page(true);
    let mut second = first.clone();
    let page = std::sync::Arc::make_mut(&mut second);
    page.key = Some(2);
    for (i, row) in page.rows.iter_mut().enumerate() {
        row.item = Item::Track(21 + i as u16);
    }
    a.show_music(first.clone());
    a.play_music(12);
    type_text(&mut a, "+m");
    let before = a.player.intent();
    a.show_music(second);
    assert_eq!(a.player.intent(), before);
    a.play_music(21);
    let next = a.player.intent();
    assert!(next.generation > before.generation);
    assert!(next.muted && next.volume.percent() == 83);
    assert_eq!(a.player.queue().len(), 2);
    type_text(&mut a, "E");
    assert_eq!(a.player.playing().track.get(), 22);
    assert!(a.player.append(&[21]));
    a.show_music(first);
    a.play_music(11);
    let tracks: Vec<_> = a.player.queue().iter().map(|e| e.track.get()).collect();
    assert_eq!(tracks, [21, 22, 21, 11]);
    assert_eq!(a.player.playing().track.get(), 11);
}

#[test]
fn backspace_only_edits_text_and_escape_stops_at_the_root() {
    for direct in [true, false] {
        let mut a = App::music(Config::default(), direct);
        a.resize(120, 35);
        a.show_music(signed_page(false));
        let root = a.view().clone();
        assert_eq!(a.config.keys.find("Alt+Right"), None);
        press(&mut a, KeyCode::Backspace);
        assert!(a.notice.is_empty());
        assert_eq!(a.view(), &root);
        a.show_music(signed_page(true));
        let songs = a.view().clone();
        press(&mut a, KeyCode::Backspace);
        assert_eq!(a.view(), &songs);
        type_text(&mut a, "/ab");
        press(&mut a, KeyCode::Backspace);
        assert!(matches!(a.layer, Some(Layer::Edit(_, ref text, _)) if text == "a"));
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.view(), &songs);
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.view(), &root);
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.view(), &root);
        assert!(a.notice.is_empty());
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn breadcrumb_labels_focus_the_song_list_and_restore_the_scrolled_parent() {
    use unicode_width::UnicodeWidthStr;

    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(long_list(false));
    press(&mut a, KeyCode::End);
    let parent = a.view().clone();
    assert_eq!(parent.selected(), Some(Item::Playlist(120)));
    let mut songs = signed_page(true);
    std::sync::Arc::make_mut(&mut songs).title = "Musikhäng #1".into();
    a.show_music(songs);
    a.play_music(11);
    press(&mut a, KeyCode::Down);
    let list = a.view().clone();
    let playing = a.player.intent();
    type_text(&mut a, "z");
    assert_eq!(a.focus, Pane::Queue);

    let trail = "Your playlists / Musikhäng #1";
    let (x, y) = locate(&a, trail);
    let end = x + trail.width() as u16;
    let parent_end = x + "Your playlists".width() as u16;
    assert!(!pointer(&mut a, Down(Left), parent_end + 1, y, 10));
    assert!(!pointer(&mut a, Down(Left), end, y, 20));
    assert_eq!(a.focus, Pane::Queue);
    assert!(pointer(&mut a, Down(Left), end - 1, y, 30));
    assert!(!pointer(&mut a, Up(Left), end - 1, y, 40));
    assert_eq!(a.focus, Pane::List);
    assert_eq!(a.view(), &list);

    assert!(pointer(&mut a, Down(Left), parent_end - 1, y, 50));
    assert_eq!(a.view(), &parent);
    assert_eq!(a.player.intent(), playing);
    assert!(a.take_music_request().is_none());
}

#[test]
fn breadcrumb_targets_follow_visible_labels_and_mouse_settings() {
    let mut a = App::music(Config::default(), true);
    a.config.ui.plain = true;
    a.resize(120, 35);
    a.show_music(signed_page(false));
    a.show_music(signed_page(true));
    let (x, y) = locate(&a, "Your playlists / Evening");
    a.config.ui.mouse = false;
    assert!(!pointer(&mut a, Down(Left), x, y, 10));
    a.config.ui.mouse = true;
    a.resize(64, 24);
    let (x, y) = locate(&a, "< Evening");
    assert!(pointer(&mut a, Down(Left), x + 2, y, 20));
    assert!(!pointer(&mut a, Up(Left), x + 2, y, 30));
    assert_eq!(a.view().heading(), "Evening");
    click(&mut a, "< Evening");
    assert_eq!(a.view().heading(), "Your playlists");
}

#[test]
fn signed_in_parent_and_find_stay_local_and_never_expose_demo_routes() {
    use vibes::app::music::MusicRequest;
    for direct in [true, false] {
        let mut a = App::music(Config::default(), direct);
        a.show_music(signed_page(false));
        type_text(&mut a, "/even");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.view().rows.len(), 2);
        press(&mut a, KeyCode::Down);
        a.show_music(signed_page(true));
        type_text(&mut a, "v/win");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.view().selected(), Some(Item::Track(12)));
        assert_eq!(a.view().filter, "win");
        assert!(a.view().sorted);
        // Signed-in browse actions have their own tests. Navigation must
        // never fall back to a sample album or playlist.
        type_text(&mut a, "gL");
        assert!(a.music_page().is_some() && a.pending.is_none());
        assert!(a.take_music_request().is_none());
        press(&mut a, KeyCode::Enter);
        if direct {
            assert_eq!(a.player.playing().track.get(), 12);
            assert!(a.take_music_request().is_none());
        } else {
            assert_eq!(a.take_music_request(), Some(MusicRequest::External(12)));
            assert!(a.player.queue().is_empty());
        }
        for (w, h) in [
            (1, 1),
            (39, 10),
            (40, 10),
            (41, 19),
            (80, 24),
            (100, 28),
            (120, 35),
        ] {
            a.resize(w, h);
            let buffer = screen(&a);
            let text: String = buffer.content.iter().map(|c| c.symbol()).collect();
            for fixture in ["DEMO", "FIXTURE", "Night Lines", "Signal Lights", "ARTIST"] {
                assert!(!text.contains(fixture), "{fixture} in {text}");
            }
        }
        press(&mut a, KeyCode::Esc);
        assert!(a.view().filter.is_empty());
        assert_eq!(a.view().rows.len(), 3);
        assert_eq!(a.view().selected(), Some(Item::Playlist(2)));
        locate(&a, "Cafe");
        type_text(&mut a, "/");
        assert!(
            matches!(a.layer, Some(Layer::Edit(Editor::Filter, ref text, _)) if text.is_empty())
        );
    }
}

#[test]
fn picker_previews_terminal_and_the_six_presets_and_keeps_or_reverts_them() {
    let mut a = App::default();
    a.resize(120, 35);
    a.reconfigure(Config::parse("schema_version=1\n[keys]\ntheme='T'"));
    type_text(&mut a, "T");
    locate(&a, "Terminal theme");
    assert_eq!(a.theme(), Theme::Terminal);
    assert_eq!(screen(&a)[(0, 0)].bg, Color::Reset);
    let bases = [0x231717, 0x151F19, 0x171C24, 0x211D15, 0x231A15, 0x1E1822];
    for (i, theme) in Theme::PRESETS.into_iter().enumerate() {
        type_text(&mut a, "s");
        locate(&a, theme.name(false));
        assert_eq!(a.theme(), theme);
        assert_eq!(screen(&a)[(0, 0)].bg, Color::from_u32(bases[i]));
    }
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.theme(), Theme::Terminal);
    assert_eq!(screen(&a)[(0, 0)].bg, Color::Reset);
    type_text(&mut a, "Tssss");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.theme(), Theme::Dore);
    a.config.ui.plain = true;
    type_text(&mut a, "T");
    locate(&a, "Vibes Dore");
    locate(&a, "Vibes Rose");
    type_text(&mut a, "wwww");
    assert_eq!(screen(&a)[(0, 0)].bg, Color::Reset);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.theme(), Theme::Dore);
    type_text(&mut a, "T");
    click(&mut a, "Terminal theme");
    assert!(a.layer.is_none());
    assert_eq!(a.theme(), Theme::Terminal);
    assert_eq!(screen(&a)[(0, 0)].bg, Color::Reset);
}

#[test]
fn signed_in_player_can_change_themes_with_opt_in_shortcuts() {
    for direct in [true, false] {
        let mut a = App::music(Config::default(), direct);
        a.resize(80, 24);
        a.show_music(signed_page(false));
        type_text(&mut a, "T");
        assert!(a.layer.is_none());
        a.reconfigure(Config::parse("schema_version=1\n[keys]\ntheme='Shift+T'"));
        type_text(&mut a, "Tss");
        locate(&a, "Vibes Absinthe");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.theme(), Theme::Absinthe);
        a.reconfigure(Config::parse(
            "schema_version=1\n[ui]\ntheme='cassis'\n[keys]\ntheme='X'",
        ));
        type_text(&mut a, "T");
        assert!(a.layer.is_none());
        type_text(&mut a, "Xw");
        assert_eq!(a.theme(), Theme::Ambre);
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.theme(), Theme::Cassis);
    }
}

#[test]
fn rose_uses_the_terminal_preset_and_retains_the_demo_layers() {
    let mut a = App::default();
    a.resize(120, 35);
    a.reconfigure(Config::parse("schema_version=1\n[ui]\ntheme='rose'"));
    assert_eq!(a.theme(), Theme::Rose);
    let b = screen(&a);
    for bg in [
        Color::Rgb(35, 23, 23),
        Color::Rgb(44, 30, 30),
        Color::Rgb(78, 48, 48),
    ] {
        assert!(b.content.iter().any(|cell| cell.bg == bg));
    }
    let ghostty = include_str!("../assets/themes/vibes-rose.ghostty");
    let alacritty = include_str!("../assets/themes/vibes-rose.toml");
    let colors = |s: &str| {
        s.lines()
            .filter_map(|line| {
                line.split_once("= ")
                    .and_then(|(_, v)| v.split_once('#'))
                    .map(|(_, v)| v.trim_end_matches('"').to_owned())
            })
            .collect::<Vec<_>>()
    };
    let palette = colors(ghostty);
    assert_eq!(palette.len(), 22);
    assert_eq!(palette, colors(alacritty));
    assert_eq!(palette[0], "231717");
    assert_eq!(palette[6], "2C1E1E");
    let mut mono = b;
    ui::render(&mut mono, &a, true);
    assert!(
        mono.content
            .iter()
            .all(|cell| cell.bg == Color::Reset && cell.fg == Color::Reset)
    );
}

fn long_list(entries: bool) -> std::sync::Arc<vibes::app::music::MusicPage> {
    let mut page = signed_page(entries);
    let p = std::sync::Arc::make_mut(&mut page);
    p.rows = (0..121)
        .map(|i| vibes::app::music::MusicRow {
            song_key: None,
            item: if entries {
                Item::Track(i + 1)
            } else {
                Item::Playlist(i)
            },
            title: format!("Item {i:03}"),
            channel: None,
            duration: None,
            available: true,
        })
        .collect();
    page
}

#[test]
fn search_corners_reach_the_terminal_over_wide_titles_and_restore_on_close() {
    for (w, h) in [(160, 50), (160, 35), (122, 35)] {
        for padding in [true, false] {
            for plain in [false, true] {
                for glyph in ["界", "👩‍🎤", "e\u{301}"] {
                    let mut a = App::music(Config::default(), true);
                    a.config.ui.plain = plain;
                    a.config.ui.padding = padding;
                    a.resize(w, h);
                    let mut page = long_list(true);
                    for (i, row) in std::sync::Arc::make_mut(&mut page)
                        .rows
                        .iter_mut()
                        .enumerate()
                    {
                        row.title =
                            format!("{}{}", if i % 2 == 0 { "a" } else { "" }, glyph.repeat(70));
                        row.channel = Some(glyph.repeat(70));
                    }
                    a.show_music(page);
                    a.pins.browse = false;
                    let before = screen(&a);
                    click(&mut a, "Search");
                    let (_, y) = locate(&a, "SEARCH");
                    let x = (w - 64) / 2;
                    let after = screen(&a);
                    let corner = if plain { "+" } else { "╭" };
                    assert_eq!(after[(x, y)].symbol(), corner);
                    let diff = before.diff(&after);
                    assert!(
                        diff.iter()
                            .any(|&(col, row, c)| (col, row) == (x, y) && c.symbol() == corner),
                        "{w} {padding} {plain} {glyph}"
                    );
                    let mut crossed = false;
                    for row in y..y + 5 {
                        let left = (x - 1, row);
                        if before[left].symbol() == glyph {
                            let wide = unicode_width::UnicodeWidthStr::width(glyph) > 1;
                            crossed |= wide;
                            assert_eq!(after[left].symbol(), if wide { " " } else { glyph });
                            assert_eq!(before[left].bg, after[left].bg);
                        }
                    }
                    if glyph == "界" && w == 160 {
                        assert!(crossed);
                    }
                    press(&mut a, KeyCode::Esc);
                    assert_eq!(before, screen(&a));
                }
            }
        }
    }
}

#[test]
fn signed_in_lists_scroll_and_filter_across_the_whole_collection() {
    use vibes::app::music::MusicRequest;
    for (w, h) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        a.show_music(long_list(false));
        assert_eq!(a.view().rows.len(), 121);
        press(&mut a, KeyCode::End);
        locate(&a, "Item 120");
        press(&mut a, KeyCode::PageUp);
        assert_eq!(a.view().cursor, 120);
        press(&mut a, KeyCode::Home);
        assert_eq!(a.view().cursor, 0);
        let (x, y) = locate(&a, "Item 000");
        assert!(pointer(&mut a, ScrollDown, x, y, 10));
        type_text(&mut a, "/120");
        press(&mut a, KeyCode::Enter);
        click(&mut a, "Item 120");
        click(&mut a, "Item 120");
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Entries {
                collection: 0,
                index: 120
            })
        );
        assert_eq!(a.view().filter, "120");
        a.show_music(long_list(true));
        assert_eq!(a.view().rows.len(), 121);
        let y = if a.wide() { 7 } else { 5 };
        let buf = screen(&a);
        let x = (0..w).rev().find(|&x| buf[(x, y)].symbol() == "┃").unwrap();
        assert!(pointer(&mut a, ScrollDown, x, y, 20));
        assert_eq!((a.view().top, a.view().cursor), (1, 1));
        let bottom = y + a.page() as u16 - 1;
        assert!(pointer(&mut a, Down(Left), x, bottom, 40));
        assert_eq!(a.view().selected(), Some(Item::Track(121)));
        press(&mut a, KeyCode::Home);
        type_text(&mut a, "/120");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.view().rows, [Item::Track(121)]);
        assert!(a.take_music_request().is_none());
        press(&mut a, KeyCode::Esc);
        assert!(a.view().filter.is_empty());
        assert_eq!(a.view().rows.len(), 121);
        assert_eq!(a.view().selected(), Some(Item::Playlist(120)));
        locate(&a, "Item 119");
    }
}

#[test]
fn selected_timed_lyrics_seek_a_paused_stream_and_resume_following() {
    use vibes::playback::{Status, Update};
    for duration in [0, 180] {
        let mut a = App::music(Config::default(), true);
        a.resize(120, 35);
        a.show_music(signed_page(true));
        press(&mut a, KeyCode::Enter);
        press(&mut a, KeyCode::Char(' '));
        let start = a.player.intent();
        a.player.apply(Update {
            levels: None,
            generation: start.generation,
            seek: start.seek,
            status: Status::Paused,
            seconds: 5,
            duration,
        });
        a.set_lyrics(vibes::lyrics::Sheet {
            lines: vec![(Some(0), "First".into()), (Some(12), "Second".into())],
            alternate: None,
        });
        click(&mut a, "Lyrics");
        press(&mut a, KeyCode::Down);
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.player.seconds, 12);
        assert_eq!(a.player.intent().seek, start.seek + 1);
        assert!(a.player.paused);
        locate(&a, "Follow on");
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn external_lyrics_offer_consent_and_keep_the_local_file_control_separate() {
    use vibes::app::music::MusicRequest;
    for (width, height) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), false);
        a.resize(width, height);
        a.show_music(signed_page(true));
        if !a.split() {
            assert_eq!(a.lyrics_target(), None);
            toggle_info(&mut a);
        }
        assert_eq!(a.lyrics_target(), Some(11));
        click(&mut a, "YouTube Music lyrics");
        assert_eq!(a.take_music_request(), Some(MusicRequest::OnlineLyrics));
        assert!(a.config.keys.key(Action::LocalLyrics).is_empty());
        a.reconfigure(Config::parse("schema_version=1\n[keys]\nlocal_lyrics='F3'"));
        press(&mut a, KeyCode::F(3));
        a.paste("song.lrc");
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::LyricFile("song.lrc".into()))
        );
        a.set_lyric_status(Some("Loading lyrics..."));
        locate(&a, "Loading lyrics...");
        click(&mut a, "Comments");
        assert_eq!(a.lyrics_target(), None);
    }
}

#[test]
fn category_keys_cycle_visible_info_tabs_without_changing_search_results() {
    for (w, h) in [(40, 10), (40, 20), (80, 24), (120, 35)] {
        let mut a = mixed_search();
        a.resize(w, h);
        let view = a.view().clone();
        press(&mut a, KeyCode::Tab);
        assert_eq!(a.focus, Pane::Lyrics);
        for pane in [Pane::Comments, Pane::Related, Pane::Queue, Pane::Lyrics] {
            press(&mut a, KeyCode::Right);
            assert_eq!(a.focus, pane);
        }
        press(&mut a, KeyCode::Left);
        assert_eq!(a.focus, Pane::Queue);
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.focus, Pane::List);
        assert_eq!(a.view(), &view);
    }

    let mut a = App::music(Config::default(), false);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nprevious_category='F7'",
    ));
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Left);
    assert_eq!(a.focus, Pane::Lyrics);
    press(&mut a, KeyCode::F(7));
    assert_eq!(a.focus, Pane::Related);
    press(&mut a, KeyCode::Right);
    assert_eq!(a.focus, Pane::Lyrics);
}

fn related_songs(width: u16, height: u16, direct: bool, playing: bool) -> App {
    let mut a = App::music(Config::default(), direct);
    a.resize(width, height);
    a.show_music(signed_page(true));
    if playing {
        press(&mut a, KeyCode::Enter);
    }
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Right);
    press(&mut a, KeyCode::Right);
    assert_eq!(a.focus, Pane::Related);
    a.refresh_side();
    let mut page = signed_page(true);
    let song = &mut std::sync::Arc::make_mut(&mut page).rows[2];
    song.item = Item::Track(21);
    song.title = "New song".into();
    song.available = true;
    a.display_related(11, Some(&page), "");
    a
}

#[test]
fn related_double_click_plays_now_and_preserves_upcoming_songs() {
    for (width, height) in [(40, 20), (120, 35)] {
        let mut a = related_songs(width, height, true, true);
        let before = a.player.intent();
        let (x, y) = locate(&a, "New song");
        assert!(pointer(&mut a, Down(Left), x, y, 100));
        pointer(&mut a, Up(Left), x, y, 120);
        assert_eq!(a.player.intent(), before);
        assert_eq!(a.player.queue().len(), 2);
        assert!(pointer(&mut a, Down(Left), x, y, 250));
        pointer(&mut a, Up(Left), x, y, 270);
        assert_eq!(a.player.playing().track.get(), 21);
        assert!(!a.player.paused);
        let tracks: Vec<_> = a.player.queue().iter().map(|e| e.track.get()).collect();
        assert_eq!(tracks, [11, 21, 12]);
    }
}

#[test]
fn related_queue_button_appends_and_enter_plays_that_same_entry() {
    let mut a = related_songs(120, 35, true, true);
    let before = a.player.intent();
    click(&mut a, "New song");
    click(&mut a, "+ Queue");
    assert_eq!(a.player.intent(), before);
    let queue = a.player.queue().to_vec();
    let tracks: Vec<_> = queue.iter().map(|e| e.track.get()).collect();
    assert_eq!(tracks, [11, 12, 21]);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.player.queue(), queue);
    assert_eq!(a.player.playing(), queue[2]);
    assert!(!a.player.paused);
}

#[test]
fn related_open_respects_playback_mode_with_an_empty_queue() {
    use vibes::app::music::MusicRequest;
    for direct in [true, false] {
        let mut a = related_songs(120, 35, direct, false);
        click(&mut a, "New song");
        press(&mut a, KeyCode::Enter);
        if direct {
            assert_eq!(a.player.playing().track.get(), 21);
            assert!(!a.player.paused);
        } else {
            assert_eq!(a.take_music_request(), Some(MusicRequest::External(21)));
            assert!(a.player.queue().is_empty());
        }
    }
}

#[test]
fn signed_in_tabs_and_browse_keep_filters_separate_from_catalog_queries() {
    use vibes::app::music::MusicRequest;
    for (w, h) in [(80, 24), (100, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        a.show_music(signed_page(true));
        locate(&a, "Playlists  Search");
        if !a.split() {
            toggle_info(&mut a);
        }
        locate(&a, "Lyrics | Comments | Related | Queue");
        click(&mut a, "Comments");
        click(&mut a, "+ Comment");
        type_text(&mut a, "keep this");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.notes().next(), Some("keep this"));
        click(&mut a, "Related");
        a.refresh_side();
        assert_eq!(a.related_target(), Some(11));
        a.display_related(11, Some(&signed_page(true)), "");
        let b = screen(&a);
        let side: String = b
            .content
            .chunks_exact(usize::from(w))
            .flat_map(|row| &row[if a.split() { usize::from(w / 2) } else { 0 }..])
            .map(|cell| cell.symbol())
            .collect();
        assert!(side.contains("Winter sun"), "{side}");
        click(&mut a, "Lyrics");
        assert!(a.config.keys.key(Action::LocalLyrics).is_empty());
        a.reconfigure(Config::parse("schema_version=1\n[keys]\nlocal_lyrics='F3'"));
        press(&mut a, KeyCode::F(3));
        a.paste("examples/first-light.lrc");
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::LyricFile("examples/first-light.lrc".into()))
        );
        assert!(a.player.queue().is_empty());
        a.set_lyrics(
            vibes::lyrics::Sheet::read("examples/first-light.lrc".as_ref(), None).unwrap(),
        );
        assert!(a.sheet().unwrap().timed());
        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Down);
        assert!(a.sheet().is_none());
        assert_eq!(a.notes().next(), None);
    }
    use vibes::app::music::CatalogQuery;
    for (label, query) in [
        ("Top Picks", CatalogQuery::Picks(Some(11))),
        ("Radio", CatalogQuery::Radio(Some(11))),
        ("Discovery", CatalogQuery::Discovery),
    ] {
        let mut a = App::music(Config::default(), true);
        a.show_music(signed_page(true));
        a.resize(120, 35);
        click(&mut a, label);
        assert_eq!(a.take_music_request(), Some(MusicRequest::Catalog(query)));
        assert_eq!(a.music_page().unwrap().mix, None);
        assert!(a.player.queue().is_empty());
    }
}

#[test]
fn browse_keeps_playlists_reachable_by_keyboard() {
    use vibes::app::music::MusicRequest;
    for mut app in [
        App::music(Config::default(), true),
        App::spotify(Config::default()),
    ] {
        app.resize(120, 35);
        app.show_music(signed_page(true));
        type_text(&mut app, "a");
        press(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.take_music_request(), Some(MusicRequest::LoadPlaylists));
    }
}

#[test]
fn help_hides_standard_keys_until_remapped() {
    for id in ["erase", "page_up", "page_down"] {
        let mut a = left(120, 35);
        type_text(&mut a, &format!("?/{id}"));
        locate(&a, "No matches");
        a.reconfigure(Config::parse(&format!(
            "schema_version=1\n[keys]\n{id}='F4'"
        )));
        locate(&a, "F4");
    }
}

#[test]
fn playlist_refresh_targets_the_collection_or_open_playlist_across_resizes() {
    use vibes::app::music::MusicRequest;
    for (mut app, root_refresh) in [
        (App::music(Config::default(), true), true),
        (App::music(Config::default(), false), true),
        (App::spotify(Config::default()), false),
    ] {
        app.show_music(signed_page(false));
        app.resize(120, 35);
        let collection = MusicRequest::RefreshPlaylist { page: 0 };
        if root_refresh {
            click(&mut app, "↻");
            assert_eq!(app.take_music_request(), Some(collection.clone()));
        } else {
            assert!(!screen(&app).content.iter().any(|c| c.symbol() == "↻"));
        }
        app.show_music(signed_page(true));
        assert!(!app.browse_request_current(&collection));
        let refresh = MusicRequest::RefreshPlaylist { page: 1 };
        for (w, h) in [(40, 10), (40, 20), (80, 24), (120, 35)] {
            app.resize(w, h);
            click(&mut app, "↻");
            assert_eq!(app.take_music_request(), Some(refresh.clone()));
            assert!(app.browse_request_current(&refresh));
        }
        app.config.ui.plain = true;
        click(&mut app, "[Refresh]");
        assert_eq!(app.take_music_request(), Some(refresh.clone()));
        press(&mut app, KeyCode::Esc);
        assert!(!app.browse_request_current(&refresh));
    }
}

#[test]
fn signed_in_mix_refresh_is_clickable_remappable_and_keeps_parent() {
    use vibes::app::music::MusicRequest;
    for action in [Action::Recommendations, Action::Radio, Action::Discovery] {
        for direct in [true, false] {
            let config = Config::parse("schema_version=1\n[keys]\nrefresh='F3'\n").unwrap();
            let mut a = App::music(config, direct);
            a.resize(120, 35);
            a.show_music(signed_page(true));
            press(&mut a, KeyCode::F(3));
            assert_eq!(
                a.take_music_request(),
                Some(MusicRequest::RefreshPlaylist { page: 1 })
            );
            let mut page = (*signed_page(true)).clone();
            page.collection = None;
            page.mix = Some(action);
            page.key = Some(2);
            a.show_music(page.clone().into());
            let refresh = MusicRequest::RefreshCatalog {
                page: 2,
                seed: (action != Action::Discovery).then_some(11),
            };
            press(&mut a, KeyCode::Down);
            a.show_music(page.clone().into());
            assert_eq!(a.view().cursor, 1);
            locate(&a, "F3 refresh");
            press(&mut a, KeyCode::F(3));
            assert_eq!(a.take_music_request(), Some(refresh.clone()));
            for (w, h) in [(40, 10), (40, 20), (80, 24), (100, 24), (120, 35)] {
                a.resize(w, h);
                click(&mut a, "↻");
                assert_eq!(a.take_music_request(), Some(refresh.clone()));
            }
            page.key = Some(3);
            a.show_music(page.into());
            press(&mut a, KeyCode::Esc);
            assert_eq!(a.music_page().unwrap().key, Some(1));
        }
    }
}

#[test]
fn mix_refresh_uses_the_song_chosen_in_search_and_ignores_other_mixes() {
    use vibes::app::music::MusicRequest;
    let mut a = App::music(
        Config::parse("schema_version=1\n[keys]\nrefresh='Alt+R'").unwrap(),
        true,
    );
    a.resize(120, 35);
    let mut page = (*signed_page(true)).clone();
    page.collection = None;
    let alt_r = KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT);
    for (key, action, seed) in [
        (1, Action::MusicSearch, None),
        (2, Action::Radio, Some(12)),
        (3, Action::Recommendations, None),
    ] {
        page.mix = Some(action);
        page.key = Some(key);
        a.show_music(page.clone().into());
        a.input(alt_r, 0);
        if action == Action::MusicSearch {
            assert!(a.take_music_request().is_none());
            press(&mut a, KeyCode::Down);
        } else {
            assert_eq!(
                a.take_music_request(),
                Some(MusicRequest::RefreshCatalog { page: key, seed })
            );
        }
    }
}

fn mixed_search() -> App {
    search_with_extra_albums(0)
}

fn search_with_extra_albums(extra: usize) -> App {
    use vibes::{app::music::MusicRow, navigation::SearchTab::*};
    let mut a = App::music(Config::default(), true);
    a.pins.browse = false;
    a.pins.info = false;
    a.resize(100, 34);
    let mut page = (*signed_page(true)).clone();
    page.collection = None;
    page.mix = Some(Action::MusicSearch);
    page.title = "Search  /  Winter".into();
    page.rows[1].duration = Some(216);
    for (tab, title) in [
        (Albums, "First album"),
        (Artists, "Winter band"),
        (Playlists, "Winter mix"),
        (Albums, "Second album"),
        (Albums, "Hidden album"),
    ]
    .into_iter()
    .chain(std::iter::repeat_n((Albums, "Winter album"), extra))
    {
        let i = page.rows.len() as u16;
        page.search_folders.insert(i, tab);
        page.rows.push(MusicRow {
            song_key: None,
            item: Item::Folder(i),
            title: title.into(),
            channel: None,
            available: true,
            duration: None,
        });
    }
    page.rows.swap(0, 4);
    page.positions = page
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| (row.item, i))
        .collect();
    a.show_music(page.into());
    a
}

#[test]
fn grouped_search_tabs_preserve_selection_and_open_folders_without_playback() {
    use vibes::{app::music::MusicRequest, navigation::SearchTab::*};
    let mut a = mixed_search();
    locate(&a, "TOP RESULT  /  Artist");
    locate(&a, "03:36");
    locate(&a, "Artists 1");
    assert_eq!(a.view().selected(), Some(Item::Folder(4)));
    assert_eq!(a.view().rows.len(), 7);
    assert!(!a.view().rows.contains(&Item::Folder(7)));
    click(&mut a, "ALBUMS");
    assert_eq!(a.view().search_tab, Albums);
    assert_eq!(a.view().rows.len(), 3);
    press(&mut a, KeyCode::End);
    press(&mut a, KeyCode::Left);
    assert_eq!(a.view().search_tab, Songs);
    click(&mut a, "Albums 3");
    assert_eq!(a.view().selected(), Some(Item::Folder(7)));
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Folder { page: 1, index: 7 })
    );
    assert!(a.highlighted_playlist().is_none());
    a.show_music(signed_page(true));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.view().search_tab, Albums);
    assert_eq!(a.view().selected(), Some(Item::Folder(7)));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.view().search_tab, All);
    press(&mut a, KeyCode::Left);
    assert_eq!(a.view().search_tab, Playlists);
    assert!(a.highlighted_playlist().is_none());
    assert!(a.player.queue().is_empty());
    press(&mut a, KeyCode::Right);
    press(&mut a, KeyCode::Right);
    assert_eq!(a.view().search_tab, Songs);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.player.queue().len(), 2);
    assert_eq!(a.player.playing().track.get(), 12);
}

#[test]
fn deep_album_return_preserves_search_scroll_and_playback() {
    use vibes::{app::music::MusicRequest, navigation::SearchTab};
    let mut a = search_with_extra_albums(60);
    a.play_music(12);
    let intent = a.player.intent();
    let queue = a.player.queue().to_vec();
    click(&mut a, "Albums 63");
    type_text(&mut a, "/winter");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::End);
    let saved = a.view().clone();
    assert!(saved.top > 0);
    assert_eq!(saved.search_tab, SearchTab::Albums);
    assert_eq!(saved.selected(), Some(Item::Folder(67)));
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Folder { page: 1, index: 67 })
    );
    a.show_music(signed_page(true));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.view(), &saved);
    locate(&a, "Albums 60");
    assert_eq!(a.player.intent(), intent);
    assert_eq!(a.player.queue(), queue);
}

#[test]
fn grouped_search_resizes_and_filters_the_complete_snapshot() {
    use vibes::navigation::SearchTab::*;
    let mut a = mixed_search();
    for width in [20, 24, 29, 30, 34, 39, 44, 53, 60, 74, 80, 120, 160] {
        for height in [10, 11, 12, 16, 20, 24, 26, 30, 41] {
            a.resize(width, height);
            locate(&a, "All");
            press(&mut a, KeyCode::Left);
            locate(&a, "Playlists");
            press(&mut a, KeyCode::Right);
            assert_eq!(a.view().search_tab, All);
        }
    }
    type_text(&mut a, "/");
    locate(&a, "│ 8 matches");
    press(&mut a, KeyCode::Esc);
    click(&mut a, "Artists 1");
    type_text(&mut a, "/hidden");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().rows, vec![Item::Folder(7)]);
    press(&mut a, KeyCode::Right);
    assert_eq!(a.view().search_tab, Albums);
    locate(&a, "Albums 1");
    press(&mut a, KeyCode::Right);
    assert_eq!(a.view().search_tab, All);
    press(&mut a, KeyCode::Char('/'));
    for _ in 0..6 {
        press(&mut a, KeyCode::Backspace);
    }
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().search_tab, Artists);
    assert_eq!(a.view().selected(), Some(Item::Folder(4)));
    assert!(a.take_music_request().is_none());
}

#[test]
fn explicit_pane_shortcuts_take_priority_over_new_category_defaults() {
    let config =
        Config::parse("schema_version=1\n[keys]\nprev_focus='Left'\nfocus='Right'\n").unwrap();
    let mut a = mixed_search();
    a.reconfigure(Ok(config));
    press(&mut a, KeyCode::Left);
    assert_eq!(a.focus, Pane::Browse);
    press(&mut a, KeyCode::Right);
    click(&mut a, "Albums 3");
    assert_eq!(a.view().selected(), Some(Item::Folder(3)));
}

#[test]
fn signed_in_search_uses_the_configured_binding_and_opens_playable_results() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    for direct in [true, false] {
        let config = Config::parse("schema_version=1\n[keys]\nmusic_search='F3'\n").unwrap();
        let mut a = App::music(config, direct);
        a.enable_public_comments();
        a.resize(120, 35);
        assert_eq!(locate(&a, "⌕ Search").1, locate(&a, "[F3] │").1);
        press(&mut a, KeyCode::F(3));
        outlined_search(&a, "⌕ Search │ Song, artist or album");
        a.paste("discard");
        press(&mut a, KeyCode::Esc);
        assert!(a.take_music_request().is_none());
        click(&mut a, "Search");
        a.paste("  海 live  ");
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Catalog(CatalogQuery::Search(
                "海 live".into()
            )))
        );
        let mut page = (*signed_page(true)).clone();
        page.collection = None;
        page.mix = Some(Action::MusicSearch);
        page.title = "Search  /  海 live".into();
        a.show_music(page.into());
        assert!(a.player.queue().is_empty());
        locate(&a, "SEARCH");
        type_text(&mut a, "/winter");
        press(&mut a, KeyCode::Enter);
        assert!(a.take_music_request().is_none());
        assert_eq!(a.view().rows, vec![Item::Track(12)]);
        ctrl(&mut a, 'a');
        assert_eq!(a.take_music_request(), Some(MusicRequest::LoadDestinations));
        a.show_destinations(signed_page(false));
        assert!(matches!(a.layer, Some(Layer::Playlists(0))));
        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Enter);
        if direct {
            assert_eq!(a.player.playing().track.get(), 12);
            assert_eq!(a.player.queue().len(), 2);
        } else {
            assert_eq!(a.take_music_request(), Some(MusicRequest::External(12)));
        }
        press(&mut a, KeyCode::Esc);
        assert!(a.music_page().unwrap().key.is_none());
    }
}

#[test]
fn help_hides_remote_tabs_even_across_resize() {
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    type_text(&mut a, "?");
    a.resize(120, 35);
    assert_eq!(a.lyrics_target(), None);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.lyrics_target(), Some(11));
    click(&mut a, "Comments");
    a.display_comments(
        Some(11),
        vec![Comment {
            text: "shown".into(),
            ..Default::default()
        }],
        "Public",
    );
    type_text(&mut a, "?");
    assert_eq!(a.comments_target(), None);
    a.display_comments(
        Some(11),
        vec![Comment {
            text: "late".into(),
            ..Default::default()
        }],
        "Public",
    );
    ctrl(&mut a, 'c');
    locate(&a, "Comments");
    assert_eq!(a.comments_target(), Some(11));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.comments_target(), None);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.notes().next(), Some("shown"));
    type_text(&mut a, "/");
    assert_eq!(a.comments_target(), Some(11));
    a.resize(35, 10);
    assert_eq!(a.comments_target(), Some(11));
    a.resize(29, 10);
    assert_eq!(a.comments_target(), None);
    a.resize(30, 10);
    assert_eq!(a.comments_target(), Some(11));
}

#[test]
fn narrow_controls_preserve_drafts_and_keep_the_list_interactive() {
    let mut a = App::music(Config::default(), true);
    a.resize(39, 41);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    click(&mut a, "Cmts");
    assert_eq!(a.focus, Pane::Comments);
    a.start_public_draft(11, None, "me".into());
    a.paste("hello");
    press(&mut a, KeyCode::Down);
    a.resize(20, 10);
    locate(&a, "Widen to 30 cols");
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
    a.resize(30, 16);
    assert_eq!(a.focus, Pane::Comments);
    locate(&a, "hello");
    press(&mut a, KeyCode::Esc);

    let mut a = left(30, 10);
    type_text(&mut a, "a");
    assert!(a.browse_visible());
    a.resize(20, 10);
    click(&mut a, "East Platform");
    assert_eq!(a.view().cursor, 1);
    ctrl(&mut a, 'c');
    locate(&a, "Yes");
    press(&mut a, KeyCode::Esc);
    assert!(!a.quit);
    a.resize(30, 10);
    assert!(a.browse_visible());
    assert_eq!(a.view().cursor, 1);
}

#[test]
fn public_threads_ignore_stale_songs_and_submit_only_on_explicit_activation() {
    use vibes::app::music::MusicRequest;
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    assert_eq!(a.comments_target(), None);
    click(&mut a, "Comments");
    assert_eq!(a.comments_target(), Some(11));
    a.display_comments(
        Some(11),
        vec![Comment {
            author: "@reader".into(),
            text: "public".into(),
            replies: 1,
        }],
        "",
    );
    click(&mut a, "1 reply");
    assert_eq!(a.thread_target(), Some((11, 0)));
    a.display_replies(
        (11, 0),
        vec![Comment {
            author: "@guest".into(),
            text: "The last line".into(),
            replies: 0,
        }],
        "",
    );
    locate(&a, "The last line");
    click(&mut a, "Reply");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Compose {
            track: 11,
            parent: Some(0)
        })
    );
    a.start_public_draft(11, Some(0), "me".into());
    locate(&a, "Public as me");
    a.paste("hello");
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
    click(&mut a, "Submit ›");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::SubmitComment {
            track: 11,
            parent: Some(0),
            text: "hello".into()
        })
    );
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.thread_target(), None);
    click(&mut a, "+ Comment");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Compose {
            track: 11,
            parent: None
        })
    );
    a.start_public_draft(11, None, "me".into());
    a.paste("post me");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::SubmitComment {
            track: 11,
            parent: None,
            text: "post me".into()
        })
    );
    assert_eq!(a.notes().collect::<Vec<_>>(), ["public"]);
    click(&mut a, "Winter sun");
    a.refresh_side();
    assert_eq!(a.comments_target(), Some(12));
    a.display_comments(
        Some(11),
        vec![Comment {
            text: "late reply".into(),
            ..Default::default()
        }],
        "Public",
    );
    assert_eq!(a.notes().next(), None);
    click(&mut a, "Lyrics");
    assert_eq!(a.comments_target(), None);
}

#[test]
fn signed_in_home_offers_music_without_loading_owned_playlists() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    a.pins.info = false;
    click(&mut a, "[⌃␣] │");
    assert!(matches!(
        a.layer,
        Some(Layer::Edit(Editor::MusicSearch, ..))
    ));
    press(&mut a, KeyCode::Esc);
    assert!(a.take_music_request().is_none());
    click(&mut a, "Discovery");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Discovery))
    );
    click(&mut a, "Top Picks");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Picks(None)))
    );
    click(&mut a, "Radio");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Radio(None)))
    );
    type_text(&mut a, "gs");
    assert!(a.layer.is_none());
}

#[test]
fn editor_aliases_follow_reload_without_consuming_printable_text() {
    use vibes::app::music::{CatalogQuery, MusicRequest};
    let config = |keys: &str| {
        Config::parse(&format!(
            "schema_version=1\n[ui]\nkeymap='vim'\n[keys]\nmusic_search='F6'\n{keys}"
        ))
        .unwrap()
    };
    let mut a = App::music(config("open='F4'\ncancel='F5'"), true);
    a.show_music(signed_page(true));
    a.resize(120, 35);
    press(&mut a, KeyCode::F(6));
    type_text(&mut a, "kjgq ");
    a.paste("風");
    locate(&a, "F4 search");
    locate(&a, "F5 cancel");
    press(&mut a, KeyCode::F(5));
    assert!(a.layer.is_none() && a.take_music_request().is_none());
    press(&mut a, KeyCode::F(6));
    type_text(&mut a, "kjgq ");
    a.paste("風");
    press(&mut a, KeyCode::F(4));
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Search(
            "kjgq 風".into()
        )))
    );
    press(&mut a, KeyCode::F(6));
    a.reconfigure(Ok(config("open='Alt+Y'\ncancel='Ctrl+G'")));
    press(&mut a, KeyCode::F(5));
    locate(&a, "⌃G cancel");
    ctrl(&mut a, 'g');
    assert!(a.layer.is_none());
    press(&mut a, KeyCode::F(6));
    click(&mut a, "[×]");
    assert!(a.layer.is_none() && a.take_music_request().is_none());
    press(&mut a, KeyCode::F(6));
    a.paste("new");
    a.input(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT), 1);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Catalog(CatalogQuery::Search("new".into())))
    );
}

#[test]
fn queue_filter_preserves_duplicate_occurrences_across_edits() {
    let mut a = App::local(
        vec!["Äppel".into(), "海".into(), "äppel".into()],
        true,
        false,
    );
    assert!(a.player.append(&[a.player.queue()[0].track.get()]));
    type_text(&mut a, "z/   ");
    press(&mut a, KeyCode::End);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.queue_cursor, 3);
    type_text(&mut a, "/ÄP");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.queue_cursor, 2);
    type_text(&mut a, "/äp");
    a.player.remove(0);
    press(&mut a, KeyCode::Enter);
    assert!(a.layer.is_none());
    assert_eq!(a.queue_cursor, 1, "the first match moved after removal");
    type_text(&mut a, "/äp");
    let duplicate = a.player.queue()[2].track.get();
    assert!(a.player.append(&[duplicate]));
    press(&mut a, KeyCode::End);
    press(&mut a, KeyCode::Enter);
    assert!(a.layer.is_none());
    assert_eq!(a.queue_cursor, 3, "the new occurrence is a distinct match");
    type_text(&mut a, "/nope");
    locate(&a, "No matches");
    press(&mut a, KeyCode::Enter);
    assert!(matches!(a.layer, Some(Layer::Edit(Editor::PaneFilter, ..))));
}

#[test]
fn unloaded_playlists_only_highlight_the_focused_pane() {
    let mut a = App::music(Config::default(), true);
    a.config.ui.theme = Theme::Rose;
    a.resize(120, 35);
    let (x, y) = locate(&a, "Load playlists");
    let selected = screen(&a)[(x, y)].bg;
    let mut mono = screen(&a);
    ui::render(&mut mono, &a, true);
    assert_ne!(mono[(x - 3, y)].symbol(), " ");
    type_text(&mut a, "a");
    assert_eq!(a.focus, Pane::Browse);
    assert_ne!(screen(&a)[(x, y)].bg, selected);
    mono.reset();
    ui::render(&mut mono, &a, true);
    assert_eq!(mono[(x - 3, y)].symbol(), " ");
}

#[test]
fn playlist_picker_reports_the_actual_scope_and_cancel_does_not_write() {
    let mut signed = App::music(Config::default(), true);
    signed.enable_public_comments();
    signed.show_music(signed_page(false));
    signed.show_music(signed_page(true));
    let local = App::local(vec!["first".into(), "second".into()], true, false);
    for (mut a, scope) in [
        (App::default(), "demo only"),
        (local, "session only"),
        (signed, "YouTube Music"),
    ] {
        a.resize(120, 35);
        if scope == "demo only" {
            type_text(&mut a, "5s");
        }
        let before = a.player.queue().to_vec();
        enable_range(&mut a);
        type_text(&mut a, "VsV");
        assert_eq!(a.view().marks.len(), 2);
        add_selection(&mut a);
        locate(&a, scope);
        locate(&a, "2 selected");
        press(&mut a, KeyCode::Esc);
        assert!(a.take_music_request().is_none());
        assert_eq!(a.view().marks.len(), 2);
        add_selection(&mut a);
        press(&mut a, KeyCode::Enter);
        assert!(a.layer.is_none());
        if a.music_page().is_some() {
            assert!(
                matches!(a.take_music_request(),Some(vibes::app::music::MusicRequest::Add{tracks,..}) if tracks.len()==2)
            );
        } else {
            assert!(a.view().marks.is_empty());
        }
        assert_eq!(a.player.queue(), before);
    }
}

#[test]
fn info_lyrics_expand_follow_and_keep_only_three_previous_lines() {
    let mut a = App::music(Config::default(), true);
    a.config.ui.theme = Theme::Rose;
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.play_music(11);
    a.refresh_side();
    a.set_lyrics(vibes::lyrics::Sheet {
        lines: (0..18)
            .map(|i| {
                (
                    Some(i * 3),
                    if i == 8 {
                        "All the little windows light up one by one as we leave the station"
                            .to_owned()
                    } else {
                        format!("Verse {i}")
                    },
                )
            })
            .collect(),
        alternate: None,
    });
    a.player.seconds = 24;
    let (x, y) = locate(&a, "All the little");
    assert!(locate(&a, "station").1 > y);
    assert_eq!(locate(&a, "Verse 5").1 + 4, y);
    let buf = screen(&a);
    assert_eq!(buf[(x, y)].fg, buf[(x - 7, y)].fg);
    assert_eq!(buf[(x, y)].fg, buf[locate(&a, "Lyrics")].fg);
    click(&mut a, "Follow on");
    press(&mut a, KeyCode::Down);
    assert_eq!(a.lyric, Some(9));
    click(&mut a, "Follow off");
    assert_eq!(a.lyric, None);
}

#[test]
fn queue_actions_move_one_occurrence_and_preserve_playback() {
    for from in [0, 4] {
        let mut a = left(120, 35);
        assert!(a.player.append(&[6, 6, 6, 6, 6]));
        a.player.play(2);
        let live = a.player.playing();
        let chosen = a.player.queue()[from];
        click(&mut a, "Queue");
        a.queue_cursor = from;
        click(&mut a, "Play next");
        assert_eq!(a.player.playing(), live);
        assert_eq!(a.player.queue()[a.player.current() + 1], chosen);
        locate(&a, "Up next");
        click(&mut a, "Remove");
        assert_eq!(a.player.playing(), live);
        assert!(!a.player.queue().contains(&chosen));
    }
}

#[test]
fn info_reflows_long_threads_and_keeps_actions_in_bounds() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    a.play_music(11);
    a.refresh_side();
    click(&mut a, "Comments");
    a.display_comments(
        Some(11),
        vec![
            Comment {
                author: "@reader".into(),
                text: format!("{}FINAL", "海 and sun ".repeat(120)),
                replies: 0,
            },
            Comment {
                author: "@other".into(),
                text: "A second post".into(),
                replies: 0,
            },
        ],
        "",
    );
    click(&mut a, "Open thread");
    click(&mut a, "Next");
    assert_eq!(a.thread_target(), Some((11, 1)));
    click(&mut a, "Prev");
    assert_eq!(a.thread_target(), Some((11, 0)));
    for (w, h) in [
        (30, 10),
        (39, 41),
        (40, 10),
        (60, 15),
        (80, 24),
        (100, 24),
        (120, 35),
        (160, 50),
    ] {
        a.resize(w, h);
        locate(
            &a,
            if w < 40 {
                "Lyrics|Cmts|Related|Queue"
            } else {
                "Lyrics | Comments | Related | Queue"
            },
        );
        press(&mut a, KeyCode::End);
        locate(&a, "FINAL");
    }
    click(&mut a, "All comments");
    assert_eq!(a.thread_target(), None);
    a.start_public_draft(11, None, "Channel".into());
    a.paste(&"é".repeat(501));
    for (w, h) in [(30, 10), (40, 10), (80, 24), (120, 35)] {
        a.resize(w, h);
        locate(&a, "500/500");
        locate(&a, "Public as Channel");
    }
    a.player.play(1);
    a.refresh_side();
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
}

#[test]
fn signed_in_browse_uses_provider_sections_scrolls_and_cancels_stale_opens() {
    use vibes::app::music::MusicRequest;
    for (width, height) in [(80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(width, height);
        a.pins.info = false;
        a.show_music(signed_page(false));
        a.set_browse_groups(&["Start", "Explore"]);
        click(&mut a, "Explore");
        let request = MusicRequest::Sections { group: 1 };
        assert_eq!(a.take_music_request(), Some(request.clone()));
        assert!(a.browse_request_current(&request));
        press(&mut a, KeyCode::Down);
        assert!(!a.browse_request_current(&request));
        a.show_sections(1, (0..30).map(|i| format!("Section {i}")).collect());
        locate(&a, "Section 0");
        press(&mut a, KeyCode::Down);
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Shelf { group: 1, index: 0 })
        );
        for _ in 0..30 {
            press(&mut a, KeyCode::Down);
        }
        locate(&a, "Section 29");
        let text: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
        // The playlist index keeps its single button. Expanding Browse adds none.
        assert_eq!(text.matches('↻').count(), 1);
        let mut section = (*signed_page(true)).clone();
        section.mix = Some(Action::Browse);
        section.collection = None;
        section.key = Some(42);
        a.show_music(section.into());
        let refresh = MusicRequest::RefreshBrowse { page: 42 };
        let text: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
        assert_eq!(text.matches('↻').count(), 1);
        click(&mut a, "↻");
        assert_eq!(a.take_music_request(), Some(refresh.clone()));
        a.input(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT), 0);
        assert!(a.take_music_request().is_none());
        assert!(a.browse_request_current(&refresh));
        a.config.ui.plain = true;
        click(&mut a, "[Refresh]");
        assert_eq!(a.take_music_request(), Some(refresh.clone()));
        press(&mut a, KeyCode::Esc);
        assert!(!a.browse_request_current(&refresh));
        assert!(a.player.queue().is_empty());
    }
}

#[test]
fn width_alone_moves_pinned_info_below_the_list_without_taking_focus() {
    let mut a = App::default();
    type_text(&mut a, "3s ");
    let pins = a.pins;
    let cursor = a.view().cursor;
    for (width, inline) in [
        (74, true),
        (73, false),
        (64, false),
        (41, false),
        (77, false),
        (78, true),
    ] {
        a.resize(width, 30);
        assert_eq!(a.split(), inline, "{width}");
        assert_eq!(a.visible_context(), Some(Pane::Lyrics));
        assert_eq!(a.focus, Pane::List);
        assert_eq!(a.pins, pins);
        assert_eq!(a.view().cursor, cursor);
        let (_, track) = locate(&a, "04  Window Seat");
        let (_, tabs) = locate(&a, "Lyrics | Comments | Related | Queue");
        let (_, lyric) = locate(&a, "Count every window");
        if !inline {
            assert!(track < tabs && tabs < lyric);
        }
    }
    a.resize(41, 30);
    type_text(&mut a, "a");
    assert!(a.browse_visible() && a.visible_context().is_none());
    type_text(&mut a, "d");
    assert_eq!(a.focus, Pane::List);
    assert_eq!(a.visible_context(), Some(Pane::Lyrics));
    toggle_info(&mut a);
    assert!(!a.pins.info);
    a.resize(120, 30);
    a.resize(40, 10);
    assert!(a.visible_context().is_none());
    type_text(&mut a, "d");
    assert_eq!(a.visible_context(), Some(Pane::Lyrics));
    type_text(&mut a, "a");
    assert!(a.visible_context().is_none());
}

#[test]
fn resize_preserves_pins_and_restores_info_before_browse() {
    for mut a in [App::default(), App::music(Config::default(), true)] {
        let pins = a.pins;
        for (w, h, browse, info) in [
            (114, 35, true, true),
            (113, 35, false, true),
            (80, 24, false, true),
            (74, 24, false, true),
            (73, 24, false, true),
            (77, 24, false, true),
            (78, 24, false, true),
            (117, 24, false, true),
            (118, 24, true, true),
            (160, 23, false, false),
            (160, 24, true, true),
        ] {
            a.resize(w, h);
            assert_eq!(a.browse_visible(), browse, "{w}×{h}");
            assert_eq!(a.visible_context().is_some(), info, "{w}×{h}");
            assert_eq!(a.pins, pins);
        }
        a.resize(80, 24);
        type_text(&mut a, "a");
        assert!(a.browse_visible() && a.visible_context().is_none());
        type_text(&mut a, "d");
        assert!(!a.browse_visible() && a.visible_context().is_some());
        assert_eq!(a.pins, pins);
    }
}

#[test]
fn temporary_browse_and_tracks_have_separate_mouse_targets() {
    let mut a = left(40, 10);
    let playing = a.player.playing();
    let pins = a.pins;
    click_pin(&mut a, 0, 2);
    assert_eq!(a.focus, Pane::Browse);
    let (home, row) = locate(&a, "Home");
    let (track, _) = locate(&a, "East Plat");
    assert!(home < 17 && track > 17);
    click(&mut a, "East Plat");
    assert_eq!((a.focus, a.view().cursor), (Pane::List, 1));
    assert_eq!(a.visible_context(), Some(Pane::Lyrics));
    assert_eq!(a.player.playing(), playing);
    assert_eq!(a.pins, pins);
    type_text(&mut a, "a");
    click_pin(&mut a, 17, row);
    assert!(!a.browse_visible() && !a.pins.browse);
    assert_eq!(a.focus, Pane::List);
}

#[test]
fn drag_each_divider_and_its_arrow_without_changing_pins() {
    fn widths(a: &App) -> (u16, u16) {
        let mut buf = screen(a);
        let panels = ui::render_into(&mut buf, a, false, &mut Default::default());
        (
            panels.browse.unwrap().rect.width - 2,
            panels.info.unwrap().rect.width - 2,
        )
    }
    let mut a = left(120, 35);
    a.config.ui.theme = Theme::Rose;
    let initial = widths(&a);
    let pins = a.pins;
    for (x, y, to) in [(18, 14, 26), (78, 10, 72)] {
        assert!(!pointer(&mut a, Down(Left), x, y, 0));
        assert!(pointer(&mut a, Drag(Left), to, y + 1, 50));
        assert!(pointer(&mut a, Up(Left), to, y + 1, 100));
    }
    assert_eq!(widths(&a), (24, 45));
    a.resize(74, 24);
    let mut buf = screen(&a);
    let panels = ui::render_into(&mut buf, &a, false, &mut Default::default());
    assert_eq!(panels.info.unwrap().rect.width, 41);
    a.resize(120, 35);
    assert_eq!(widths(&a), (24, 45));
    for x in [26, 72] {
        assert!(!pointer(&mut a, Down(Left), x, 8, 500));
        assert!(!pointer(&mut a, Up(Left), x, 8, 510));
        assert!(pointer(&mut a, Down(Left), x, 8, 600));
        assert!(!pointer(&mut a, Up(Left), x, 8, 610));
    }
    assert_eq!(widths(&a), initial);
    assert_eq!(a.pins, pins);
    assert_eq!(a.focus, Pane::List);
}

#[test]
fn resizing_a_thread_keeps_the_first_word_visible_through_repeated_rewraps() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.enable_public_comments();
    a.show_music(signed_page(true));
    a.play_music(11);
    a.refresh_side();
    click(&mut a, "Comments");
    a.display_comments(
        Some(11),
        vec![Comment {
            author: "@reader".into(),
            text: (0..200).map(|i| format!("w{i:03} ")).collect(),
            replies: 0,
        }],
        "",
    );
    click(&mut a, "Open thread");
    for _ in 0..5 {
        press(&mut a, KeyCode::Down);
    }
    // Four rows of seven words follow the author before the first visible row.
    for (w, h) in [
        (120, 35),
        (64, 24),
        (160, 20),
        (40, 10),
        (80, 24),
        (120, 35),
    ] {
        a.resize(w, h);
        let (_, top) = locate(&a, "All comments");
        assert_eq!(locate(&a, "w028").1, top + 1, "{w}×{h}");
    }
}

#[test]
fn filter_bar_keeps_the_draft_and_close_button_across_resizes() {
    let mut a = left(120, 35);
    a.config.ui.theme = Theme::Rose;
    type_text(&mut a, "/");
    let (x, y) = outlined_search(&a, "⌕ Filter │ Type to filter");
    let buf = screen(&a);
    assert_ne!(buf[(x, y)].fg, buf[(x + 11, y)].fg);
    assert_eq!(buf[(x, y)].bg, buf[(x + 11, y)].bg);
    assert_ne!(buf[(x, y)].bg, buf[(x, y + 1)].bg);
    a.paste("missing title 風e\u{301}");
    for (w, h) in [(120, 35), (64, 24), (39, 41), (20, 10), (120, 35)] {
        a.resize(w, h);
        locate(&a, "風e\u{301}_");
        locate(&a, "[×]");
        if w == 120 {
            locate(&a, "⌕ Filter missing title 風e\u{301}_");
            locate(&a, "│ 0 matches");
        }
    }
    a.config.ui.plain = true;
    locate(&a, "/ Filter missing title");
    locate(&a, "| 0 matches");
    click(&mut a, "[x]");
    assert!(a.layer.is_none());
    assert!(a.view().filter.is_empty());
}

#[test]
fn live_filter_double_click_plays_the_visible_match_without_enter() {
    for (w, h) in [(40, 10), (40, 20), (80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(w, h);
        a.show_music(long_list(true));
        let before = a.player.intent();
        type_text(&mut a, "/11");
        // At 40×10 there is room for one match at a time.
        if a.page() == 1 {
            press(&mut a, KeyCode::Down);
        }
        // This is the second filtered row, far from the second source row.
        let (x, y) = locate(&a, "Item 110");
        assert!(pointer(&mut a, Down(Left), x, y, 10));
        pointer(&mut a, Up(Left), x, y, 30);
        assert!(matches!(a.layer, Some(Layer::Edit(Editor::Filter, ..))));
        assert_eq!(a.player.intent(), before);
        assert_eq!(locate(&a, "Item 110"), (x, y));
        assert!(pointer(&mut a, Down(Left), x, y, 100));
        assert!(a.layer.is_none());
        assert_eq!(a.player.playing().track.get(), 111);
        assert_eq!(a.view().selected(), Some(Item::Track(111)));
        assert!(a.view().filter.is_empty());
    }
}

#[test]
fn live_filter_navigation_preserves_the_draft_on_refresh_and_restores_on_cancel() {
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    let full = long_list(true);
    let mut partial = full.clone();
    std::sync::Arc::make_mut(&mut partial).rows.truncate(90);
    a.show_music(partial);
    let before = a.view().clone();
    let playback = a.player.intent();
    type_text(&mut a, "/item 0");
    press(&mut a, KeyCode::End);
    locate(&a, "Item 089");
    press(&mut a, KeyCode::Home);
    let (x, y) = locate(&a, "Item 000");
    assert!(pointer(&mut a, ScrollDown, x, y, 10));
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.view(), &before);
    type_text(&mut a, "/item 0");
    click(&mut a, "Item 003");
    press(&mut a, KeyCode::Down);
    assert!(pointer(&mut a, ScrollDown, x, y, 20));
    a.refresh_music(&full, &[]);
    a.resize(120, 35);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().selected(), Some(Item::Track(6)));
    assert_eq!(a.view().filter, "item 0");
    assert_eq!(a.view().rows.len(), 100);
    assert_eq!(a.player.intent(), playback);
}

#[test]
fn live_filter_ignores_right_clicks_and_opens_the_menu_after_apply() {
    let mut a = local_library();
    type_text(&mut a, "/r");
    let (column, row) = locate(&a, "Charlie");
    // The same song in the queue is outside the active filter.
    assert!(!pointer(&mut a, Down(Right), column, row, 0));
    let (column, row) = locate(&a, "02  Charlie");
    for kind in [Down(Right), Drag(Right), Up(Right)] {
        assert!(!pointer(&mut a, kind, column, row, 0));
    }
    click(&mut a, "02  Charlie");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::F(10));
    locate(&a, "SONG   /   Charlie");
    press(&mut a, KeyCode::Esc);
    type_text(&mut a, "/");
    let (column, row) = locate(&a, "01  Bravo");
    let map = ui::render(&mut screen(&a), &a, false);
    let _ = a.mouse(
        &map,
        MouseEvent {
            kind: Down(Left),
            column,
            row,
            modifiers: KeyModifiers::CONTROL,
        },
        100,
    );
    assert_eq!(a.view().filter, "r");
    assert_eq!(a.view().marks.iter().copied().collect::<Vec<_>>(), [1002]);
}

#[test]
fn live_filter_stays_in_place_and_cancel_restores_the_original_list() {
    for (w, h) in [(20, 10), (30, 10), (39, 41), (64, 24), (120, 35)] {
        let mut a = left(w, h);
        let before = a.view().clone();
        type_text(&mut a, "/signal");
        let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
        assert!(
            ui::render_into(&mut buf, &a, true, &mut Default::default())
                .dialog
                .is_none()
        );
        locate(&a, "Signal");
        assert_eq!(a.view(), &before);
        ctrl(&mut a, 'c');
        press(&mut a, KeyCode::Esc);
        locate(&a, "signal");
        click(&mut a, "[×]");
        assert_eq!(a.view(), &before);
        assert!(a.layer.is_none());
        if w >= 30 {
            type_text(&mut a, "z/no-such-song");
            assert!(
                ui::render_into(&mut buf, &a, true, &mut Default::default())
                    .dialog
                    .is_none()
            );
            locate(&a, "No matches");
            press(&mut a, KeyCode::Enter);
            assert!(a.layer.is_some());
            press(&mut a, KeyCode::Esc);
            assert_eq!(a.focus, Pane::Queue);
        }
    }
}

#[test]
fn queue_defaults_to_all_marked_and_offers_clickable_undo() {
    let mut a = left(80, 24);
    let queue = a.player.queue().to_vec();
    enable_range(&mut a);
    type_text(&mut a, "VsV/east");
    press(&mut a, KeyCode::Enter);
    locate(&a, "All 2 marked / 1 outside filter");
    ctrl(&mut a, 'q');
    assert!(a.layer.is_none());
    assert_eq!(a.player.queue().len(), queue.len() + 2);
    click(&mut a, "Undo");
    assert_eq!(a.player.queue(), queue);
}

#[test]
fn changed_selection_cannot_be_added_from_an_old_picker() {
    let mut a = left(80, 24);
    add_selection(&mut a);
    a.nav.view.cursor += 1;
    press(&mut a, KeyCode::Enter);
    assert!(a.notice.contains("Selection changed"));
    assert!(a.layer.is_none());
}

#[test]
fn quit_buttons_cancel_or_accept_once() {
    for (w, h) in [(40, 20), (80, 24)] {
        let mut a = left(w, h);
        ctrl(&mut a, 'c');
        click(&mut a, "Keep listening");
        assert!(!a.quit && a.layer.is_none());
        ctrl(&mut a, 'c');
        click(&mut a, "Quit");
        assert!(a.quit);
    }
}

#[test]
fn current_song_survives_loading_destinations_and_automatic_advance() {
    use vibes::{app::music::MusicRequest, playback::Status};
    let mut a = App::music(Config::default(), true);
    a.enable_public_comments();
    a.resize(100, 30);
    let mut page = (*signed_page(true)).clone();
    page.mix = Some(Action::MusicSearch);
    page.collection = None;
    a.show_music(page.into());
    a.play_music(11);
    a.player.status = Status::Playing;
    type_text(&mut a, "s");
    ctrl(&mut a, 'a');
    assert_eq!(a.take_music_request(), Some(MusicRequest::LoadDestinations));
    a.player.skip(1);
    a.show_destinations(signed_page(false));
    locate(&a, "Was playing");
    locate(&a, "風と波 — Sundown");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 0,
            tracks: vec![11],
            from_playback: true
        })
    );
    assert_eq!(a.player.playing().track.get(), 12);
}

#[test]
fn current_song_works_off_page_and_returns_to_the_focused_pane() {
    use vibes::{app::music::MusicRequest, playback::Status};
    for keys in ["", "a", "z", "d"] {
        let mut a = App::music(Config::default(), true);
        a.enable_public_comments();
        a.resize(120, 35);
        a.show_music(signed_page(false));
        a.show_music(signed_page(true));
        a.play_music(12);
        a.player.status = Status::Paused;
        a.player.paused = true;
        a.show_music(signed_page(false));
        type_text(&mut a, keys);
        let focus = a.focus;
        ctrl(&mut a, 'a');
        locate(&a, "Now playing");
        locate(&a, "Winter sun — Sundown");
        press(&mut a, KeyCode::Tab);
        locate(&a, "Now playing");
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            a.take_music_request(),
            Some(MusicRequest::Add {
                collection: 0,
                index: 0,
                tracks: vec![12],
                from_playback: true
            })
        );
        assert_eq!(a.focus, focus);
        assert!(a.player.paused);
    }
}

#[test]
fn share_uses_playing_song_in_the_bar_and_selection_in_the_song_menu() {
    use vibes::{app::music::MusicRequest, playback::Status};
    for (width, height) in [(40, 20), (60, 20), (80, 24), (120, 35)] {
        let mut a = App::music(Config::default(), true);
        a.resize(width, height);
        a.show_music(signed_page(true));
        a.play_music(11);
        a.player.status = Status::Playing;
        press(&mut a, KeyCode::Down);
        assert_eq!(a.view().selected(), Some(Item::Track(12)));
        let before = a.player.intent();
        click(&mut a, "Share");
        assert_eq!(a.take_music_request(), Some(MusicRequest::ShareLink(11)));
        assert!(a.take_music_request().is_none());
        press(&mut a, KeyCode::F(10));
        click(&mut a, "Copy song link");
        assert_eq!(a.take_music_request(), Some(MusicRequest::ShareLink(12)));
        assert_eq!(a.player.intent(), before);
    }
}

#[test]
fn share_and_queue_shortcuts_work_in_both_presets() {
    use vibes::{app::music::MusicRequest, playback::Status};
    for preset in ["left", "vim"] {
        let config = Config::parse(&format!("schema_version=1\n[ui]\nkeymap='{preset}'")).unwrap();
        let mut a = App::music(config, true);
        a.resize(40, 20);
        a.show_music(signed_page(true));
        type_text(&mut a, "?/share");
        locate(&a, "Share playing song");
        locate(&a, "⇧S");
        press(&mut a, KeyCode::Enter);
        a.play_music(11);
        a.player.status = Status::Playing;
        let before = a.player.queue().to_vec();
        let share = KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT);
        type_text(&mut a, "/");
        a.input(share, 0);
        assert!(a.take_music_request().is_none());
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "z");
        assert_eq!(a.focus, Pane::Queue);
        a.input(share, 0);
        assert_eq!(a.take_music_request(), Some(MusicRequest::ShareLink(11)));
        assert_eq!(a.player.queue(), before);
        let (down, up, modifier) = if preset == "left" {
            ('s', 'w', KeyModifiers::ALT)
        } else {
            ('J', 'K', KeyModifiers::SHIFT)
        };
        a.input(KeyEvent::new(KeyCode::Char(down), modifier), 1);
        assert_eq!(a.queue_cursor, 1);
        a.input(KeyEvent::new(KeyCode::Char(up), modifier), 2);
        assert_eq!(a.queue_cursor, 0);
        assert_eq!(a.player.queue(), before);
    }
}

#[test]
fn explicit_shortcuts_take_priority_over_new_share_and_queue_defaults() {
    let config = Config::parse("schema_version=1\n[keys]\nmove_down='S'\nfilter='Alt+W'").unwrap();
    assert_eq!(config.keys.find("S"), Some(Action::MoveDown));
    assert_eq!(config.keys.find("Alt+W"), Some(Action::Filter));
    assert!(config.keys.aliases(Action::Share).is_empty());
    assert!(config.keys.aliases(Action::MoveUp).is_empty());
}

#[test]
fn share_shortcut_requires_a_current_youtube_music_song() {
    use vibes::{app::music::MusicRequest, playback::Status};
    let config = Config::parse("schema_version=1\n[keys]\nshare='Alt+Y'").unwrap();
    let share = KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT);
    let mut a = App::music(config.clone(), true);
    a.show_music(signed_page(true));
    a.input(share, 0);
    assert!(a.take_music_request().is_none());
    a.play_music(12);
    a.player.toggle();
    a.player.status = Status::Paused;
    a.input(share, 1);
    assert_eq!(a.take_music_request(), Some(MusicRequest::ShareLink(12)));
    assert!(a.player.paused);

    let mut spotify = App::spotify(config);
    spotify.show_music(signed_page(true));
    spotify.play_music(12);
    spotify.player.status = Status::Playing;
    spotify.input(share, 0);
    assert!(spotify.take_music_request().is_none());
}

#[test]
fn playlist_switch_preserves_filter_destination_and_unrelated_marks() {
    use vibes::{app::music::MusicRequest, playback::Status};
    let mut a = App::music(Config::default(), true);
    a.enable_public_comments();
    a.resize(120, 35);
    a.show_music(signed_page(false));
    a.show_music(signed_page(true));
    a.play_music(11);
    a.player.status = Status::Playing;
    enable_range(&mut a);
    type_text(&mut a, "VsV");
    click(&mut a, "[+]");
    locate(&a, "Now playing");
    type_text(&mut a, "/evening");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    locate(&a, "2 selected");
    click(&mut a, "Tab Playing");
    locate(&a, "Now playing");
    assert!(matches!(a.layer, Some(Layer::Edit(Editor::Destination, ref q, 1)) if q=="evening"));
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 2,
            tracks: vec![11],
            from_playback: true
        })
    );
    a.playlist_saved(&[11], true);
    assert_eq!(a.view().marked(), [11, 12]);
    add_selection(&mut a);
    locate(&a, "2 selected");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 0,
            tracks: vec![11, 12],
            from_playback: false
        })
    );
}

#[test]
fn idle_player_falls_back_to_selection_and_duplicate_songs_need_no_switch() {
    use vibes::{app::music::MusicRequest, playback::Status};
    let mut a = App::music(Config::default(), true);
    a.enable_public_comments();
    a.resize(100, 30);
    a.show_music(signed_page(false));
    let mut page = (*signed_page(true)).clone();
    for row in &mut page.rows[..2] {
        row.song_key = Some(42);
    }
    a.show_music(page.into());
    ctrl(&mut a, 'a');
    locate(&a, "Selected");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 0,
            tracks: vec![11],
            from_playback: false
        })
    );
    for id in [11, 12] {
        a.play_music(id);
        a.player.status = Status::Playing;
        ctrl(&mut a, 'a');
        press(&mut a, KeyCode::Tab);
        locate(&a, "Now playing");
        press(&mut a, KeyCode::Esc);
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn playlist_sources_fit_narrow_windows_and_leave_text_input_alone() {
    for (w, h) in [(20, 10), (40, 10), (80, 24)] {
        let mut a = left(w, h);
        ctrl(&mut a, 'a');
        locate(&a, "Now playing");
        locate(&a, "Window Seat");
        locate(&a, "Tab");
        press(&mut a, KeyCode::Tab);
        locate(&a, "Selected");
        type_text(&mut a, "/zzz");
        locate(&a, "No matching");
        press(&mut a, KeyCode::Esc);
        type_text(&mut a, "/abc");
        ctrl(&mut a, 'a');
        a.input(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT), 0);
        assert!(matches!(a.layer, Some(Layer::Edit(Editor::Filter, ref q, _)) if q=="abc"));
    }
}

#[test]
fn adding_from_queue_distinguishes_the_song_from_the_main_list() {
    let mut a = left(120, 35);
    enable_range(&mut a);
    type_text(&mut a, "VsVz");
    assert_eq!(a.focus, Pane::Queue);
    ctrl(&mut a, 'a');
    locate(&a, "Now playing");
    click(&mut a, "Tab Main list");
    locate(&a, "2 selected");
    press(&mut a, KeyCode::Esc);
    add_selection(&mut a);
    locate(&a, "Main list");
    locate(&a, "2 selected");
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.focus, Pane::Queue);
    assert_eq!(a.view().marks.len(), 2);
}

#[test]
fn help_find_accepts_clicks_on_the_outline_and_compacts_with_the_query() {
    let mut a = left(120, 35);
    a.config.ui.theme = Theme::Rose;
    type_text(&mut a, "?");
    let (x, y) = outlined_search(&a, "⌕ Find  Action or key…");
    let (cap, row) = locate(&a, " /  │");
    assert_eq!(row, y);
    let buf = screen(&a);
    assert_ne!(buf[(cap, y)].bg, buf[(x, y)].bg);
    assert!(pointer(&mut a, Down(Left), x, y + 1, 0));
    type_text(&mut a, "Ctrl+Q");
    outlined_search(&a, "⌕ Find  Ctrl+Q_");
    a.resize(20, 10);
    let (_, row) = locate(&a, "Ctrl+Q_");
    assert_eq!(locate(&a, "Queue").1, row + 1);
    a.resize(120, 35);
    outlined_search(&a, "⌕ Find  Ctrl+Q_");
    press(&mut a, KeyCode::Esc);
    a.config.ui.plain = true;
    locate(&a, "| / Find  Action or key...");
    locate(&a, "[/] |");
}

#[test]
fn help_find_uses_the_active_shortcuts_and_keeps_text_out_of_player_commands() {
    let mut a = left(120, 35);
    a.reconfigure(Config::parse(
        "schema_version=1\n[ui]\nkeymap='vim'\n[keys]\nfilter='g x'\nappend=['F9','g y']",
    ));
    let before = a.player.intent();
    let view = a.view().clone();
    type_text(&mut a, "?");
    locate(&a, "[g x] │");
    type_text(&mut a, "gxg y");
    locate(&a, "F9, g y");
    locate(&a, "1 match");
    press(&mut a, KeyCode::Esc);
    type_text(&mut a, "gxg then y");
    locate(&a, "F9, g y");
    press(&mut a, KeyCode::Esc);
    click(&mut a, "Action or key");
    type_text(&mut a, "Ctrl+Q");
    locate(&a, "Play next in queue");
    for (w, h) in [(80, 24), (39, 12), (20, 10), (120, 35)] {
        a.resize(w, h);
        locate(&a, "Ctrl+Q_");
        locate(&a, "⌃Q");
    }
    a.paste("e\u{301}");
    locate(&a, "No matches");
    press(&mut a, KeyCode::Backspace);
    locate(&a, "Play next in queue");
    ctrl(&mut a, 'c');
    assert!(matches!(a.layer, Some(Layer::ConfirmQuit(_))));
    press(&mut a, KeyCode::Esc);
    locate(&a, "Ctrl+Q_");
    press(&mut a, KeyCode::Esc);
    type_text(&mut a, "gxq ?");
    locate(&a, "q ?_");
    click(&mut a, "[×]");
    assert!(a.layer.is_none() && !a.quit);
    assert_eq!(a.player.intent(), before);
    assert_eq!(a.view(), &view);
    type_text(&mut a, "?");
    locate(&a, "Action or key");
}

#[test]
fn help_scrolls_with_keys_and_wheel_and_marks_the_focused_pane() {
    let mut a = left(39, 15);
    type_text(&mut a, "z?");
    let (x, y) = locate(&a, "›Queue");
    let start = screen(&a);
    assert!(pointer(&mut a, ScrollDown, x, y, 0));
    assert_ne!(screen(&a), start);
    press(&mut a, KeyCode::Up);
    assert_eq!(screen(&a), start);
    press(&mut a, KeyCode::PageDown);
    locate(&a, "Playback");
    press(&mut a, KeyCode::PageUp);
    assert_eq!(screen(&a), start);
    press(&mut a, KeyCode::End);
    locate(&a, "Ask to quit");
    press(&mut a, KeyCode::Home);
    assert_eq!(screen(&a), start);
    type_text(&mut a, "/queue");
    locate(&a, "Move to play next");
    press(&mut a, KeyCode::Esc);
    assert_eq!(screen(&a), start);
    type_text(&mut a, "?");
    assert!(a.layer.is_none() && a.focus == Pane::Queue);
}

#[test]
fn help_preserves_the_timeline_and_controls_in_compact_players() {
    for (w, h) in [
        (20, 10),
        (39, 15),
        (39, 16),
        (39, 41),
        (40, 20),
        (65, 23),
        (80, 20),
    ] {
        let mut a = left(w, h);
        let player = screen(&a);
        type_text(&mut a, "?");
        let help = screen(&a);
        for y in h - 4..h - 1 {
            for x in 0..w {
                // Inline controls can inherit their background from a stacked pane.
                assert_eq!(
                    help[(x, y)].symbol(),
                    player[(x, y)].symbol(),
                    "{w}x{h} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn filter_finishes_on_a_song_action_and_keeps_the_match_selected() {
    for command in ["play", "append", "next", "add"] {
        let mut a = left(120, 35);
        type_text(&mut a, "/east");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.view().filter, "east");
        assert_eq!(a.view().selected(), Some(Item::Track(2)));
        match command {
            "play" => press(&mut a, KeyCode::Enter),
            "append" => ctrl(&mut a, 'n'),
            "next" => ctrl(&mut a, 'q'),
            _ => {
                add_selection(&mut a);
                press(&mut a, KeyCode::Esc);
                assert_eq!(a.view().filter, "east");
                ctrl(&mut a, 'a');
                click(&mut a, "Bus rides");
                assert_eq!(a.view().filter, "east");
                add_selection(&mut a);
                click(&mut a, "Bus rides");
            }
        }
        assert!(a.view().filter.is_empty(), "{command}");
        assert!(a.view().rows.len() > 1);
        assert_eq!(a.view().selected(), Some(Item::Track(2)));
    }
}

#[test]
fn deep_song_match_survives_clearing_but_unavailable_songs_keep_the_filter() {
    use vibes::navigation::SearchTab;
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    let mut page = (*signed_page(true)).clone();
    page.collection = None;
    page.mix = Some(Action::MusicSearch);
    let mut row = page.rows[0].clone();
    row.item = Item::Track(14);
    row.title = "Another song".into();
    page.rows.push(row.clone());
    row.item = Item::Track(15);
    row.title = "Deep song".into();
    page.rows.push(row);
    a.show_music(page.into());
    type_text(&mut a, "/unavailable");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().filter, "unavailable");
    type_text(&mut a, "/");
    for _ in "unavailable".chars() {
        press(&mut a, KeyCode::Backspace);
    }
    type_text(&mut a, "deep");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.player.playing().track.get(), 15);
    assert!(a.view().filter.is_empty());
    assert_eq!(a.view().search_tab, SearchTab::Songs);
    assert_eq!(a.view().selected(), Some(Item::Track(15)));
}

#[test]
fn click_modifiers_mark_songs_without_playing_or_needing_a_binding() {
    let mut a = left(120, 35);
    let live = a.player.playing();
    for (name, modifiers, expected) in [
        ("East Platform", KeyModifiers::CONTROL, vec![2]),
        ("East Platform", KeyModifiers::CONTROL, vec![]),
        ("Railway Glass", KeyModifiers::SHIFT, vec![2, 3, 4, 5]),
        ("South of Dawn", KeyModifiers::CONTROL, vec![2, 4, 5]),
    ] {
        let (column, row) = locate(&a, name);
        let map = ui::render(&mut screen(&a), &a, false);
        let _ = a.mouse(
            &map,
            MouseEvent {
                kind: Down(Left),
                column,
                row,
                modifiers,
            },
            0,
        );
        assert_eq!(a.view().marks.iter().copied().collect::<Vec<_>>(), expected);
        assert_eq!(a.player.playing(), live);
    }
    ctrl(&mut a, 'n');
    assert_eq!(a.player.queue().len(), 6);
}

#[test]
fn queue_double_click_does_not_follow_a_reused_position() {
    let mut a = left(120, 35);
    click(&mut a, "Queue");
    let (x, y) = locate(&a, "02 Snow in May");
    assert!(pointer(&mut a, Down(Left), x, y, 0));
    pointer(&mut a, Up(Left), x, y, 30);
    a.player.remove(1);
    let before = a.player.intent();
    let (x, y) = locate(&a, "02 Semaphore");
    assert!(pointer(&mut a, Down(Left), x, y, 100));
    pointer(&mut a, Up(Left), x, y, 130);
    assert_eq!(a.player.intent(), before);
    assert!(pointer(&mut a, Down(Left), x, y, 200));
    assert_eq!(a.player.current(), 1);
}

#[test]
fn queue_drag_is_a_single_undoable_edit_and_cancels_on_stale_or_outside_drops() {
    for drop in ["move", "outside", "resize", "stale"] {
        let mut a = left(120, 35);
        click(&mut a, "Queue");
        let before = a.player.queue().to_vec();
        let live = a.player.intent();
        let (x, y) = locate(&a, "02 Snow in May");
        assert!(pointer(&mut a, Down(Left), x, y, 0));
        let (x, y) = locate(&a, "03 Semaphore");
        assert!(pointer(&mut a, Drag(Left), x, y, 30));
        assert_eq!(a.player.queue(), before);
        match drop {
            "outside" => {
                pointer(&mut a, Up(Left), 0, 0, 70);
            }
            "resize" => {
                a.resize(121, 35);
                pointer(&mut a, Up(Left), x, y, 70);
            }
            "stale" => {
                assert!(a.player.append(&[8]));
                pointer(&mut a, Up(Left), x, y, 70);
                assert_eq!(&a.player.queue()[..3], before);
                continue;
            }
            _ => {
                assert!(pointer(&mut a, Up(Left), x, y, 70));
                assert_eq!(a.player.queue()[2], before[1]);
                assert_eq!(a.queue_cursor, 2);
                type_text(&mut a, "u");
            }
        }
        assert_eq!(a.player.queue(), before, "{drop}");
        assert_eq!(a.player.intent(), live);
    }
}

#[test]
fn mode_hover_explains_state_and_binding_without_changing_playback() {
    for (w, h) in [(120, 35), (80, 24), (80, 23)] {
        let mut a = left(w, h);
        let before = screen(&a);
        let playing = a.player.intent();
        let (repeat, y) = locate(&a, "⇄");
        let (shuffle, _) = locate(&a, "⤨");
        let line = if h >= 24 { y - 1 } else { h - 1 };
        assert!(!pointer(&mut a, Moved, repeat, y, 0));
        assert_eq!(locate(&a, "Repeat off  ⌃U").1, line);
        assert!(!pointer(&mut a, Moved, shuffle + 1, y, 0));
        assert_eq!(locate(&a, "Shuffle off  ⌃X").1, line);
        assert!(!pointer(&mut a, Moved, repeat - 1, y, 0));
        assert_eq!(screen(&a), before);
        assert_eq!(a.player.intent(), playing);

        click(&mut a, "⇄");
        assert_eq!(locate(&a, "Repeat all  ⌃U").1, line);
        click(&mut a, "⇄");
        assert_eq!(locate(&a, "Repeat one  ⌃U").1, line);
        click(&mut a, "⤨");
        assert_eq!(locate(&a, "Shuffle on  ⌃X").1, line);
        let active = screen(&a);
        assert_eq!(active[(shuffle + 1, y)].symbol(), " ");
        assert_ne!(before[(shuffle, y)].fg, active[(shuffle, y)].fg);
        a.resize(40, 10);
        a.resize(w, h);
        let text: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
        assert!(!text.contains("Shuffle on  ⌃X"));
    }
    let mut a = left(80, 24);
    a.reconfigure(Config::parse(
        "schema_version=1\n[ui]\nnerd_font=true\n[keys]\nrepeat='F7'",
    ));
    let (x, y) = locate(&a, "󰑖");
    assert!(!pointer(&mut a, Moved, x, y, 0));
    assert_eq!(locate(&a, "Repeat off  F7").1, y - 1);
}

#[test]
fn playback_modes_follow_volume_across_resize_boundaries() {
    use vibes::playback::Repeat;
    for (plain, nerd, active) in [
        (false, false, "⇄1 ⤨ "),
        (false, true, "󰑘  󰒝 "),
        (true, false, "R1 S*"),
    ] {
        let mut a = left(120, 35);
        a.config.ui.plain = plain;
        a.config.ui.nerd_font = nerd;
        a.resize(40, 10);
        ctrl(&mut a, 'u');
        ctrl(&mut a, 'u');
        ctrl(&mut a, 'x');
        let short = if nerd { 78 } else { 70 };
        for (w, h, visible) in [
            (80, 24, true),
            (67, 24, true),
            (66, 24, false),
            (64, 23, false),
            (short, 23, true),
            (short - 1, 23, false),
            (40, 10, false),
            (80, 23, true),
            (120, 35, true),
        ] {
            a.resize(w, h);
            let (x, y) = locate(&a, "%");
            let mut mono = Buffer::empty(Rect::new(0, 0, w, h));
            ui::render(&mut mono, &a, true);
            let row: String = (0..w).map(|i| mono[(i, y)].symbol()).collect();
            if visible {
                assert!(row.contains(&format!("%   {active}")), "{row}");
                assert_eq!(locate(&a, active), (x + 4, y));
                for gap in x + 1..=x + 3 {
                    assert_eq!(mono[(gap, y)].symbol(), " ");
                    assert!(!pointer(&mut a, Down(Left), gap, y, 0));
                    assert!(!pointer(&mut a, ScrollUp, gap, y, 0));
                }
            } else {
                for label in active.split_whitespace() {
                    assert!(!row.contains(label), "{row}");
                }
                assert!(!pointer(&mut a, Down(Left), x, y, 0));
            }
            assert_eq!(a.player.volume(), 80);
            assert_eq!(a.player.repeat, Repeat::One);
            assert!(a.player.shuffled());
        }
    }
}

#[test]
fn playbar_modes_resize_and_streaming_repeat_one_restarts_the_same_song() {
    use vibes::playback::{Repeat, Status, Update};
    let mut a = left(120, 35);
    click(&mut a, "⤨");
    assert!(a.player.shuffled());
    a.resize(80, 24);
    click(&mut a, "⤨");
    assert!(!a.player.shuffled());
    click(&mut a, "⇄");
    assert_eq!(a.player.repeat, Repeat::All);
    click(&mut a, "⇄");
    assert_eq!(a.player.repeat, Repeat::One);
    click(&mut a, "⇄1");
    assert_eq!(a.player.repeat, Repeat::Off);

    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.play_music(11);
    click(&mut a, "⇄");
    a.notice.clear();
    click(&mut a, "⇄");
    assert_eq!(a.player.repeat, Repeat::One);
    let live = a.player.intent();
    a.player.apply(Update {
        levels: None,
        generation: live.generation,
        seek: live.seek,
        status: Status::Ended,
        seconds: 180,
        duration: 180,
    });
    let replay = a.player.intent();
    assert_eq!(live.entry, replay.entry);
    assert_ne!(live.generation, replay.generation);
    assert_eq!(replay.seconds, 0);
    assert!(!replay.paused);
}

fn local_library() -> App {
    use vibes::library::Library;
    let mut a = App::local(
        vec!["Alpha".into(), "Bravo".into(), "Charlie".into()],
        true,
        false,
    );
    let mut lib = Library::default();
    lib.paths = ["/a", "/b", "/c"].map(Into::into).to_vec();
    lib.queue = vec![1001, 1002, 1003];
    a.install_library(lib);
    a.resize(120, 35);
    a
}

#[test]
fn a_growing_list_keeps_the_chosen_mark_scope() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    let full = long_list(true);
    let mut first = (*full).clone();
    first.rows.truncate(20);
    a.show_music(first.into());
    a.nav.view.marks.extend([1, 2, 12]);
    type_text(&mut a, "/item 00");
    press(&mut a, KeyCode::Enter);
    click(&mut a, "matching only");
    a.refresh_music(&full, &[]);
    ctrl(&mut a, 'n');
    let tracks: Vec<_> = a
        .player
        .queue()
        .iter()
        .map(|entry| entry.track.get())
        .collect();
    assert_eq!(tracks, [1, 2]);
    assert_eq!(a.view().marked(), [12]);
}

#[test]
fn losing_the_last_matching_mark_requires_explicitly_including_hidden_songs() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    let mut page = long_list(true);
    a.show_music(page.clone());
    a.nav.view.marks.extend([2, 12]);
    type_text(&mut a, "/item 00");
    press(&mut a, KeyCode::Enter);
    click(&mut a, "matching only");
    std::sync::Arc::make_mut(&mut page).rows[1].title = "Renamed".into();
    a.refresh_music(&page, &[]);
    locate(&a, "0 matching only");
    ctrl(&mut a, 'n');
    assert!(a.player.queue().is_empty());
    press(&mut a, KeyCode::Down);
    click(&mut a, "all marked");
    ctrl(&mut a, 'n');
    assert_eq!(a.player.queue().len(), 2);
}

#[test]
fn removed_playlist_follows_the_nearest_surviving_neighbor_in_the_old_order() {
    for (selected, order, expected) in [(1, [0, 2], 1), (2, [0, 1], 1), (1, [2, 0], 0)] {
        let mut a = App::music(Config::default(), true);
        a.resize(120, 35);
        a.show_music(signed_page(false));
        a.nav.view.cursor = selected;
        refresh_playlists(&mut a, &order);
        assert_eq!(a.view().selected(), Some(Item::Playlist(expected)));
        locate(&a, "Selection moved");
        assert!(a.take_music_request().is_none());
    }
}

#[test]
fn menu_cannot_submit_a_different_group_after_a_background_refresh() {
    for action in ["Play next", "Append to queue", "Add to playlist"] {
        let mut a = signed_picker();
        press(&mut a, KeyCode::Esc);
        enable_range(&mut a);
        type_text(&mut a, "VsV");
        press(&mut a, KeyCode::F(10));
        locate(&a, "2 marked");
        let mut page = (*signed_page(true)).clone();
        page.rows.remove(0);
        a.refresh_music(&page.into(), &[]);
        assert_eq!(a.view().selected(), Some(Item::Track(12)));
        click(&mut a, action);
        assert!(a.player.queue().is_empty());
        assert!(a.layer.is_none());
        assert_eq!(a.notice, "Selection changed. Reopen menu");
    }
}

#[test]
fn queue_filter_tracks_the_same_occurrence_when_a_title_starts_matching() {
    for first in [true, false] {
        let mut a = App::music(Config::default(), true);
        a.resize(120, 35);
        a.show_music(signed_page(true));
        a.play_music(11);
        type_text(&mut a, "z/winter");
        locate(&a, "Winter sun");
        ctrl(&mut a, 'c');
        let mut page = (*signed_page(true)).clone();
        page.rows[0].title = "Winter moon".into();
        a.refresh_music(&page.into(), &[]);
        press(&mut a, KeyCode::Esc);
        a.resize(92, 29);
        if first {
            press(&mut a, KeyCode::Home);
        }
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.queue_cursor, usize::from(!first));
    }
}

#[test]
fn queue_filter_does_not_replace_a_renamed_match_under_the_cursor() {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    a.show_music(signed_page(true));
    a.play_music(11);
    type_text(&mut a, "z/winter");
    let mut page = (*signed_page(true)).clone();
    page.rows[0].title = "Winter moon".into();
    page.rows[1].title = "Spring sun".into();
    a.refresh_music(&page.into(), &[]);
    a.resize(28, 16);
    press(&mut a, KeyCode::Down);
    a.resize(120, 35);
    press(&mut a, KeyCode::Enter);
    locate(&a, "Choose again");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert!(a.layer.is_none());
    assert_eq!(a.queue_cursor, 0);
}

#[test]
fn song_menu_plays_the_filtered_row_and_clears_the_filter() {
    let mut app = local_library();
    app.nav.view.filter("Bravo".into());
    press(&mut app, KeyCode::F(10));
    locate(&app, "SONG   /   Bravo");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.player.playing().track.get(), 1002);
    assert!(!app.player.paused);
    assert!(app.view().filter.is_empty());
    assert_eq!(app.view().selected(), Some(Item::Track(1002)));
}

#[test]
fn song_menu_playlist_lifecycle_and_saved_collections() {
    let mut a = local_library();
    a.pins.info = false;
    let (x, y) = locate(&a, "Bravo");
    let before = a.view().clone();
    for kind in [Down(Right), Drag(Right), Up(Right)] {
        assert!(!pointer(&mut a, kind, x, y, 0));
    }
    assert_eq!(a.view(), &before);
    assert!(a.layer.is_none());
    click(&mut a, "Bravo");
    click(&mut a, "Menu");
    locate(&a, "SONG   /   Bravo");
    for (w, h) in [(20, 10), (40, 12), (69, 18), (120, 35)] {
        a.resize(w, h);
        let _ = screen(&a);
    }
    click(&mut a, "Liked");
    assert!(a.library.as_ref().unwrap().likes.contains(&1002));
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Favourite");
    click(&mut a, "Menu");
    click(&mut a, "Rating");
    click(&mut a, "4 of 5");
    let lib = a.library.as_ref().unwrap();
    assert!(lib.favourites.contains(&1002));
    assert_eq!(lib.ratings[&1002], 4);
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Add to playlist");
    locate(&a, "NEW LOCAL PLAYLIST");
    type_text(&mut a, "Driving");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.library.as_ref().unwrap().lists[&0].tracks, [1002]);
    click(&mut a, "Playlists");
    locate(&a, "Liked songs");
    locate(&a, "Driving");
    type_text(&mut a, "/driv");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().heading(), "Driving");
    press(&mut a, KeyCode::Esc);
    assert!(a.view().filter.is_empty());
    locate(&a, "Liked songs");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().selected(), Some(Item::Track(1002)));
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Rename");
    type_text(&mut a, " home");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().heading(), "Driving home");
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Remove from playlist");
    click(&mut a, "Remove from playlist");
    assert!(a.view().rows.is_empty());
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Delete");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.library.as_ref().unwrap().lists.len(), 1);
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Delete");
    click(&mut a, "Delete playlist");
    assert!(a.library.as_ref().unwrap().lists.is_empty());
    assert_eq!(a.view().heading(), "Local library");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.view().heading(), "Liked songs");
    assert_eq!(a.view().selected(), Some(Item::Track(1002)));
}

#[test]
fn settings_control_history_speed_and_timer() {
    use vibes::playback::Status;
    let mut a = local_library();
    a.player.status = Status::Playing;
    a.player.paused = false;
    assert!(!a.library.as_mut().unwrap().observe(&a.player));
    click(&mut a, "Menu");
    click(&mut a, "Settings");
    click(&mut a, "Record history");
    locate(&a, "Record history   /   On");
    assert!(a.library.as_mut().unwrap().observe(&a.player));
    assert!(!a.library.as_mut().unwrap().observe(&a.player));
    click(&mut a, "Volume normalization");
    assert!(a.player.intent().normalize);
    locate(&a, "Volume normalization   /   On");
    click(&mut a, "Speed");
    locate(&a, "Speed   /   110%");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.player.intent().speed, 125);
    locate(&a, "Speed   /   125%");
    click(&mut a, "Sleep timer");
    locate(&a, "Sleep timer   /   5 min");
    click(&mut a, "Sleep timer");
    locate(&a, "Sleep timer   /   15 min");
    let deadline = a.sleep.unwrap();
    a.expire_sleep(deadline - std::time::Duration::from_secs(1));
    assert!(!a.player.paused);
    a.expire_sleep(deadline);
    assert!(a.player.paused && a.sleep.is_none());
    locate(&a, "Sleep timer   /   Off");
    press(&mut a, KeyCode::Esc);
    click(&mut a, "Menu");
    click(&mut a, "Listening statistics");
    locate(&a, "1 play");
    press(&mut a, KeyCode::Esc);
    click(&mut a, "Menu");
    click(&mut a, "Settings");
    click(&mut a, "Clear listening history");
    click(&mut a, "Clear history");
    assert!(a.library.as_ref().unwrap().history.is_empty());
}

#[test]
fn settings_cycle_in_place_and_wrap_without_moving_focus() {
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Settings");
    locate(&a, "Theme   /   Terminal theme");
    click(&mut a, "Theme");
    locate(&a, "Theme   /   Vibes Rosé");
    for theme in Theme::PRESETS.into_iter().skip(1).chain([Theme::Terminal]) {
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.theme(), theme);
        locate(&a, theme.name(false));
    }
    let speed = locate(&a, "Speed   /");
    for percent in [110, 125, 150, 175, 200, 50, 75, 90, 100] {
        click(&mut a, "Speed   /");
        assert_eq!(locate(&a, &format!("Speed   /   {percent}%")), speed);
        assert_eq!(a.player.intent().speed, percent);
    }
    click(&mut a, "Sleep timer");
    for value in ["15 min", "30 min", "45 min", "60 min", "90 min", "Off"] {
        press(&mut a, KeyCode::Enter);
        locate(&a, &format!("Sleep timer   /   {value}"));
    }
    assert!(a.sleep.is_none());
    click(&mut a, "Quality");
    locate(&a, "Quality   /   Data saver");
    a.resize(40, 20);
    locate(&a, "Quality   /   Data saver");
    a.resize(40, 10);
    press(&mut a, KeyCode::Enter);
    locate(&a, "Quality   /   Best");
    assert!(!a.data_saver);
    press(&mut a, KeyCode::Up);
    press(&mut a, KeyCode::Enter);
    locate(&a, "Volume normalization   /   On");
    press(&mut a, KeyCode::Enter);
    locate(&a, "Volume normalization   /   Off");
    a.config.ui.plain = true;
    a.resize(20, 10);
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    locate(&a, "Quality / Saver");
    click(&mut a, "[x]");
    assert!(a.layer.is_none());

    a.resize(80, 24);
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Settings");
    click(&mut a, "Reload configuration");
    assert!(a.reload);
    a.reconfigure(Config::parse("schema_version=1\n[ui]\ntheme='cassis'"));
    locate(&a, "Theme   /   Vibes Cassis");
    press(&mut a, KeyCode::Esc);
    assert!(a.layer.is_none());
}

#[test]
fn settings_show_confirmed_device_options_and_use_them_for_the_next_click() {
    use vibes::app::music::{ListeningOptions, MusicRequest};
    let mut a = App::music(Config::default(), true);
    a.resize(80, 24);
    let mut options = ListeningOptions::default();
    a.streaming_library(false, Some(options));
    press(&mut a, KeyCode::F(10));
    click(&mut a, "Settings");
    click(&mut a, "Save queue on device   /   Off");
    assert_eq!(a.take_music_request(), Some(MusicRequest::SaveQueue(true)));
    locate(&a, "Save queue on device   /   Off");
    options.queue = true;
    a.streaming_library(false, Some(options));
    locate(&a, "Save queue on device   /   On");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.take_music_request(), Some(MusicRequest::SaveQueue(false)));
    options.queue = false;
    a.streaming_library(false, Some(options));
    click(&mut a, "Record history on device   /   Off");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::RecordHistory(true))
    );
    options.record = true;
    a.streaming_library(false, Some(options));
    click(&mut a, "Record history on device   /   On");
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::RecordHistory(false))
    );
    a.streaming_library(false, None);
    press(&mut a, KeyCode::Enter);
    assert!(a.take_music_request().is_none());
}

#[test]
fn hidden_marks_count_distinct_tracks_across_word_boundaries() {
    let mut a = App::default();
    let view = &mut a.nav.view;
    view.rows = vec![
        Item::Track(63),
        Item::Track(63),
        Item::Track(u16::MAX),
        Item::More,
    ];
    view.marks.extend([63, 64, u16::MAX]);
    assert_eq!(view.hidden(), 1);
    view.rows.push(Item::Track(64));
    assert_eq!(view.hidden(), 0);
    view.rows.clear();
    assert_eq!(view.hidden(), 3);
}

#[test]
fn marked_queue_edits_follow_the_displayed_sort_with_and_without_hidden_songs() {
    use vibes::navigation::{SortBy, Tags};
    for matches_only in [false, true] {
        let mut a = local_library();
        a.nav.view.set_tags(
            [70, 23, 45]
                .map(|duration| Tags {
                    duration: Some(duration),
                    ..Default::default()
                })
                .into(),
        );
        a.nav.view.set_sort(Some(SortBy::Duration));
        a.nav.view.marks.extend([1001, 1002, 1003]);
        type_text(&mut a, "/l");
        press(&mut a, KeyCode::Enter);
        assert_eq!(a.view().rows, [Item::Track(1003), Item::Track(1001)]);
        if matches_only {
            click(&mut a, "matching only");
        }
        ctrl(&mut a, 'n');
        let appended: Vec<_> = a.player.queue()[3..]
            .iter()
            .map(|e| e.track.get())
            .collect();
        if matches_only {
            assert_eq!(appended, [1003, 1001]);
        } else {
            assert_eq!(appended, [1002, 1003, 1001]);
        }
    }
}

#[test]
fn sort_menu_preserves_anchor_and_uses_local_tags() {
    use vibes::navigation::Tags;
    let mut a = local_library();
    a.nav.view.set_tags(
        vec![
            Tags {
                artist: "Z".into(),
                album: "A".into(),
                duration: Some(70),
            },
            Tags {
                artist: "B".into(),
                album: "Y".into(),
                duration: Some(23),
            },
            Tags::default(),
        ]
        .into(),
    );
    for (name, first) in [
        ("Artist", 1002),
        ("Album", 1001),
        ("Duration", 1002),
        ("Original order", 1001),
    ] {
        press(&mut a, KeyCode::F(10));
        click(&mut a, "Sort by");
        click(&mut a, name);
        assert_eq!(a.view().rows.first(), Some(&Item::Track(first)));
        assert_eq!(a.view().selected(), Some(Item::Track(1001)));
    }
}

#[test]
fn settings_follow_the_active_playback_source() {
    for (mut app, direct, timer) in [
        (App::music(Config::default(), true), true, true),
        (App::music(Config::default(), false), false, false),
        (App::spotify(Config::default()), false, true),
    ] {
        app.resize(120, 35);
        press(&mut app, KeyCode::F(10));
        click(&mut app, "Settings");
        let labels: String = screen(&app).content.iter().map(|c| c.symbol()).collect();
        assert_eq!(labels.contains("Sleep timer"), timer);
        assert_eq!(labels.contains("Quality"), direct);
        assert_eq!(labels.contains("Speed"), direct);
        assert_eq!(labels.contains("Volume normalization"), direct);
        assert!(!labels.contains("Record history"));
        if direct {
            click(&mut app, "Quality");
            assert!(app.data_saver);
        }
    }
}

#[test]
fn streaming_library_menu_requires_the_matching_capabilities() {
    use vibes::app::music::{ListeningOptions, MusicRequest};
    for direct in [true, false] {
        let mut app = App::music(Config::default(), direct);
        app.resize(120, 35);
        app.show_music(signed_page(false));
        press(&mut app, KeyCode::F(10));
        let labels: String = screen(&app).content.iter().map(|c| c.symbol()).collect();
        assert!(!labels.contains("Liked Songs") && !labels.contains("Listening history"));
        press(&mut app, KeyCode::Esc);
        app.streaming_library(
            true,
            Some(ListeningOptions {
                queue: false,
                record: false,
                history: false,
            }),
        );
        press(&mut app, KeyCode::F(10));
        let labels: String = screen(&app).content.iter().map(|c| c.symbol()).collect();
        assert_eq!(labels.contains("Listening history"), direct);
        click(&mut app, "Liked Songs");
        assert_eq!(app.take_music_request(), Some(MusicRequest::LikedSongs));
        press(&mut app, KeyCode::F(10));
        click(&mut app, "Settings");
        let labels: String = screen(&app).content.iter().map(|c| c.symbol()).collect();
        assert_eq!(labels.contains("Save queue"), direct);
        assert_eq!(labels.contains("Record history"), direct);
        if direct {
            click(&mut app, "Save queue");
            assert_eq!(
                app.take_music_request(),
                Some(MusicRequest::SaveQueue(true))
            );
        }
    }
}

#[test]
fn cli_picker_requires_a_writable_idle_ui_and_freezes_the_playing_song() {
    use vibes::{app::music::MusicRequest, playback::Status};
    let mut a = App::music(Config::default(), true);
    a.resize(100, 30);
    a.show_music(signed_page(false));
    a.show_music(signed_page(true));
    ctrl(&mut a, 'a');
    assert!(a.notice.contains("Read-only") && a.layer.is_none());
    assert!(a.take_music_request().is_none());
    assert!(!a.open_playing_playlist());
    a.enable_public_comments();
    assert!(!a.open_playing_playlist());
    a.play_music(12);
    a.player.status = Status::Paused;
    a.player.paused = true;
    type_text(&mut a, "/winter");
    assert!(!a.open_playing_playlist());
    press(&mut a, KeyCode::Esc);
    assert!(a.open_playing_playlist());
    assert!(!a.open_playing_playlist());
    assert!(a.take_music_request().is_none());
    a.player.skip(1);
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        a.take_music_request(),
        Some(MusicRequest::Add {
            collection: 0,
            index: 0,
            tracks: vec![12],
            from_playback: true
        })
    );
}

#[test]
fn playlist_removal_targets_the_selected_song_in_an_editable_playlist_only() {
    use vibes::app::music::MusicRequest;
    for mode in ["edit", "readonly", "mix"] {
        let mut a = App::music(Config::default(), true);
        a.resize(120, 35);
        if mode != "readonly" {
            a.enable_public_comments();
        }
        let mut page = signed_page(true);
        if mode == "mix" {
            std::sync::Arc::make_mut(&mut page).mix = Some(Action::Radio);
        }
        a.show_music(page);
        click(&mut a, "Winter sun");
        press(&mut a, KeyCode::F(10));
        locate(&a, "SONG   /   Winter sun");
        if mode == "edit" {
            click(&mut a, "Remove from playlist");
            assert_eq!(
                a.take_music_request(),
                Some(MusicRequest::RemoveEntry { page: 1, track: 12 })
            );
        } else {
            let text: String = screen(&a).content.iter().map(|c| c.symbol()).collect();
            assert!(!text.contains("Remove from playlist"));
        }
    }
}
