use crate::{audio, local, setup, terminal, youtube};
use clap::{Parser, Subcommand, error::ErrorKind};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};
use vibes::{
    actions::Keymap,
    config::{
        InputOptions, Theme,
        files::{self, Source},
    },
    provider,
};

#[derive(Parser)]
#[command(
    version,
    about = "vibes · terminal music player (offline demo by default)"
)]
struct Cli {
    /// Start the offline fixture player (default)
    #[arg(long)]
    demo: bool,
    /// Use ASCII interface symbols
    #[arg(long)]
    plain: bool,
    /// Choose a collection theme (default rose)
    #[arg(long, value_enum)]
    theme: Option<Theme>,
    /// Use the default left-hand bindings or opt into right-hand Vim controls
    #[arg(long, value_enum, global = true)]
    keymap: Option<Keymap>,
    /// Leave mouse selection and scrolling to the terminal
    #[arg(long, global = true)]
    no_mouse: bool,
    /// Read settings from this TOML file only
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Ignore user configuration for this session
    #[arg(long, global = true, conflicts_with = "config")]
    no_config: bool,
    /// Versioned command output
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// Play trusted local WAV, FLAC, MP3 or Ogg audio with system mpv (Linux)
    Play {
        /// Allow your local Linux desktop session to observe timing and control playback
        #[arg(long)]
        mpris: bool,
        /// Run a local queue without a terminal. Use a shell background job to free the prompt
        #[arg(long, conflicts_with_all = ["fixture","lyrics"])]
        background: bool,
        /// Decode in real time using a silent output
        #[arg(long)]
        silent: bool,
        /// Use one local file as the soundtrack for the offline demo catalog
        #[arg(long)]
        fixture: bool,
        /// Treat this set of local files as an album and follow it with one radio mix
        #[arg(long, conflicts_with = "fixture")]
        album: bool,
        /// Explicit UTF-8 .lrc or .txt sheet for a single local song
        #[arg(long, conflicts_with = "fixture")]
        lyrics: Option<PathBuf>,
        /// Matching alternate text with the same line times
        #[arg(long, requires = "lyrics")]
        transliteration: Option<PathBuf>,
        /// Import files into a private local library, or restore its paused queue
        #[arg(long, conflicts_with_all=["background","lyrics","fixture","album"])]
        library: bool,
        #[arg(required_unless_present="library",num_args=1..=400)]
        files: Vec<PathBuf>,
    },
    /// Remove the remembered YouTube sign-in from this OS account
    Logout,
    /// Sign in to YouTube for playlists and public comments (owner preview)
    Login {
        /// Check registration offline and, with --authorized-audio, verify the yt-dlp version
        #[arg(long)]
        check: bool,
        /// Private Linux audio preview. Requires explicit permission for this access method
        #[arg(long)]
        authorized_audio: bool,
        /// Offer signed-in Browse using a private ytmusicapi session file. Requires provider permission
        #[arg(long, value_name = "FILE")]
        music_home: Option<PathBuf>,
        /// Use private session notes and request only read access
        #[arg(long)]
        read_only: bool,
        /// Accepted for compatibility. Comments are now enabled by default.
        #[arg(long, hide = true, conflicts_with = "read_only")]
        comments: bool,
        /// Use the OS keyring to remember Google sign-in for up to seven days
        #[arg(long)]
        remember: bool,
        /// Skip the private on-disk playlist and Browse cache for this session
        #[arg(long)]
        no_cache: bool,
        /// Private Google Desktop app JSON file (defaults to the vibes config directory)
        #[arg(long)]
        client_file: Option<PathBuf>,
    },
    /// Manage local playlist and Browse metadata
    Cache {
        #[command(subcommand)]
        action: CacheCommand,
    },
    /// Search the built-in demo catalog
    Search {
        query: String,
    },
    /// Report offline capabilities without launching tools
    Doctor,
    /// Install terminal themes and report offline capabilities
    Setup {
        /// Check capabilities without installing themes
        #[arg(long)]
        check: bool,
    },
    /// Create or validate a readable TOML configuration
    Config {
        #[command(subcommand)]
        action: ConfigCommand,
    },
    Version,
    /// Check for a controllable session
    NowPlaying,
}
#[derive(Subcommand)]
enum ConfigCommand {
    /// Create a starter file listing every shortcut. Never overwrite an existing file
    Init,
    /// Check the selected file or built-in settings
    Check,
}

pub(crate) fn fail(json: bool, status: u8, code: &str, message: &str) -> ExitCode {
    // Keep the original error status even if the caller has closed the pipe.
    if json {
        let _ = writeln!(
            io::stdout().lock(),
            "{}",
            json!({"version":1,"ok":false,"error":{"code":code,"message":message}})
        );
    } else {
        let _ = writeln!(io::stderr().lock(), "vibes: {message}");
    }
    status.into()
}
pub(crate) fn success(json: bool, data: Value, text: &str) -> ExitCode {
    let mut out = io::stdout().lock();
    let result = if json {
        writeln!(out, "{}", json!({"version":1,"ok":true,"data":data}))
    } else {
        writeln!(out, "{text}")
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[derive(Subcommand)]
enum CacheCommand {
    /// Delete local playlist metadata without changing YouTube
    Clear,
}

pub(crate) fn run() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            return match e.print() {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
        Err(_) => {
            return fail(
                std::env::args_os().any(|a| a == "--json"),
                2,
                "invalid_input",
                "Invalid arguments. Try vibes --help",
            );
        }
    };
    let json = cli.json;
    if matches!(cli.cmd, Some(Command::Logout)) {
        return if cli.demo {
            fail(
                json,
                2,
                "invalid_input",
                "Run vibes logout outside the demo",
            )
        } else {
            youtube::logout(json)
        };
    }
    if let Some(Command::Cache {
        action: CacheCommand::Clear,
    }) = cli.cmd
    {
        return if cli.demo {
            fail(
                json,
                2,
                "invalid_input",
                "Run vibes cache clear outside the demo",
            )
        } else if youtube::cache::path().is_some_and(|p| youtube::cache::clear(&p).is_ok()) {
            success(
                json,
                json!({"cleared":true}),
                "Local playlist and Browse cache cleared. YouTube is unchanged.",
            )
        } else {
            fail(
                json,
                3,
                "cache_unavailable",
                "Close other vibes sessions and check private cache permissions",
            )
        };
    }
    let version = env!("CARGO_PKG_VERSION");
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    let input = InputOptions {
        keymap: cli.keymap,
        no_mouse: cli.no_mouse,
        plain: cli.plain,
        theme: cli.theme,
    };
    let source = if let Some(path) = cli.config {
        Source::Explicit(path)
    } else if cli.no_config {
        Source::BuiltIn
    } else {
        files::default_path().map_or(Source::BuiltIn, Source::User)
    };
    if matches!(
        cli.cmd,
        Some(Command::Config {
            action: ConfigCommand::Init
        })
    ) {
        let Some(path) = source.path() else {
            return fail(
                json,
                2,
                "invalid_config",
                "Choose a config file with --config",
            );
        };
        return match files::init(path, cli.keymap.unwrap_or_default()) {
            Ok(()) => success(
                json,
                json!({"created":true,"schema_version":1}),
                &format!("Created {}", vibes::clean(&path.to_string_lossy())),
            ),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => fail(
                json,
                2,
                "config_exists",
                "Config already exists. File unchanged",
            ),
            Err(_) => fail(
                json,
                2,
                "config_create",
                "Cannot create config. Check directory ownership and permissions",
            ),
        };
    }
    let config = match source.load(input, true) {
        Ok(c) => c,
        Err(msg) => return fail(json, 2, "invalid_config", &msg),
    };
    // Honor the validated privacy setting before starting a player or any
    // workers. Offline checks and one-shot commands never start the logger.
    if matches!(
        cli.cmd,
        None | Some(Command::Play { .. } | Command::Login { check: false, .. })
    ) {
        if !cli.no_config {
            crate::diagnostics::log::configure(config.logging);
        }
        terminal::install_panic_hook(if matches!(cli.cmd, Some(Command::Login { .. })) {
            "unexpected sign-in failure"
        } else {
            "unexpected failure"
        });
    }
    match cli.cmd {
        Some(Command::Login {
            check,
            client_file,
            authorized_audio,
            music_home,
            read_only,
            comments: _,
            remember,
            no_cache,
        }) => {
            if cli.demo || (!check && json) {
                return fail(
                    json,
                    2,
                    "invalid_input",
                    "Use vibes login interactively or vibes login --check --json for an offline check",
                );
            }
            if !check && !tty {
                return fail(
                    false,
                    3,
                    "terminal_required",
                    "Sign in from a private interactive terminal on the browser host",
                );
            }
            youtube::login(
                client_file,
                check,
                json,
                &config,
                youtube::LoginOptions {
                    authorized_audio,
                    music_home,
                    comments: !read_only,
                    remember,
                    no_cache,
                },
                (source, input),
            )
        }
        Some(Command::Logout | Command::Cache { .. }) => {
            unreachable!("cache commands handled before settings")
        }
        Some(Command::Version) => success(json, json!({"version":version}), version),
        Some(Command::Config { .. }) => {
            success(json, json!({"schema_version":1}), "Configuration valid")
        }
        Some(Command::Setup { check }) => setup::report(json, tty, &config, check),
        Some(Command::Doctor) => {
            let mpv = setup::mpv_status(audio::available());
            success(
                json,
                json!({
                    "version":version,"terminal":tty,"mode":"offline","playback":"simulated",
                    "network":"skipped","ai":"disabled","mpv":mpv,"yt-dlp":if youtube::direct::resolver_available() {"protected path, version checked on use"} else {"missing or unverified path"},
                    "javascript":"unused","database":"unused","keyring":"unused","audio":"device not probed",
                    "youtube_music":setup::YOUTUBE_MUSIC
                }),
                &format!(
                    "vibes {version} · offline demo\nTerminal attached: {tty}\nSimulated playback · AI disabled · network skipped\nLocal playback via mpv ({mpv})\nAudio device not probed. yt-dlp path {}. JavaScript, database and keyring unused\nYouTube sign-in preview available. Run vibes login --check. YouTube Music plays externally by default.",
                    if youtube::direct::resolver_available() {
                        "found"
                    } else {
                        "unavailable"
                    }
                ),
            )
        }
        Some(Command::Search { query }) => {
            let items = provider::search(&vibes::clean(&query));
            let rows: Vec<_> = items
                .iter()
                .take(provider::PAGE)
                .map(|i| json!({"title":i.title(),"detail":i.subtitle()}))
                .collect();
            let text = items
                .iter()
                .take(provider::PAGE)
                .map(|i| format!("{}  /  {}", i.title(), i.subtitle()))
                .collect::<Vec<_>>()
                .join("\n");
            success(
                json,
                json!({"source":"demo","total":items.len(),"results":rows}),
                &format!(
                    "Demo catalog\n{text}\n{} of {} results",
                    rows.len(),
                    items.len()
                ),
            )
        }
        Some(Command::NowPlaying) => fail(
            json,
            5,
            "no_session",
            "No controllable session in the offline demo",
        ),
        Some(Command::Play {
            ref files,
            fixture,
            ref lyrics,
            ..
        }) if cli.demo || ((fixture || lyrics.is_some()) && files.len() != 1) => fail(
            json,
            2,
            "invalid_input",
            "Use play with files. Supply one file with --fixture or --lyrics",
        ),
        None | Some(Command::Play { .. }) if json => {
            fail(true, 2, "invalid_input", "Choose a command for JSON output")
        }
        None
        | Some(Command::Play {
            background: false, ..
        }) if !tty => fail(
            false,
            3,
            "terminal_required",
            "Open an interactive terminal to run vibes",
        ),
        None | Some(Command::Play { .. }) => launch(cli.cmd, config, source, input),
    }
}

fn launch(
    command: Option<Command>,
    config: vibes::config::Config,
    source: Source,
    input: InputOptions,
) -> ExitCode {
    let background = matches!(
        command,
        Some(Command::Play {
            background: true,
            ..
        })
    );
    let mpris = matches!(command, Some(Command::Play { mpris: true, .. }));
    let files = if let Some(Command::Play {
        mut files,
        library,
        fixture,
        silent,
        album,
        lyrics,
        transliteration,
        ..
    }) = command
    {
        if !audio::available() {
            crate::diagnostics::log::error("audio", "missing_dependency");
            return fail(
                false,
                4,
                "missing_dependency",
                "Local playback needs a trusted /usr/bin/mpv 0.42+ and Linux procfs. Use vibes --demo for simulated playback",
            );
        }
        let Ok(lyrics) = lyrics
            .map(|path| vibes::lyrics::Sheet::read(&path, transliteration.as_deref()))
            .transpose()
        else {
            crate::diagnostics::log::error("lyrics", "invalid_file");
            return fail(
                false,
                2,
                "invalid_input",
                "Check the local .lrc or .txt sheet and matching alternate lines",
            );
        };
        let library = if library {
            let Ok((store, state)) = local::open_library(&files) else {
                return fail(
                    false,
                    2,
                    "invalid_input",
                    "Cannot open local library. Supply audio files on first use. Check private storage and close other library sessions",
                );
            };
            files = state.paths.clone();
            Some((store, state))
        } else {
            None
        };
        Some(local::Selection {
            library,
            album,
            lyrics,
            files: audio::Files {
                paths: files,
                fixture,
                silent,
            },
        })
    } else {
        None
    };
    use terminal::Failure;
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Failure::Runtime)
        .and_then(|rt| {
            let result = rt.block_on(async {
                match (background, files) {
                    (true, Some(selection)) => terminal::background(config, selection, mpris)
                        .await
                        .map_err(|e| match e.kind() {
                            io::ErrorKind::NotConnected => Failure::Desktop,
                            _ => Failure::Background,
                        }),
                    (_, selection) => terminal::run(config, source, input, selection, mpris).await,
                }
            });
            // A read on an unresponsive mount cannot be cancelled by Tokio.
            rt.shutdown_timeout(std::time::Duration::from_secs(1));
            result
        });
    use crate::diagnostics::log;
    match &result {
        Ok(129) => log::warn("runtime", "hangup"),
        Ok(143) => log::warn("runtime", "terminated"),
        Err(Failure::Desktop) => log::error("desktop", "disconnected"),
        Err(f) if background || matches!(f, Failure::PlaybackTask | Failure::PlaybackCommand) => {
            log::error("audio", f.code())
        }
        Err(f) => log::error("terminal", f.code()),
        _ => {}
    }
    match result {
        Ok(code) => code.into(),
        Err(Failure::Desktop) if background => fail(
            false,
            4,
            "desktop_unavailable",
            "Desktop controls unavailable. Omit --mpris to play without them",
        ),
        Err(Failure::Library) => fail(
            false,
            1,
            "library_save",
            "Could not save your library. Check free space and storage permissions",
        ),
        Err(_) if background => fail(false, 1, "playback_error", "Background playback failed"),
        Err(_) => fail(
            false,
            1,
            "terminal_error",
            "Terminal unavailable. Check your terminal and try again",
        ),
    }
}
