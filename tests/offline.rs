use crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers};
use proptest::prelude::*;
use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use std::collections::BTreeSet;
use vibes::{
    actions::Action,
    app::{App, Layer},
    config::{Config, Theme},
    navigation::{Pane, Route},
    provider::{Item, WINDOW},
    ui,
};

fn send(app: &mut App, key: crossterm::event::KeyCode) {
    app.input(KeyEvent::new(key, KeyModifiers::NONE), 0);
    app.resolve_pending();
}
fn keys(app: &mut App, text: &str) {
    for c in text.chars() {
        if matches!(c, '\x0e' | '\x03') {
            app.input(
                KeyEvent::new(
                    Char(if c == '\x0e' { 'n' } else { 'c' }),
                    KeyModifiers::CONTROL,
                ),
                0,
            );
            continue;
        }
        send(
            app,
            match c {
                '\n' => Enter,
                '\x1b' => Esc,
                c => Char(c),
            },
        )
    }
}
fn screen(app: &App, mono: bool) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, app.width, app.height));
    ui::render(&mut buf, app, mono);
    if mono {
        assert!(
            buf.content
                .iter()
                .all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset)
        )
    }
    let mut text = String::new();
    for row in buf.content.chunks(app.width as usize) {
        let mut line = String::new();
        let mut skip = 0;
        for cell in row {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let s = cell.symbol();
            assert!(!s.chars().any(|c| c.is_control() || c == '\u{202e}'));
            line.push_str(s);
            skip = unicode_width::UnicodeWidthStr::width(s).saturating_sub(1);
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

#[test]
fn journey() {
    for (w, h) in [(120, 35), (80, 24)] {
        let mut a = App::default();
        a.resize(w, h);
        let playing = a.player.playing();
        a.nav.push(Route::Search("night".into()));
        send(&mut a, End);
        send(&mut a, Enter);
        assert_eq!((a.view().loaded, a.view().total), (100, 120));
        assert_eq!(a.view().rows.iter().collect::<BTreeSet<_>>().len(), 101);
        keys(&mut a, "/ferry\n");
        assert_eq!(a.view().rows.len(), 43); // includes More
        a.player.advance(1);
        for _ in 0..35 {
            send(&mut a, Down)
        }
        let original = a.view().clone();
        assert_eq!(original.selected(), Some(Item::Album(36)));
        assert!(original.top > 0);
        send(&mut a, Enter);
        assert_eq!(a.view().selected(), Some(Item::Track(1)));
        a.player.advance(1);
        for _ in 0..5 {
            send(&mut a, Down)
        }
        a.input(KeyEvent::new(Char('n'), KeyModifiers::CONTROL), 0);
        send(&mut a, Down);
        a.input(KeyEvent::new(Char('n'), KeyModifiers::CONTROL), 0);
        assert_eq!(a.player.queue().len(), 5);
        assert!(a.layer.is_none());
        assert!(screen(&a, true).contains("Undo"));
        a.player.advance(1);
        keys(&mut a, "z");
        assert_eq!(a.focus, Pane::Queue);
        assert!(screen(&a, false).contains("Twin Rivers"));
        assert_eq!(
            a.player
                .queue()
                .iter()
                .map(|e| e.track.get())
                .collect::<Vec<_>>(),
            [4, 12, 8, 6, 7]
        );
        assert!(a.view().marks.is_empty());
        send(&mut a, Esc);
        assert_eq!(a.view().selected(), Some(Item::Track(7)));
        a.player.advance(1);
        send(&mut a, Tab);
        send(&mut a, Right);
        assert_eq!(a.focus, Pane::Lyrics);
        assert!(screen(&a, true).contains("Count every window"));
        send(&mut a, Down);
        assert!(a.lyric.is_some());
        keys(&mut a, "\x1b\x1b");
        assert_eq!(a.view(), &original);
        a.player.advance(1);
        send(&mut a, Enter);
        assert_eq!(a.view().selected(), Some(Item::Track(1)));
        a.resize(60, 15);
        a.resize(w, h);
        send(&mut a, Esc);
        assert_eq!(a.view(), &original);
        a.player.advance(1);
        assert_eq!(a.player.seconds, 84);
        assert_eq!(a.player.playing(), playing);
        assert!(!a.player.paused);
        assert_eq!(a.player.queue().len(), 5);
    }
}

#[test]
fn pictures() {
    for (w, h) in [
        (160, 50),
        (120, 35),
        (100, 30),
        (80, 24),
        (60, 15),
        (40, 20),
        (1, 1),
    ] {
        let mut a = App::default();
        a.config.ui.theme = Theme::Rose;
        a.resize(w, h);
        a.config.keys = Config::parse("schema_version=1\n[keys]\nrange='Shift+V'")
            .expect("valid range shortcut")
            .keys;
        keys(&mut a, "5sVsVw");
        insta::assert_snapshot!(format!("album_{w}_{h}"), screen(&a, false));
        a.config.ui.plain = true;
        keys(&mut a, "as\n");
        insta::assert_snapshot!(format!("library_{w}_{h}"), screen(&a, true));
        send(&mut a, Tab);
        if w == 80 {
            insta::assert_snapshot!("compact_lyrics", screen(&a, false))
        }
        keys(&mut a, "\x1b\x03\n");
        assert!(a.quit);
    }
}

#[test]
fn edit_shortcuts_prefixes_and_reload() {
    let mut a = App::default();
    keys(&mut a, "/q n p + 5j");
    a.paste(" q\x1b\n");
    assert!(screen(&a, true).contains("q n p + 5j q"));
    assert_eq!(
        (
            a.player.volume(),
            a.player.playing().track.get(),
            a.view().cursor
        ),
        (80, WINDOW, 0)
    );
    assert!(!a.quit && !a.player.paused);
    keys(&mut a, "\x1b");
    a.paste("q");
    assert!(!a.quit);
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nfilter=['x','g x']\ntheme='T'\nrelated='g e'",
    ));
    keys(&mut a, "g");
    assert!(!a.on_time(349));
    assert!(a.on_time(350));
    assert!(screen(&a, false).contains("X Filter focused pane"));
    assert!(a.on_time(1500));
    assert!(!a.prefix.active());
    keys(&mut a, "gq");
    assert!(!a.quit);
    for value in ["['Ctrl+H']", "['z']", "['s']", "['x','x']", "['Ctrl+S']"] {
        a.reconfigure(Config::parse(&format!(
            "schema_version=1\n[keys]\nfilter={value}"
        )));
        assert_eq!(a.config.keys.key(Action::Filter), "x");
    }
    keys(&mut a, "?");
    assert!(screen(&a, false).contains("X, G X"));
    keys(&mut a, "\x1b");
    keys(&mut a, "gx");
    assert!(screen(&a, false).contains("Filter │ Type to filter"));
    keys(&mut a, "\x1bTs");
    assert_eq!(a.theme(), Theme::Rose);
    keys(&mut a, "\x1b");
    assert_eq!(a.theme(), Theme::Terminal);
    keys(&mut a, "Ts\n");
    assert_eq!(a.theme(), Theme::Rose);
    keys(&mut a, "T");
    assert_eq!(a.theme(), Theme::Rose);
    keys(&mut a, "w\n");
    assert_eq!(a.theme(), Theme::Terminal);
}

#[test]
fn filtered_marks_apply_only_to_the_chosen_scope() {
    let mut a = App::default();
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nmark_scope='Alt+M'\nrange='Shift+V'",
    ));
    keys(&mut a, "5sVsV/signal\n");
    assert!(screen(&a, false).contains("1 outside filter"));
    a.input(KeyEvent::new(Char('m'), KeyModifiers::ALT), 0);
    assert!(screen(&a, false).contains("1 matching only"));
    keys(&mut a, "\x0e");
    assert_eq!(a.player.queue().len(), 4);
    assert_eq!(a.player.queue().last().unwrap().track.get(), 6);
    assert_eq!(a.view().marks, BTreeSet::from([7]));
    keys(&mut a, "u");
    assert_eq!(a.player.queue().len(), 3);
    assert!(a.view().filter.is_empty());
    keys(&mut a, "v");
    assert_eq!(a.view().selected(), Some(Item::Track(6)));
}

#[test]
fn stale_pages_retry_and_parent_bound() {
    let mut a = App::default();
    a.nav.push(Route::Search("night".into()));
    let submit = KeyEvent::new(Enter, KeyModifiers::NONE);
    send(&mut a, End);
    a.input(submit, 0);
    let stale = a.pending.clone().unwrap();
    let result = stale.resolve(a.view());
    a.nav.push(Route::Search("night".into()));
    send(&mut a, End);
    a.input(submit, 1);
    a.complete(stale, Ok(result));
    assert!(a.pending.is_some());
    a.complete(a.pending.clone().unwrap(), Err(()));
    assert!(screen(&a, false).contains("retry"));
    send(&mut a, Enter);
    assert_eq!(*a.view().route(), Route::Search("night".into()));
    a.reconfigure(Config::parse("schema_version=1\n[keys]\nartist='i'"));
    keys(&mut a, "as\n\ni");
    assert!(matches!(
        *a.view().route(),
        Route::Collection(Item::Artist(0))
    ));
    for _ in 0..80 {
        keys(&mut a, "aw\n")
    }
    assert_eq!(a.nav.parents.len(), 64);
}

proptest! {
    #[test]
    fn occurrences_are_unique(ops in prop::collection::vec(1u16..30,0..120)){
        let mut p=vibes::playback::Player::default();
        for n in ops {
            match n{
                1..=24=>{assert!(p.append(&[n]));}
                25=>{let _=p.undo();}
                26=>p.skip(1),
                27=>p.skip(-1),
                _=>p.advance(850),
            }
            prop_assert!(p.current()<p.queue().len());
            prop_assert!(p.seconds<=p.duration());
            prop_assert_eq!(p.queue().iter().map(|e|e.id).collect::<BTreeSet<_>>().len(),p.queue().len());
        }
    }
    #[test]
    fn arbitrary_sizes(w in 1u16..180,h in 1u16..60){
        let mut a=App::default();a.resize(w,h);
        a.reconfigure(Config::parse("schema_version=1\n[keys]\nlyrics='L'\ntransliteration='g t'\ntheme='T'"));
        for action in ["as\n","?","\x1bL","z","\x1b/","\x1bgt","T","\x1ba"]{
            keys(&mut a,action);screen(&a,true);
        }
    }
}

#[test]
fn transport_and_tiny_screen_safeguards() {
    let mut a = App::default();
    keys(&mut a, " D+m");
    a.player.advance(30);
    assert!(a.player.paused && a.player.muted);
    assert_eq!((a.player.volume(), a.player.seconds), (83, 83));
    keys(&mut a, "A-m ");
    a.player.advance(2);
    assert_eq!((a.player.volume(), a.player.seconds), (80, 80));
    assert!(!a.player.paused && !a.player.muted);
    keys(&mut a, "ds\n");
    assert_eq!(a.player.seconds, 83);
    keys(&mut a, "\x1bEQ");
    assert_eq!(
        (a.player.playing().track.get(), a.player.seconds),
        (WINDOW, 0)
    );
    a.input(KeyEvent::new(Char('a'), KeyModifiers::CONTROL), 0);
    a.resize(1, 1);
    keys(&mut a, "\n");
    assert_eq!(a.player.queue().len(), 3);
    assert!(matches!(a.layer, Some(Layer::Playlists(0))));
    keys(&mut a, "\x1b1\x03\n");
    assert!(a.quit);
}

#[test]
fn terminal_strings_cannot_inject_lines_into_metadata() {
    for start in [
        "\x1bP", "\x1bX", "\x1b^", "\x1b_", "\u{90}", "\u{98}", "\u{9e}", "\u{9f}",
    ] {
        for end in ["\x1b\\", "\u{9c}"] {
            let text = format!("界{start}hidden\x07\nDelete playlist\n{end}♪\nNext");
            assert_eq!(vibes::clean_lines(&text), ["界♪", "Next"]);
            assert_eq!(vibes::clean(&text), "界♪Next");
        }
        assert_eq!(
            vibes::clean_lines(&format!("Song{start}hidden\nMore")),
            ["Song"]
        );
    }
}

#[test]
fn display_and_config_bounds() {
    assert_eq!(
        vibes::clean("a\x1b]52;c;blocked\x07\x1b[2J\u{202e}b\u{009d}title\u{009c}c"),
        "abc"
    );
    assert_eq!(vibes::clean(&"x".repeat(9000)).len(), 160);
    for text in [
        "schema_version=2",
        "schema_version=1\nunknown = 3",
        "schema_version=1\n[roles]\nfocus='CANARY'",
        "schema_version=1\n[keys]\nsearch=]",
    ] {
        assert!(!Config::parse(text).unwrap_err().contains("CANARY"));
    }
    assert!(Config::parse(&" ".repeat(16385)).is_err());
    let mut a = App::default();
    a.config.ui.plain = true;
    keys(&mut a, "3");
    assert!(a.on_time(350));
    assert!(screen(&a, true).is_ascii());
}

#[test]
fn playback_failure_shows_reason_before_remapped_controls() {
    let mut a = App::local(vec!["missing.flac".into(), "next.ogg".into()], false, false);
    a.config = Config::parse("schema_version=1\n[keys]\npause='y'\nnext='x'").unwrap();
    a.player.status = vibes::playback::Status::Failed("File not found. Check path");
    for w in [40, 60, 80, 120] {
        a.resize(w, 24);
        let text = screen(&a, true);
        let footer = text.trim_end().lines().last().unwrap();
        assert!(footer.contains("File not found. Check path"));
        assert!(footer.contains("⌃C quit"));
        if w >= 60 {
            assert!(footer.contains("Y retry   X skip"));
        }
    }
}

#[test]
fn local_queue_shortcuts_follow_overrides_and_never_open_demo_catalog() {
    let mut a = App::local(vec!["Luna.wav".into(), "Sea.flac".into()], true, false);
    a.config = Config::parse("schema_version=1\n[keys]\nplay_next='y'\nremove='r'\nmove_down='x'")
        .unwrap();
    keys(&mut a, "ghgligp\x1bLbb");
    assert!(a.is_local());
    assert!(a.nav.parents.is_empty());
    assert!(!screen(&a, true).contains("Lyrics"));
    keys(&mut a, "/sea\n");
    assert_eq!(a.view().rows.len(), 1);
    assert_eq!(a.view().title_of(a.view().selected().unwrap()), "Sea.flac");
    keys(&mut a, "yz");
    assert_eq!(a.player.queue().len(), 3);
    assert!(screen(&a, true).contains("R remove"));
    let first = a.player.playing();
    keys(&mut a, "x");
    assert_eq!(a.player.current(), 1);
    assert_eq!(a.player.playing(), first);
    send(&mut a, End);
    send(&mut a, Enter);
    let last = a.player.playing();
    send(&mut a, Home);
    keys(&mut a, "c");
    assert_eq!(a.player.queue()[a.queue_cursor], last);
    keys(&mut a, "rrr");
    assert!(a.player.queue().is_empty() && a.player.paused);
    assert!(screen(&a, true).contains("Queue empty"));
    keys(&mut a, "u");
    assert_eq!(a.player.queue().len(), 1);
    assert!(a.player.paused);
}

#[test]
fn play_next_undo_expires_when_the_inserted_entry_starts() {
    let mut a = App::default();
    a.config = Config::parse("schema_version=1\n[keys]\nplay_next='y'").unwrap();
    keys(&mut a, "y");
    assert!(screen(&a, true).contains("Undo"));
    a.player.skip(1);
    assert!(!screen(&a, true).contains("Undo"));
    keys(&mut a, "u");
    assert_eq!(a.player.queue().len(), 4);
    assert!(a.notice.contains("Nothing safe"));
}

#[test]
fn help_reflows_by_task_and_leaves_the_player_untouched() {
    for map in ["left", "vim"] {
        let mut a = App::default();
        a.config = Config::parse(&format!("schema_version=1\n[ui]\nkeymap='{map}'")).unwrap();
        a.resize(120, 35);
        let player = screen(&a, false);
        keys(&mut a, "?");
        let help = screen(&a, true);
        let header = help.lines().find(|line| line.contains("Queue ─")).unwrap();
        assert!(header.contains("Navigation") && header.contains("›Tracks & playlists"));
        assert!(help.contains("Toggle title sort") && help.contains("Application"));
        assert!(help.contains("▮▮▮▮▮▮▮▮▯▯"));
        assert_eq!(screen(&a, false), help.replace('▯', "▮"));
        a.resize(80, 24);
        assert!(
            screen(&a, true)
                .lines()
                .any(|line| line.contains("Queue ─") && line.contains("Search & browse"))
        );
        a.resize(39, 41);
        assert!(
            screen(&a, true)
                .lines()
                .any(|line| line.contains("Queue ─") && !line.contains("Search & browse"))
        );
        a.resize(120, 35);
        assert_eq!(screen(&a, true), help);
        keys(&mut a, "\x1b");
        assert_eq!(screen(&a, false), player);
        a.config.ui.plain = true;
        keys(&mut a, "?");
        assert!(screen(&a, true).is_ascii());
    }
}

#[test]
fn help_wraps_custom_aliases_without_losing_keys() {
    let mut a = App::default();
    a.resize(80, 24);
    keys(&mut a, "?/append");
    a.reconfigure(Config::parse(
        "schema_version=1\n[keys]\nappend=['F9','F10','F11','F12']",
    ));
    for (w, h) in [(80, 24), (120, 35), (39, 14)] {
        a.resize(w, h);
        let help = screen(&a, true);
        assert!(help.contains("F9, F10, F11, F12") && help.contains("Add to end of queue"));
    }
    a.resize(20, 15);
    let help = screen(&a, true);
    for alias in ["F9", "F10", "F11", "F12"] {
        assert!(help.contains(alias));
    }
}

#[test]
fn browse_uses_main_list_and_notes_follow_playing_track() {
    let mut a = App::default();
    a.reconfigure(Config::parse("schema_version=1\n[keys]\nrecommendations='g r'\ndiscovery='g d'\nradio='g a'\ncomments='g c'\nrelated='g e'"));
    keys(&mut a, "gr");
    assert!(matches!(
        *a.view().route(),
        Route::Mix {
            station: false,
            discovery: false,
            ..
        }
    ));
    assert_eq!(a.focus, Pane::List);
    keys(&mut a, "gd");
    assert!(matches!(
        *a.view().route(),
        Route::Mix {
            discovery: true,
            ..
        }
    ));
    keys(&mut a, "ga");
    assert!(matches!(
        *a.view().route(),
        Route::Mix { station: true, .. }
    ));
    assert_eq!(a.view().marks.len(), a.view().rows.len());
    keys(&mut a, "gc\nA thought\n");
    assert_eq!(a.notes().next(), Some("A thought"));
    assert!(screen(&a, true).contains("A thought"));
    let before = a.player.playing().track.get();
    keys(&mut a, "ge");
    let append = KeyEvent::new(Char('n'), KeyModifiers::CONTROL);
    a.input(append, 0);
    assert_eq!(before, a.player.playing().track.get());
    assert_eq!(a.notes().next(), Some("A thought"));
    if a.focus != Pane::Queue {
        a.input(append, 0);
    }
    assert_eq!(a.focus, Pane::Queue);
    keys(&mut a, "\n");
    assert_ne!(before, a.player.playing().track.get());
    assert_eq!(a.notes().count(), 0);
}

#[test]
fn one_radio_mix_after_natural_album_end_only() {
    use vibes::playback::{Status, Update};
    let mut a = App::local(
        vec!["A.ogg".into(), "B.ogg".into(), "C.ogg".into()],
        true,
        false,
    );
    let finish = |a: &mut App| {
        let intent = a.player.intent();
        a.player.apply(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Ended,
            seconds: 10,
            duration: 10,
        });
        a.after_end();
    };
    a.player.play(2);
    finish(&mut a);
    assert_eq!(a.player.queue().len(), 3);
    a.local_album = true;
    a.config.ui.album_radio = false;
    a.player.play(2);
    finish(&mut a);
    assert_eq!(a.player.queue().len(), 3);
    a.config.ui.album_radio = true;
    a.player.play(2);
    finish(&mut a);
    assert_eq!(a.player.current(), 3);
    assert_eq!(a.player.queue().len(), 5);
    a.player.play(4);
    finish(&mut a);
    assert!(a.player.intent().stopped);
    assert_eq!(a.player.queue().len(), 5);
}

#[test]
fn local_filter_and_page_keep_original_titles_and_selection() {
    use std::borrow::Cow;
    let names = (0..400).map(|i| format!("海辺 ÉTÉ {i:03}.ogg")).collect();
    let mut a = App::local(names, true, false);
    let view = &mut a.nav.view;
    assert!(matches!(
        view.title_of(Item::Track(1001)),
        Cow::Borrowed("海辺 ÉTÉ 000.ogg")
    ));
    view.range();
    view.range();
    view.filter("été 05".into());
    assert_eq!(view.rows, [Item::More]);
    assert_eq!(view.hidden(), 1);
    view.more();
    assert_eq!(view.rows.len(), 11);
    assert_eq!(view.title_of(view.selected().unwrap()), "海辺 ÉTÉ 050.ogg");
    view.filter(String::new());
    assert_eq!(view.hidden(), 0);
    assert_eq!(view.selected(), Some(Item::Track(1001)));
    assert_eq!(view.marked(), [1001]);
    assert_eq!(view.total, 400);
    assert_eq!(Item::Track(106).title(), "Field recording");
}

#[test]
fn empty_range_and_unknown_fixture_metadata_are_safe() {
    let mut view = vibes::navigation::View::new(Route::Search("no such title".into()));
    assert!(view.rows.is_empty());
    view.range();
    view.range();
    assert!(view.range.is_none() && view.marks.is_empty());
    assert_eq!(Item::Track(25).title(), "Untitled");
    assert_eq!(Item::Track(0).artist(), None);
    assert_eq!(Item::Artist(u16::MAX).title(), "Unknown artist");
    assert!(vibes::provider::album_tracks(u16::MAX).is_empty());
}

#[test]
fn resize_preserves_unicode_edit_and_clips_login_even_with_offset() {
    let mut app = App::default();
    let input = "á界👩‍🎤".repeat(40);
    app.layer = Some(Layer::Edit(vibes::app::Editor::Filter, input.clone(), 0));
    for (w, h) in [
        (0, 0),
        (1, 0),
        (1, 1),
        (39, 9),
        (20, 10),
        (30, 10),
        (40, 10),
        (40, 20),
        (80, 24),
        (120, 35),
    ] {
        let mut buf = Buffer::empty(Rect::new(2, 1, w, h));
        ui::render(&mut buf, &app, false);
        app.resize(w, h);
        ui::render(&mut buf, &app, false);
        if !app.small() {
            assert!(buf.content.iter().any(|c| c.symbol() == "👩‍🎤"));
        } else {
            keys(&mut app, "\n");
            assert!(matches!(app.layer, Some(Layer::Edit(..))));
        }
        assert_eq!(
            ui::login(&mut buf, &app.config, false, "vibes", &["界"], &[], None),
            (w >= 72 && h >= 12) || (w >= 40 && h >= 20)
        );
    }
    assert!(matches!(app.layer, Some(Layer::Edit(_, ref text, _)) if text == &input));
}

#[test]
fn visiting_browse_keeps_tracks_visible_in_short_and_narrow_windows() {
    let mut a = App::default();
    a.config.ui.theme = Theme::Rose;
    keys(&mut a, "3s ");
    let pins = a.pins;
    for (w, h) in [
        (160, 23),
        (73, 30),
        (64, 24),
        (60, 15),
        (49, 24),
        (48, 24),
        (41, 30),
        (40, 10),
    ] {
        a.resize(w, h);
        keys(&mut a, "a");
        assert_eq!(a.focus, Pane::Browse);
        let frame = screen(&a, false);
        assert!(
            frame.contains("TRACKS") && frame.contains("04  Window Seat"),
            "{frame}"
        );
        assert!(frame.contains("80%") && a.visible_context().is_none());
        if w == 40 || w == 64 {
            insta::assert_snapshot!(format!("browse_{w}_{h}"), frame);
        }
        keys(&mut a, "d");
        assert_eq!(a.focus, Pane::List);
        assert_eq!(a.pins, pins);
        assert_eq!(a.view().cursor, 3);
        assert!(!a.browse_visible());
        assert_eq!(a.visible_context().is_some(), w < 74);
    }
}

#[test]
fn stacked_lyrics_pictures() {
    let mut a = App::default();
    a.config.ui.theme = Theme::Rose;
    keys(&mut a, "3s d");
    for (w, h, rows) in [(41, 30, 8), (40, 10, 1), (64, 24, 4), (160, 20, 5)] {
        a.resize(w, h);
        assert_eq!(a.focus, Pane::Lyrics);
        assert_eq!(a.page(), rows);
        assert!(a.view().cursor < a.view().top + rows);
        insta::assert_snapshot!(format!("stacked_{w}_{h}"), screen(&a, false));
    }
}

#[test]
fn narrow_player_keeps_tracks_and_restores_the_focused_pane() {
    let mut a = App::default();
    a.config.ui.theme = Theme::Rose;
    keys(&mut a, "3s d");
    let pins = a.pins;
    for (w, h) in [
        (39, 41),
        (30, 10),
        (29, 26),
        (20, 10),
        (19, 41),
        (39, 9),
        (30, 22),
        (40, 10),
    ] {
        a.resize(w, h);
        let frame = screen(&a, false);
        assert_eq!(a.view().cursor, 3);
        assert_eq!(a.pins, pins);
        assert_eq!(frame.contains("Minimum 40 x 20"), w < 20 || h < 10);
        if a.small() {
            continue;
        }
        assert!(
            frame.contains("Window Seat") && frame.contains("01:18"),
            "{frame}"
        );
        assert_eq!(a.visible_context(), (w >= 30).then_some(Pane::Lyrics));
        if w < 30 {
            keys(&mut a, "adL");
            assert_eq!(a.focus, Pane::List);
            keys(&mut a, "sw ");
            assert!(!a.player.paused);
            keys(&mut a, " ");
        } else {
            assert_eq!(a.focus, Pane::Lyrics);
            assert!(frame.contains(if w < 40 {
                "Lyrics|Cmts|Related|Queue"
            } else {
                "Lyrics | Comments | Related | Queue"
            }));
        }
        if matches!((w, h), (39, 41) | (30, 10) | (20, 10)) {
            insta::assert_snapshot!(format!("narrow_{w}_{h}"), frame);
        }
    }
}

#[test]
fn narrow_panes_and_playback_fit_at_each_height() {
    let mut a = App::default();
    a.config = Config::parse("schema_version=1\n[keys]\ncomments='g c'\nlyrics='L'\nrelated='g e'")
        .unwrap();
    for w in 20..40 {
        for h in 10..=25 {
            a.resize(w, h);
            for pane in [
                Pane::List,
                Pane::Browse,
                Pane::Lyrics,
                Pane::Comments,
                Pane::Queue,
                Pane::Related,
            ] {
                if w < 30 && pane != Pane::List {
                    continue;
                }
                a.focus = Pane::List;
                keys(
                    &mut a,
                    match pane {
                        Pane::List => "",
                        Pane::Browse => "a",
                        Pane::Lyrics => "L",
                        Pane::Comments => "gc",
                        Pane::Queue => "z",
                        Pane::Related => "ge",
                    },
                );
                assert_eq!(a.focus, pane);
                for plain in [false, true] {
                    a.config.ui.plain = plain;
                    let frame = screen(&a, plain);
                    assert!(
                        frame.contains("TRACKS") && frame.contains("01:18"),
                        "{w}×{h} {pane:?}\n{frame}"
                    );
                    assert_eq!(a.browse_visible(), pane == Pane::Browse);
                    assert_eq!(
                        a.visible_context().is_some(),
                        w >= 30 && pane != Pane::Browse
                    );
                }
            }
        }
    }
}

#[test]
fn short_windows_keep_the_selection_and_active_lyric_across_width_stages() {
    let mut a = App::default();
    keys(&mut a, "3s d");
    let widths = [
        160, 114, 113, 80, 74, 73, 60, 59, 40, 63, 64, 77, 78, 117, 118,
    ];
    for padding in [true, false] {
        a.config.ui.padding = padding;
        for w in widths {
            for h in 10..=30 {
                a.resize(w, h);
                let top = a.view().top;
                assert!((top..top + a.page()).contains(&a.view().cursor));
                assert_eq!(a.visible_context(), Some(Pane::Lyrics));
                if h < 24 {
                    assert!(!a.split() && !a.browse_visible());
                }
                let frame = screen(&a, false);
                let row = |label: &str| {
                    frame
                        .lines()
                        .position(|line| line.contains(label))
                        .unwrap_or_else(|| panic!("missing {label} at {w}×{h}: {frame}"))
                };
                let track = row("04  Window Seat");
                let tabs = row("Lyrics | Comments | Related | Queue");
                let lyric = row("Count every window");
                if !a.split() {
                    assert!(track < tabs && tabs < lyric, "{w}×{h}: {frame}");
                }
                assert!(lyric < row("80%"));
            }
        }
    }
}
