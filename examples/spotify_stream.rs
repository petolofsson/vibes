//! The shared Vibes player with Spotify catalog and Connect or browser audio for the private test.
#![forbid(unsafe_code)]
#[path = "spotify/runner.rs"]
mod runner;
#[path = "spotify/terminal.rs"]
mod terminal;
use runner::{Result, Stop};
use terminal::{Page, Ui};
use vibes::actions::Action::*;
use vibes_spotify::{Attempt, Connect, StreamTest};
#[path = "spotify/library.rs"]
mod library;
#[path = "spotify/player.rs"]
mod player;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Connect,
    Browser,
}

fn mode(args: &[&str]) -> Option<Mode> {
    match args {
        [] | ["--spotify"] => Some(Mode::Connect),
        ["--browser-player"] | ["--spotify", "--browser-player"] => Some(Mode::Browser),
        _ => None,
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap_or("")).collect();
    if args == ["--help"] {
        println!(
            "vibes --spotify    Choose a Spotify Connect device (Premium).\nvibes --spotify --browser-player    Use the browser for audio.\nBoth use a browser for sign-in."
        );
        return std::process::ExitCode::SUCCESS;
    }
    let Some(mode) = mode(&args) else {
        eprintln!("Run vibes --spotify. Never supply credentials on the command line.");
        return 2.into();
    };
    runner::run(true, true, async move |ui| run(ui, mode).await)
}

fn consent(mode: Mode) -> Page {
    if mode == Mode::Connect {
        return Page::new(
            "Vibes  /  Spotify Connect",
            &[
                "Play on a Spotify app or speaker you choose.",
                "Use your own Premium account. Browser for sign-in only.",
                "playlist-read-private lets Vibes display your playlists.",
                "user-read-playback-state reads devices and current playback.",
                "user-modify-playback-state controls your chosen device.",
                "Starting music can interrupt playback on another device.",
                "Search terms go to Spotify. No saved sign-in. Ten-minute test.",
                "Pause before quitting. Your device may keep playing.",
            ],
            &[(Open, "Agree and continue"), (Cancel, "Cancel")],
        );
    }
    Page::new(
        "Vibes  /  Spotify streaming",
        &[
            "Use your own Premium account and a private browser window.",
            "The Web Playback SDK needs streaming, user-read-email and",
            "user-read-private. This test does not fetch your profile.",
            "user-modify-playback-state lets you start a track in this tab.",
            "playlist-read-private lets Vibes display your playlists.",
            "Playing can interrupt music elsewhere on your account.",
            "Search terms go to Spotify. No saved sign-in. Ten-minute test.",
            "Only continue if you agree to these permissions.",
        ],
        &[(Open, "Agree and continue"), (Cancel, "Cancel")],
    )
}

async fn run(ui: &mut Ui, mode: Mode) -> Result<()> {
    ui.config.ui.theme = vibes::config::Theme::Terminal;
    let Some(id) = ui.edit(true).await? else {
        return Ok(());
    };
    let prompt = consent(mode);
    loop {
        match ui.action(&prompt).await? {
            Open => break,
            Cancel => return Ok(()),
            _ => (),
        }
    }
    let attempt = Attempt::start().await?;
    let link = attempt.link();
    if mode == Mode::Connect {
        let session = ui
            .wait(
                Page::new(
                    "Vibes  /  Spotify Connect",
                    &[
                        "Open this private link on this computer within two minutes.",
                        "Close the tab after sign-in and return here to choose a device.",
                        "",
                        &link,
                    ],
                    &[(Cancel, "Cancel")],
                ),
                Connect::sign_in(attempt, &id),
            )
            .await?;
        drop(id);
        return choose(ui, session).await;
    }
    let mut test = ui
        .wait(
            Page::new(
                "Vibes  /  Sign in",
                &[
                    "Open this private link on this computer within two minutes.",
                    "After sign-in keep that tab open for playback.",
                    "",
                    &link,
                ],
                &[(Cancel, "Cancel")],
            ),
            StreamTest::connect(attempt, &id),
        )
        .await?;
    drop(id);
    let mut activate = Page::new(
        "Vibes  /  Spotify audio",
        &[
            "Click Enable audio in the browser, then return here.",
            "Keep that tab open for audio. Use Vibes for everything else.",
        ],
        &[(Cancel, "Cancel")],
    );
    activate.row("Waiting for browser audio", true);
    ui.wait(activate, async {
        loop {
            if test.receive().await?.state == vibes_spotify::State::Ready {
                return Ok(());
            }
        }
    })
    .await?;
    let catalog = test.take_catalog().ok_or(Stop::Close)?;
    player::run(ui, catalog, player::Output::Browser(test)).await
}

fn picker(devices: &[String], index: usize) -> Page {
    let title = "Vibes  /  Spotify Connect";
    if devices.is_empty() {
        return Page::new(
            title,
            &[
                "No available device. Open Spotify on a phone or computer.",
                "Check Spotify Connect and try again.",
                "For browser audio, restart with vibes --spotify --browser-player.",
            ],
            &[(Open, "Refresh"), (Cancel, "Cancel")],
        );
    }
    let mut page = Page::new(
        title,
        &[
            "Choose your Spotify app or speaker. Check its volume first.",
            "Music starts only when you play a song.",
        ],
        &[
            (Up, "Up"),
            (Down, "Down"),
            (Open, "Select"),
            (Cancel, "Cancel"),
        ],
    );
    let first = index.saturating_sub(5);
    for (i, label) in devices.iter().enumerate().skip(first).take(6) {
        let label = vibes::clean(label);
        let short: String = label.chars().take(30).collect();
        page.row(&format!("{}. {}", i + 1, short), i == index);
    }
    page.row("Refresh devices", index == devices.len());
    page
}

async fn choose(ui: &mut Ui, mut session: Connect) -> Result<()> {
    loop {
        let devices = ui
            .wait(
                Page::new(
                    "Vibes  /  Spotify Connect",
                    &["Finding your devices..."],
                    &[(Cancel, "Cancel")],
                ),
                session.devices(),
            )
            .await?;
        let mut index = 0;
        loop {
            let page = picker(&devices, index);
            let action = tokio::time::timeout_at(session.expires(), ui.action(&page))
                .await
                .map_err(|_| vibes_spotify::EXPIRED)??;
            match action {
                Open if index == devices.len() => break,
                Open => {
                    let (catalog, remote) = session.select(index)?;
                    return player::run(ui, catalog, player::Output::Device(remote)).await;
                }
                Down | Focus => index = (index + 1) % (devices.len() + 1),
                Up | PrevFocus => index = (index + devices.len()) % (devices.len() + 1),
                Cancel => return Ok(()),
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_requires_explicit_request() {
        assert!(matches!(mode(&[]), Some(Mode::Connect)));
        assert!(matches!(mode(&["--spotify"]), Some(Mode::Connect)));
        assert!(matches!(
            mode(&["--spotify", "--browser-player"]),
            Some(Mode::Browser)
        ));
        assert!(mode(&["--spotify", "--unknown"]).is_none());
    }
    #[test]
    fn require_visible_consent() {
        for page in [
            consent(Mode::Connect),
            consent(Mode::Browser),
            picker(&[], 0),
            picker(&vec!["Office".into(); 8], 7),
        ] {
            for (w, h, ok) in [(40, 10, false), (80, 24, true), (120, 35, true)] {
                let mut b = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
                assert_eq!(
                    page.draw(&mut b, &Default::default(), false),
                    ok,
                    "{}",
                    page.title
                );
            }
        }
    }
}
