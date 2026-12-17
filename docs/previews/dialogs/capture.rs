// Run from the repository root as a temporary Cargo example named dialog_review.
// cargo run --frozen --example dialog_review > docs/previews/dialogs/frames.js
use crossterm::event::{
    KeyCode::{Char, Enter, Esc, F},
    KeyEvent, KeyModifiers,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vibes::{
    actions::Action::{self, *},
    app::{
        App, Comment, Editor, Layer, SearchPlacement,
        music::{MusicPage, MusicRow},
    },
    config::Config,
    provider::Item,
    ui::{
        self,
        startup::{self, Access, Stage},
    },
};
#[derive(Default)]
struct Gallery {
    rows: Vec<Value>,
    styles: Vec<Value>,
    frames: BTreeMap<String, Value>,
    cols: u16,
    lines: u16,
}
fn color(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => String::new(),
    }
}
fn intern(v: &mut Vec<Value>, val: Value) -> usize {
    if let Some(i) = v.iter().position(|x| *x == val) {
        i
    } else {
        v.push(val);
        v.len() - 1
    }
}
impl Gallery {
    fn blank(&self) -> Buffer {
        Buffer::empty(Rect::new(0, 0, self.cols, self.lines))
    }
    fn save(&mut self, id: &str, b: Buffer, crop: Option<Rect>) {
        let mut rows = vec![];
        for y in 0..self.lines {
            let mut runs = Vec::<(usize, String)>::new();
            for x in 0..self.cols {
                let c = &b[(x, y)];
                let i = intern(
                    &mut self.styles,
                    json!([
                        color(c.fg),
                        color(c.bg),
                        c.modifier.contains(Modifier::BOLD)
                    ]),
                );
                if runs.last().is_none_or(|r| r.0 != i) {
                    runs.push((i, String::new()));
                }
                runs.last_mut().unwrap().1.push_str(c.symbol());
            }
            rows.push(intern(&mut self.rows, json!(runs)));
        }
        let r = crop.unwrap_or(b.area);
        assert!(
            self.frames
                .insert(
                    format!("{id}-{}", self.cols),
                    json!([[r.x, r.y, r.width, r.height], rows])
                )
                .is_none()
        );
    }
    fn shot(&mut self, id: &str, a: &mut App) {
        a.resize(self.cols, self.lines);
        let mut b = self.blank();
        let s = ui::render_into(&mut b, a, false, &mut Default::default());
        let crop = s
            .dialog
            .or_else(|| match &a.layer {
                Some(Layer::Edit(Editor::Comment(_), ..)) if self.cols >= 80 => s.info,
                Some(Layer::Edit(Editor::MusicSearch(_), ..)) => s.browse,
                _ => None,
            })
            .map(|s| s.rect);
        self.save(id, b, crop);
        a.resize(120, 35);
    }
    fn prompt(&mut self, id: &str, title: &str, lines: &[&str], choices: &[(Action, &str)]) {
        let cfg = Config::default();
        let hints: Vec<_> = choices
            .iter()
            .map(|(k, text)| format!("{} {}", cfg.format_key(cfg.keys.key(*k)), text))
            .collect();
        let mut b = self.blank();
        let crop = ui::login(&mut b, &cfg, false, title, lines, &hints, None)
            .then(|| ui::login_rect(b.area, title, lines, &hints));
        self.save(id, b, crop)
    }
    fn capture(&mut self) {
        let mut a = demo();
        keys(&mut a, "5s");
        for (key, name) in [('q', "next"), ('n', "append")] {
            ctrl(&mut a, key);
            self.shot(name, &mut a);
            keys(&mut a, "↓");
            self.shot(&format!("{name}-yes"), &mut a);
            keys(&mut a, "~");
        }
        ctrl(&mut a, 'a');
        self.shot("one", &mut a);
        keys(&mut a, "\n");
        self.shot("duplicate", &mut a);
        ctrl(&mut a, 'a');
        keys(&mut a, "↓↓");
        self.shot("one-other", &mut a);
        keys(&mut a, "\n");
        self.shot("one-done", &mut a);
        for (c, id) in [('q', "next-done"), ('n', "append-done")] {
            let mut a = demo();
            keys(&mut a, "5s");
            ctrl(&mut a, c);
            keys(&mut a, "↓\nz");
            self.shot(id, &mut a);
        }
        let mut a = demo();
        ctrl(&mut a, 'q');
        a.player.skip(1);
        keys(&mut a, "↓\n");
        self.shot("stale", &mut a);
        let mut a = demo();
        a.config.keys = Config::parse("schema_version=1\n[keys]\nrange='Shift+V'")
            .expect("valid range shortcut")
            .keys;
        keys(&mut a, "5sVsV");
        ctrl(&mut a, 'a');
        self.shot("picker", &mut a);
        keys(&mut a, "/zzz");
        self.shot("picker-empty", &mut a);
        keys(&mut a, "~");
        ctrl(&mut a, 'a');
        keys(&mut a, "/rain");
        self.shot("picker-filter", &mut a);
        keys(&mut a, "\n");
        self.shot("add", &mut a);
        keys(&mut a, "↓");
        self.shot("add-yes", &mut a);
        keys(&mut a, "~/signal\n");
        ctrl(&mut a, 'a');
        keys(&mut a, "↓↓\n");
        self.shot("partial", &mut a);
        keys(&mut a, "~");
        ctrl(&mut a, 'n');
        self.shot("hidden", &mut a);
        keys(&mut a, "↓");
        self.shot("all", &mut a);
        keys(&mut a, "↓");
        self.shot("visible", &mut a);
        keys(&mut a, "\n");
        self.shot("added", &mut a);
        let mut a = demo();
        keys(&mut a, "?");
        self.shot("help", &mut a);
        keys(&mut a, "~T");
        self.shot("themes", &mut a);
        keys(&mut a, "↓");
        self.shot("preview", &mut a);
        keys(&mut a, "~/signal");
        self.shot("filter", &mut a);
        ctrl(&mut a, 'c');
        self.shot("quit", &mut a);
        let mut t = demo();
        ctrl(&mut t, 'c');
        t.resize(19, 9);
        let mut b = Buffer::empty(Rect::new(0, 0, 19, 9));
        ui::render(&mut b, &t, false);
        let mut frame = self.blank();
        for x in 0..19 {
            for y in 0..9 {
                frame[(x, y)] = b[(x, y)].clone();
            }
        }
        self.save("tiny", frame, Some(b.area));
        keys(&mut a, "~\n");
        self.shot("filtered", &mut a);
        keys(&mut a, "z/");
        self.shot("pane", &mut a);
        keys(&mut a, "zzz");
        self.shot("pane-empty", &mut a);
        let mut a = demo();
        comments(&mut a);
        keys(&mut a, "\n");
        a.paste("Listen again at 01:12.");
        self.shot("note", &mut a);
        keys(&mut a, "\n");
        self.shot("saved", &mut a);
        let mut m = music();
        keys(&mut m, "?");
        self.shot("signed-help", &mut m);
        keys(&mut m, "~");
        ctrl(&mut m, ' ');
        m.paste("North Ferry");
        self.shot("search", &mut m);
        keys(&mut m, "~b");
        m.layer = Some(Layer::Edit(
            Editor::MusicSearch(SearchPlacement::Sidebar),
            "North Ferry".into(),
            0,
        ));
        self.shot("sidebar", &mut m);
        let mut m = music();
        keys(&mut m, "/night");
        self.shot("channels", &mut m);
        keys(&mut m, "~");
        m.open_lyric_file();
        m.paste("/music/Night Lines.lrc");
        self.shot("file", &mut m);
        keys(&mut m, "~VsV");
        ctrl(&mut m, 'a');
        self.shot("copy", &mut m);
        keys(&mut m, "/late");
        self.shot("copy-filter", &mut m);
        keys(&mut m, "\n");
        self.shot("copy-check", &mut m);
        let mut m = music();
        let mut page = m.music_page().unwrap().clone();
        page.mix = Some(MusicSearch);
        m.show_music(page.into());
        keys(&mut m, "/night");
        self.shot("artists", &mut m);
        let mut m = music();
        m.enable_public_comments();
        comments(&mut m);
        m.display_comments(
            Some(11),
            vec![Comment {
                author: "@reader".into(),
                text: "That piano at the end!".into(),
                replies: 1,
            }],
            "",
        );
        m.start_public_draft(11, None, "@sample".into());
        self.shot("empty", &mut m);
        m.paste("My favorite track on this record.");
        self.shot("comment", &mut m);
        keys(&mut m, "↓");
        self.shot("submit", &mut m);
        keys(&mut m, "~");
        m.start_public_draft(11, Some(0), "@sample".into());
        m.paste("I love that part too.");
        self.shot("reply", &mut m);
        keys(&mut m, "↓");
        self.shot("reply-send", &mut m);
        self.account();
    }
}
fn keys(a: &mut App, s: &str) {
    for c in s.chars() {
        a.input(
            (match c {
                '~' => Esc,
                '↓' => crossterm::event::KeyCode::Down,
                '\n' => Enter,
                _ => Char(c),
            })
            .into(),
            0,
        );
        a.resolve_pending();
    }
}
fn ctrl(a: &mut App, c: char) {
    a.input(KeyEvent::new(Char(c), KeyModifiers::CONTROL), 0)
}
fn demo() -> App {
    let mut a = App::default();
    a.resize(120, 35);
    a
}
fn music() -> App {
    let mut a = App::music(Config::default(), true);
    a.resize(120, 35);
    for entries in [false, true] {
        let titles = if entries {
            ["Night Lines", "Window Seat", "Twin Rivers"]
        } else {
            ["Cafe", "Evening", "Late evening walk"]
        };
        a.show_music(
            MusicPage {
                key: Some(usize::from(entries)),
                collection: entries.then_some(0),
                title: if entries { "Evening" } else { "Your playlists" }.into(),
                rows: titles
                    .iter()
                    .enumerate()
                    .map(|(i, name)| MusicRow {
                        item: if entries {
                            Item::Track(i as u16 + 11)
                        } else {
                            Item::Playlist(i as u16)
                        },
                        title: (*name).into(),
                        channel: entries.then(|| "North Ferry".into()),
                        duration: None,
                        available: true,
                    })
                    .collect(),
                ..Default::default()
            }
            .into(),
        );
    }
    a
}
fn main() {
    let mut g = Gallery::default();
    for (w, h) in [(120, 35), (80, 24), (39, 16), (20, 10)] {
        g.cols = w;
        g.lines = h;
        g.capture();
    }
    println!(
        "const captures = {};",
        json!({"frames":g.frames,"rows":g.rows,"styles":g.styles})
    );
}
fn comments(a: &mut App) {
    a.config = Config::parse("schema_version=1\n[keys]\ncomments='F3'").unwrap();
    a.input(F(3).into(), 0);
}
impl Gallery {
    fn account(&mut self) {
        let cfg = Config::default();
        let access = Access {
            private_audio: true,
            comments: true,
            cache: true,
            remember: true,
        };
        let basic = Access {
            private_audio: false,
            comments: false,
            cache: true,
            remember: false,
        };
        use Stage::*;
        for (id, stage) in [
            ("consent", Consent { expired: false }),
            ("basic", Consent { expired: false }),
            ("expired", Consent { expired: true }),
            ("launch", Launching),
            ("manual", Manual("http://127.0.0.1:0/example-only")),
            ("browser", Browser),
            ("connect", Connecting),
            ("opening", Opening),
            (
                "denied",
                Retry("Google access denied. Check the test account or try again."),
            ),
            (
                "timeout",
                Retry("Sign-in timed out. Choose Retry to start again."),
            ),
        ] {
            let mut b = self.blank();
            startup::draw(
                &mut b,
                &cfg,
                false,
                false,
                if id == "basic" { basic } else { access },
                stage,
                &Default::default(),
            );
            self.save(id, b, None)
        }
        for (id, n, a) in [
            ("privacy", 0, access),
            ("audio", 1, access),
            ("posting", 2, access),
            ("external-info", 1, basic),
            ("private-info", 2, basic),
        ] {
            let mut b = self.blank();
            startup::details(&mut b, &cfg, false, a, n);
            self.save(id, b, None);
        }
        let close = (Quit, "Close");
        let back = (Cancel, "Back");
        let dismiss = [back, close];
        let yt = "vibes   /   YouTube";
        self.prompt(
            "leave",
            "Quit vibes?",
            &["Close this session?"],
            &[(Open, "Quit"), back],
        );
        self.prompt(
            "remember",
            "vibes",
            &["Checking saved sign-in..."],
            &[close],
        );
        self.prompt(
            "opening-saved",
            "vibes",
            &["Opening playlists..."],
            &[close],
        );
        self.prompt(
            "personal",
            "vibes   /   Sign in   /   Signed-in Music Browse",
            &[
                "Browse uses your Music session with unofficial ytmusicapi.",
                "YouTube could restrict access or suspend your account.",
                "The likelihood is unknown. Use only with provider permission.",
                "",
                "The local Python helper can act as you. Only use it if trusted.",
                "After a channel check, YouTube Music can link your searches,",
                "song choices and opened Browse sections to your account.",
                "The session file stays unchanged. Playback gets no credentials.",
                "This choice lasts until sign-out, even with remembered login.",
            ],
            &[(Open, "Accept risk"), (Cancel, "Public Browse"), close],
        );
        self.prompt(
            "missing",
            "vibes   /   Signed-in Browse unavailable",
            &[
                "Music session file missing. Check the --music-home path",
                "No Music request was sent. Your file is unchanged.",
            ],
            &[(Open, "Public Browse"), close],
        );
        for local in [false, true] {
            let mut actions = vec![(Open, "I have permission"), back, close];
            if local {
                actions.insert(1, (Lyrics, "Local file"));
            }
            self.prompt(
                if local { "lyrics" } else { "catalog" },
                "vibes   /   YouTube Music catalog",
                &[
                    "This private preview uses unofficial ytmusicapi.",
                    "Continue only with provider permission for this method.",
                    "Search sends your query. Top Picks and Radio can send a song ID.",
                    "Discovery reads releases and trends.",
                    "Lyrics and Related send a song ID to YouTube Music.",
                    "Signed-in Browse requires separate consent at login.",
                    "Consent lasts until you sign out. List filters stay local.",
                ],
                &actions,
            )
        }
        for (id, choices) in [
            (
                "revoke",
                [
                    (Open, "Back"),
                    (Down, "Select revocation"),
                    (Cancel, "Cancel"),
                ],
            ),
            (
                "armed",
                [
                    (Open, "Confirm revocation"),
                    (Up, "Select Back"),
                    (Cancel, "Cancel"),
                ],
            ),
        ] {
            self.prompt(
                id,
                "vibes   /   Revoke Google access?",
                &[
                    "Clear the playlist cache, revoke access and close vibes?",
                    "This may revoke access for every app in this Google project.",
                    "Closing without revoking leaves the Google grant in place.",
                ],
                &choices,
            )
        }
        self.prompt(
            "revoking",
            yt,
            &["Requesting revocation from Google..."],
            &[close],
        );
        self.prompt(
            "channel",
            yt,
            &["Checking your YouTube channel..."],
            &[(Cancel, "Cancel"), close],
        );
        self.prompt(
            "sending",
            yt,
            &["Posting once. If interrupted, check YouTube before retrying."],
            &[close],
        );
        for (id, line) in [
            ("loading", "Loading your playlists..."),
            ("entries", "Loading playlist entries..."),
        ] {
            self.prompt(id, yt, &[line, "50 rows received"], &dismiss)
        }
        for (id, line) in [
            ("network", "Cannot reach YouTube. Check your connection."),
            ("data", "YouTube returned unreadable data."),
        ] {
            self.prompt(
                id,
                yt,
                &[line, "Retry continues loading this list."],
                &[(Open, "Retry"), back, close],
            )
        }
        for (id, line) in [
            (
                "forbidden",
                "Unavailable. Check your channel, API access and quota.",
            ),
            ("busy", "YouTube is busy or rate limited. Try again later."),
            (
                "limit",
                "List too large for this session. Nothing was added.",
            ),
            ("loop", "Could not finish the list. Nothing was added."),
        ] {
            self.prompt(id, yt, &[line], &dismiss)
        }
        for (id, label) in [
            ("details", "Play"),
            ("out", "Open in YouTube Music"),
            ("unavailable", ""),
        ] {
            let mut choices = dismiss.to_vec();
            if !label.is_empty() {
                choices.insert(0, (Pause, label));
            }
            self.prompt(
                id,
                "vibes   /   YouTube   /   Entry details",
                if label.is_empty() {
                    &["Title", "  Unavailable", "", "Channel", "  Unavailable"]
                } else {
                    &[
                        "Title",
                        "  Night Lines",
                        "",
                        "Artist",
                        "  North Ferry",
                        "",
                        "Album",
                        "  Evening",
                    ]
                },
                &choices,
            )
        }
        let title = "vibes   /   YouTube Music   /   External player";
        for (id, pending) in [
            ("open", "Opening the selected track in YouTube Music..."),
            ("checking", "Checking for a matching desktop player..."),
        ] {
            self.prompt(id, title, &[pending, "", "Night Lines"], &dismiss)
        }
        for (id, line) in [
            (
                "opened",
                "Check YouTube Music and press Play there if needed.",
            ),
            ("sent", "Command sent. Check YouTube Music for playback."),
            (
                "nomatch",
                "No unique player for this track. Use YouTube Music directly.",
            ),
            (
                "unsupported",
                "This player does not support that control. Use YouTube Music.",
            ),
            (
                "unknown",
                "No confirmation. Check YouTube Music before trying again.",
            ),
            ("link", "Open this link in your browser to listen."),
            (
                "unconfirmed",
                "No confirmation. Check YouTube Music before trying again.",
            ),
        ] {
            let link = matches!(id, "link" | "unconfirmed");
            let mut actions = vec![];
            if !link {
                actions.extend([
                    (Pause, "Pause / resume"),
                    (Previous, "Previous"),
                    (Next, "Next"),
                ]);
            }
            actions.extend(dismiss);
            self.prompt(
                id,
                title,
                &[
                    "Selected track",
                    "Night Lines",
                    "",
                    line,
                    if link {
                        "https://music.youtube.com/watch?v=exampleOnly"
                    } else {
                        "Keys work only while a single player reports this track."
                    },
                    "",
                    "YouTube Music uses its own account and queue.",
                    "Going back or closing vibes leaves the player open.",
                ],
                &actions,
            )
        }
    }
}
