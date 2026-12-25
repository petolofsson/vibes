//! Owner-only YouTube Data API preview. The offline player never constructs a client.
mod api;
pub(crate) mod cache;
mod callback;
mod catalog;
pub(crate) mod direct;
mod external;
mod library;
mod session;
mod vault;

use crate::terminal::Failure;
use serde::Deserialize;
use std::{
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};
use vibes::config::{Config, files::default_path};
use zeroize::{Zeroize, Zeroizing};

const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";
const COMMENTS_SCOPE: &str = "https://www.googleapis.com/auth/youtube.force-ssl";

fn backoff(base_ms: u64) -> Duration {
    let mut byte = [0];
    // Jitter is for spacing requests. The base delay is sufficient if
    // system randomness is unavailable.
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut byte);
    Duration::from_millis(base_ms + u64::from(byte[0]))
}

fn scope(comments: bool) -> &'static str {
    if comments { COMMENTS_SCOPE } else { SCOPE }
}

#[derive(Clone, Deserialize)]
struct Desktop {
    client_id: String,
    client_secret: Option<String>,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.client_secret.zeroize();
    }
}

fn private_input(path: &std::path::Path) -> Result<Zeroizing<Vec<u8>>, Error> {
    let (dir, file) = vibes::files::regular(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::Missing,
        _ => Error::Private,
    })?;
    let owner = rustix::process::geteuid().as_raw();
    let dir = dir.metadata().map_err(|_| Error::Private)?;
    let meta = file.metadata().map_err(|_| Error::Private)?;
    if dir.uid() != owner
        || dir.mode() & 0o022 != 0
        || meta.uid() != owner
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
    {
        return Err(Error::Private);
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(16385));
    file.take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Private)?;
    if bytes.len() > 16384 {
        return Err(Error::Invalid);
    }
    Ok(bytes)
}

pub(crate) fn audio_available() -> bool {
    crate::audio::available() && direct::resolver_available()
}

pub(crate) fn registered() -> bool {
    registration(None).is_ok()
}

fn registration(path: Option<PathBuf>) -> Result<Desktop, Error> {
    #[derive(Deserialize)]
    struct Registration {
        installed: Desktop,
    }

    let path = path
        .or_else(|| default_path().map(|p| p.with_file_name("youtube-client.json")))
        .ok_or(Error::Missing)?;
    let bytes = private_input(&path)?;
    let client = serde_json::from_slice::<Registration>(&bytes)
        .map_err(|_| Error::Invalid)?
        .installed;
    let id = client
        .client_id
        .strip_suffix(".apps.googleusercontent.com")
        .ok_or(Error::Invalid)?;
    if id.is_empty()
        || id.len() > 200
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || client
            .client_secret
            .as_ref()
            .is_some_and(|s| !printable(s, 512))
    {
        return Err(Error::Invalid);
    }
    Ok(client)
}

fn printable(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|c| c.is_ascii_graphic())
}

// Only these static errors may cross the adapter boundary.
#[derive(Debug, PartialEq, Eq)]
enum Error {
    Vault,
    SignInPreference,
    Missing,
    Private,
    Invalid,
    Terminal(Failure),
    Callback,
    TimedOut,
    Denied,
    Exchange,
    Scope,
    Expired,
    Forbidden,
    SaveFailed,
    CommentsDisabled,
    Busy,
    // The refresh request has definitely not reached the token endpoint.
    RenewalConnect,
    Network,
    Response,
    Revoke,
    Interrupted,
}

impl From<Failure> for Error {
    fn from(stage: Failure) -> Self {
        Self::Terminal(stage)
    }
}

impl Error {
    fn details(&self) -> (u8, &'static str, &'static str) {
        match self {
            Self::Vault => (
                3,
                "keyring_unavailable",
                "Cannot access saved sign-in. Unlock the system keyring or use vibes login without --remember. On Linux check secret-tool and Secret Service.",
            ),
            Self::SignInPreference => (
                3,
                "sign_in_preference",
                "Cannot update automatic sign-in. Check permissions on the Vibes state directory. Use vibes login --remember to check the keyring or vibes logout to forget a saved sign-in.",
            ),
            Self::Missing => (
                3,
                "client_missing",
                "Missing Google Desktop app JSON. See docs/authentication.md and use vibes login --check --client-file PATH",
            ),
            Self::Private => (
                3,
                "client_permissions",
                "Use a private file you own (chmod 600) in a directory you own, without links or shared write access",
            ),
            Self::Invalid => (
                2,
                "invalid_client_file",
                "Expected a Google Desktop app JSON file up to 16 KiB",
            ),
            Self::Terminal(_) => (
                1,
                "terminal_error",
                "Terminal unavailable. Try again in a local terminal",
            ),
            Self::Callback => (
                3,
                "callback_unavailable",
                "Cannot start a private login. Check IPv4 loopback access on the browser host",
            ),
            Self::TimedOut => (
                4,
                "login_timeout",
                "Sign-in timed out. Run vibes login and finish signing in within two minutes",
            ),
            Self::Denied => (
                4,
                "access_denied",
                "Google sign-in declined or blocked. Check the test user and try vibes login again",
            ),
            Self::Exchange => (
                4,
                "exchange_failed",
                "Google rejected sign-in. Check the Desktop app registration and try vibes login again",
            ),
            Self::Scope => (
                4,
                "scope_mismatch",
                "Unexpected Google permissions. Review the project grant at https://myaccount.google.com/connections",
            ),
            Self::Expired => (
                4,
                "login_expired",
                "YouTube session expired or revoked. Run vibes login to reconnect",
            ),
            Self::CommentsDisabled => {
                (4, "comments_disabled", "Comments are disabled on this song")
            }
            Self::SaveFailed => (4, "playlist_save_failed", "Playlist save failed. Try again"),
            Self::Forbidden => (
                4,
                "library_unavailable",
                "Check the selected YouTube channel, Data API v3 access and project quota",
            ),
            Self::RenewalConnect | Self::Network => (
                6,
                "network_error",
                "Could not reach Google securely. Check connectivity and retry with vibes login",
            ),
            Self::Busy => (
                6,
                "service_busy",
                "Google is busy or rate limited. Try vibes login later",
            ),
            Self::Response => (
                6,
                "invalid_response",
                "Unexpected Google response. Session closed",
            ),
            Self::Revoke => (
                6,
                "revocation_unconfirmed",
                "Local session closed. Revocation unconfirmed. Review https://myaccount.google.com/connections",
            ),
            Self::Interrupted => (
                130,
                "interrupted",
                "Sign-in session interrupted. Review grants at https://myaccount.google.com/connections",
            ),
        }
    }

    // Keep the command's public error code stable while identifying the
    // failing operation in the local log.
    fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::Terminal(stage) => stage.code(),
            _ => self.details().1,
        }
    }

    fn warn(&self) {
        crate::diagnostics::log::warn("youtube", self.diagnostic_code());
    }

    fn report(self, json: bool) -> ExitCode {
        let (status, code, message) = self.details();
        if self != Self::Interrupted {
            crate::diagnostics::log::error("youtube", self.diagnostic_code());
        }
        crate::cli::fail(json, status, code, message)
    }
}

pub struct LoginOptions<'a> {
    pub instance: Option<&'a crate::control::Instance>,
    pub authorized_audio: bool,
    pub music_home: Option<PathBuf>,
    pub comments: bool,
    pub no_cache: bool,
    pub remember: bool,
    pub auto_resume: bool,
}

#[derive(PartialEq, Eq)]
pub enum Launch {
    Interactive,
    CheckClient,
    CheckAudio,
}

pub fn login(
    path: Option<PathBuf>,
    launch: Launch,
    json: bool,
    config: &Config,
    options: LoginOptions<'_>,
    settings: (vibes::config::files::Source, vibes::config::InputOptions),
) -> ExitCode {
    let LoginOptions {
        instance: _,
        music_home: _,
        auto_resume: _,
        authorized_audio,
        comments,
        no_cache,
        remember,
    } = options;
    let client = match registration(path) {
        Ok(client) => client,
        Err(e) => return e.report(json),
    };
    if launch != Launch::CheckClient && authorized_audio && !audio_available() {
        crate::diagnostics::log::error("audio", "missing_dependency");
        return crate::cli::fail(
            json,
            4,
            "missing_dependency",
            "In-app playback needs Linux, trusted mpv and yt-dlp. See docs/authentication.md or choose vibes --youtube --browser-player",
        );
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Error::Terminal(Failure::Runtime).report(false);
    };
    if launch != Launch::Interactive {
        let verify = launch == Launch::CheckAudio;
        if verify && let Err(message) = runtime.block_on(direct::preflight()) {
            return crate::cli::fail(json, 4, "missing_dependency", message);
        }
        return crate::cli::success(
            json,
            serde_json::json!({"client":"desktop","playback":if verify {"private-paths-checked"} else if authorized_audio {"in-app-unchecked"} else {"external"},"network":"skipped","storage":if remember {"system-keyring"}else{"memory"},"playlist_cache":!no_cache,"scope":scope(comments)}),
            if verify {
                "Desktop app file, mpv path and yt-dlp version checked. Google, keyring and playback unverified."
            } else {
                "Desktop app file looks valid. Google registration unverified. Run vibes login with the same file to sign in."
            },
        );
    }
    let result = runtime.block_on(session::run(client, config, options, settings));
    runtime.shutdown_timeout(Duration::from_secs(1));
    match result {
        Ok(message) => crate::cli::success(false, serde_json::Value::Null, message),
        Err(e) => e.report(false),
    }
}

pub fn logout(json: bool) -> ExitCode {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Error::Vault.report(json);
    };
    let result = runtime.block_on(vault::clear());
    runtime.shutdown_timeout(Duration::from_secs(1));
    match result {
        Ok(()) => crate::cli::success(
            json,
            serde_json::json!({"signed_out":true}),
            "Saved sign-in removed. Active sessions and Google permissions are unchanged.",
        ),
        Err(e) => e.report(json),
    }
}
