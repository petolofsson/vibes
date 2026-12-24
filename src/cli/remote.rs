use super::{Command, fail, success};
use crate::control::{self, Reply, Request, Song};
use serde_json::json;
use std::process::ExitCode;

pub(super) fn request(cmd: &Command) -> Option<Request> {
    Some(match cmd {
        Command::Now => Request::Now,
        Command::Pause => Request::Pause,
        Command::Next => Request::Next,
        Command::Prev => Request::Prev,
        Command::Volume { percent } => Request::Volume(*percent),
        Command::Queue => Request::Queue,
        Command::Add => Request::Add,
        Command::Play {
            files,
            mpris: false,
            background: false,
            silent: false,
            fixture: false,
            album: false,
            lyrics: None,
            transliteration: None,
            library: false,
        } => match files.as_slice() {
            [] => Request::Play,
            [file]
                if control::title(file.to_str()?)
                    && file
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                Request::Search(file.to_str()?.trim().to_owned())
            }
            _ => return None,
        },
        _ => return None,
    })
}

fn label(song: &Song) -> String {
    let title = vibes::clean(&song.title);
    if song.artist.is_empty() {
        title
    } else {
        format!("{title} — {}", vibes::clean(&song.artist))
    }
}

fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn run(request: Request, json: bool) -> ExitCode {
    match control::send(&request) {
        Ok(Reply::Now {
            song,
            state,
            seconds,
            duration,
        }) => {
            let end = if duration == 0 {
                "--:--".into()
            } else {
                clock(duration)
            };
            success(
                json,
                json!({"title":song.title,"artist":song.artist,"state":state,"seconds":seconds,"duration":duration}),
                &format!(
                    "{}  ·  {}  ·  {} / {end}",
                    label(&song),
                    vibes::clean(&state),
                    clock(seconds)
                ),
            )
        }
        Ok(Reply::Queue(songs)) => {
            let text = if songs.is_empty() {
                "No upcoming songs".into()
            } else {
                songs
                    .iter()
                    .enumerate()
                    .map(|(i, song)| format!("{}. {}", i + 1, label(song)))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            success(json, json!({"queue":songs}), &text)
        }
        Ok(Reply::Volume(volume)) => {
            success(json, json!({"volume":volume}), &format!("Volume {volume}%"))
        }
        Ok(Reply::Playing(song)) => success(
            json,
            json!({"title":song.title,"artist":song.artist,"paused":false}),
            &format!("▶ {}", label(&song)),
        ),
        Ok(Reply::Paused) => success(json, json!({"paused":true}), "Paused"),
        Ok(Reply::Ended) => success(json, json!({"ended":true}), "End of queue"),
        Ok(Reply::Opened) => success(
            json,
            json!({"picker":"open"}),
            "Choose a playlist and confirm in the running player",
        ),
        Ok(Reply::Unavailable) => fail(
            json,
            5,
            "picker_unavailable",
            "Close any dialog and play or pause a song with playlist edits enabled",
        ),
        Ok(Reply::Empty) => fail(
            json,
            5,
            "no_track",
            "No current song. Try vibes play \"Teardrop\"",
        ),
        Ok(Reply::Busy) => fail(
            json,
            5,
            "player_busy",
            "Player busy or playback changed. Try again",
        ),
        Ok(Reply::Permission) => fail(
            json,
            5,
            "catalog_permission",
            "Open Search in the player and review catalog permission first",
        ),
        Ok(Reply::NoMatch) => fail(json, 5, "no_match", "No playable song found"),
        Ok(Reply::SearchFailed) => fail(
            json,
            1,
            "search_failed",
            "YouTube Music search failed. Try Search in the player",
        ),
        Ok(Reply::Full) => fail(json, 5, "queue_full", "Queue or session library full"),
        Err(_) => fail(
            json,
            5,
            "no_session",
            "No responsive player. Start the updated vibes --youtube in another Linux terminal",
        ),
    }
}
