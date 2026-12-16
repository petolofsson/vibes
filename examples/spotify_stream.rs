//! The shared vibes player with Spotify catalog and browser audio for the private test.
#![forbid(unsafe_code)]
#[path = "spotify/runner.rs"]
mod runner;
#[path = "spotify/terminal.rs"]
mod terminal;
use runner::{Result, Stop};
use terminal::{Page, Ui};
use vibes::actions::Action::*;
use vibes_spotify::{Attempt, StreamTest};
#[path = "spotify/library.rs"]
mod library;
#[path = "spotify/player.rs"]
mod player;

fn main() -> std::process::ExitCode {
    if std::env::args_os().len() != 1 {
        if std::env::args_os().skip(1).eq(["--help"]) {
            println!(
                "vibes • Spotify terminal player with browser audio. Run without arguments in a terminal. Requires Premium and browser consent."
            );
            return std::process::ExitCode::SUCCESS;
        }
        eprintln!("Run without arguments. Never supply credentials on the command line.");
        return 2.into();
    }
    runner::run(true, true, run)
}

fn consent() -> Page {
    Page::new(
        "vibes  /  Spotify streaming",
        &[
            "Use your own Premium account and a private browser window.",
            "The Web Playback SDK needs streaming, user-read-email and",
            "user-read-private. This test does not fetch your profile.",
            "user-modify-playback-state lets you start a track in this tab.",
            "playlist-read-private lets vibes display your playlists.",
            "Playing can interrupt music elsewhere on your account.",
            "Search terms go to Spotify. No saved sign-in. Ten-minute test.",
            "Only continue if you agree to these permissions.",
        ],
        &[(Open, "Agree and continue"), (Cancel, "Cancel")],
    )
}

async fn run(ui: &mut Ui) -> Result<()> {
    ui.config.ui.follow_terminal = true;
    let Some(id) = ui.edit(true).await? else {
        return Ok(());
    };
    let prompt = consent();
    loop {
        match ui.action(&prompt).await? {
            Open => break,
            Cancel => return Ok(()),
            _ => (),
        }
    }
    let attempt = Attempt::start().await?;
    let link = attempt.link();
    let mut test = ui
        .wait(
            Page::new(
                "vibes  /  Sign in",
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
        "vibes  /  Spotify audio",
        &[
            "Click Enable audio in the browser, then return here.",
            "Keep that tab open for audio. Use vibes for everything else.",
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
    player::run(ui, test).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_visible_consent() {
        let page = consent();
        for (w, h, ok) in [(40, 10, false), (80, 24, true), (120, 35, true)] {
            let mut b = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
            assert_eq!(page.draw(&mut b, &Default::default(), false), ok);
        }
    }
}
