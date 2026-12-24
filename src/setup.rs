//! Offline setup installs the CLI and theme collection without changing active preferences.
pub mod chooser;
mod command;
use crate::{audio, cli::success};
use serde::Serialize;
use serde_json::json;
use std::process::ExitCode;
use vibes::{actions::Action, config::Config};

#[derive(Serialize)]
pub struct Blocker {
    capability: &'static str,
    reason: &'static str,
    message: &'static str,
}

pub const YOUTUBE_MUSIC: &[Blocker] = &[
    Blocker {
        capability: "login",
        reason: "registration_unchecked",
        message: "YouTube sign-in preview. Run vibes login --check for an offline client check.",
    },
    Blocker {
        capability: "search",
        reason: "catalog_unverified",
        message: "Use Search in vibes login with permission and ytmusicapi 1.12.4. CLI search uses demo data.",
    },
    Blocker {
        capability: "library",
        reason: "library_unverified",
        message: "Browse owned playlists with vibes login. Find titles in the current list locally.",
    },
    Blocker {
        capability: "playback",
        reason: "stream_authorization_missing",
        message: "In-app playback needs permission, Linux, mpv and yt-dlp. For browser playback use vibes --youtube --browser-player.",
    },
    Blocker {
        capability: "renewal",
        reason: "renewal_unverified",
        message: "Session and stream renewal are unverified.",
    },
];

pub fn mpv_status(trusted: bool) -> &'static str {
    if trusted {
        "trusted path, version checked on play"
    } else {
        "missing or unverified system path"
    }
}

pub fn report(json: bool, tty: bool, config: &Config, check: bool) -> ExitCode {
    let themes = if check {
        None
    } else {
        match vibes::config::files::install_themes() {
            Ok(result) => Some(result),
            Err(_) => {
                return crate::cli::fail(
                    json,
                    1,
                    "theme_install_failed",
                    "Theme installation incomplete. Check your Ghostty and Alacritty theme directories for links or permissions, then rerun vibes setup.",
                );
            }
        }
    };
    let command = match command::report(check) {
        Ok(report) => report,
        Err(_) => {
            return crate::cli::fail(
                json,
                1,
                "command_install_failed",
                "Cannot check or install ~/.local/bin/vibes. Check HOME, directory ownership, permissions and links.",
            );
        }
    };
    let theme_status = match &themes {
        None => "Terminal theme installation skipped".to_owned(),
        Some(result) => format!(
            "Terminal themes · Rune / Ghostty and Alacritty\n{} installed, {} already current, {} existing files preserved",
            result.installed, result.current, result.preserved,
        ),
    };
    let trusted = audio::available();
    let local = if trusted {
        "Run vibes play with the path to an existing WAV, FLAC, MP3 or Ogg file."
    } else if cfg!(target_os = "linux") {
        "Local playback needs a trusted /usr/bin/mpv 0.42+ and Linux procfs."
    } else {
        "Local playback is currently available on Linux only."
    };
    let mut keys = serde_json::Map::new();
    let mut hints = Vec::new();
    for action in [Action::Help, Action::Filter, Action::Pause, Action::Quit] {
        let binding = config.keys.key(action);
        keys.insert(action.id().into(), json!(binding));
        hints.push(format!("{} {}", config.format_key(binding), action.label()));
    }
    let blockers = YOUTUBE_MUSIC
        .iter()
        .map(|b| format!("  {}", b.message))
        .collect::<Vec<_>>()
        .join("\n");
    success(
        json,
        json!({
            "terminal":tty, "network":"skipped", "demo":true, "keys":keys, "terminal_themes":themes,
            "mpv":mpv_status(trusted), "youtube_music":YOUTUBE_MUSIC, "command":command,
        }),
        &format!(
            "vibes setup · offline\n\
             {}\n\
             Run vibes --demo for the silent demo.\n\
             {}\n\n\
             Local playback · mpv ({})\n{local}\n\n\
             YouTube Music · limited preview\n{blockers}\n\n\
             {theme_status}\nActive terminal settings unchanged.",
            command.message(),
            hints.join("   "),
            mpv_status(trusted)
        ),
    )
}
