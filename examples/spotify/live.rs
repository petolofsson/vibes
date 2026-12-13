//! Explicit consent precedes both loopback and network access.
use super::{
    Result,
    api::{Check, EXPIRED, SCOPE, Session},
    oauth::Attempt,
    terminal::{Page, Ui},
};
use vibes::actions::Action::*;

fn consent() -> Page {
    Page::new(
        "Spotify  /  Read-only check",
        &[
            "Use your browser to sign in to Spotify. Requested permissions",
            SCOPE,
            "",
            "Choose each check after signing in.",
            "Read the first playlist and one item, search for piano,",
            "or inspect the current playback state. No playback commands.",
            "Only status is shown. No credentials or results saved.",
            "Local access ends on exit or after ten minutes.",
            "Remove the grant at https://www.spotify.com/account/apps/",
        ],
        &[(Open, "Agree and continue"), (Cancel, "Cancel")],
    )
}

pub async fn run(ui: &mut Ui) -> Result<()> {
    let Some(id) = ui.edit(true).await? else {
        return Ok(());
    };
    let prompt = consent();
    loop {
        match ui.action(&prompt).await? {
            Open => break,
            Cancel | Back => return Ok(()),
            _ => (),
        }
    }
    let attempt = Attempt::start().await?;
    let link = attempt.link();
    let grant = ui
        .wait(
            Page::new(
                "Spotify  /  Sign in",
                &[
                    "Open this one-time link in a browser on this computer.",
                    "Keep it private. The link expires in two minutes.",
                    "",
                    &link,
                ],
                &[(Cancel, "Cancel")],
            ),
            attempt.receive(&id),
        )
        .await?;
    let mut session = ui
        .wait(
            Page::new(
                "Spotify  /  Connecting",
                &["Checking read permissions..."],
                &[(Cancel, "Cancel")],
            ),
            Session::exchange(&id, grant),
        )
        .await?;
    drop(id);
    tokio::time::timeout_at(session.expires, dashboard(ui, &mut session))
        .await
        .map_err(|_| EXPIRED)?
}

const CHECKS: [(Check, &str); 3] = [
    (Check::Playlists, "Playlists"),
    (Check::Search, "Search for piano"),
    (Check::Playback, "Playback state"),
];

fn results(selected: usize, status: &[&str; 3]) -> Page {
    let mut page = Page::new(
        "Spotify  /  Signed in",
        &["Read-only checks", ""],
        &[
            (Up, "Up"),
            (Down, "Down"),
            (Open, "Run check"),
            (Quit, "Quit"),
        ],
    );
    for (i, (_, label)) in CHECKS.iter().enumerate() {
        page.row(&format!("{label:<20} {}", status[i]), selected == i);
    }
    page.lines.push(String::new());
    page.lines
        .push("Play or pause in Spotify, then check playback state again.".into());
    page.lines
        .push("Results are snapshots. Quit to clear this session.".into());
    page
}

async fn dashboard(ui: &mut Ui, session: &mut Session) -> Result<()> {
    let mut selected: usize = 0;
    let mut status = ["Unchecked"; 3];
    loop {
        match ui.action(&results(selected, &status)).await? {
            Up => selected = selected.saturating_sub(1),
            Down => selected = (selected + 1).min(CHECKS.len() - 1),
            First => selected = 0,
            Last => selected = CHECKS.len() - 1,
            Open => {
                let (check, label) = CHECKS[selected];
                let pending = Page::new(
                    "Spotify  /  Checking",
                    &[label],
                    &[(Cancel, "Close session")],
                );
                status[selected] = ui.wait(pending, session.check(check)).await?;
            }
            Cancel | Back => return Ok(()),
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{buffer::Buffer, layout::Rect};
    #[test]
    fn never_accept_a_clipped_consent_or_dashboard() {
        for page in [
            consent(),
            results(1, &["List OK, first entry inaccessible"; 3]),
        ] {
            for (w, h) in [
                (0, 0),
                (1, 1),
                (60, 15),
                (80, 24),
                (100, 30),
                (120, 35),
                (160, 50),
            ] {
                let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                assert_eq!(page.draw(&mut buf, &Default::default(), false), w >= 80);
            }
        }
    }
}
