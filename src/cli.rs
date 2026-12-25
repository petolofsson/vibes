mod remote;
use crate::{audio, control::Instance, local, setup, terminal, youtube};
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
    about = "Vibes · terminal music player (choose a source or reopen the last one)",
    after_help = "Control a running YouTube Music player on Linux from another terminal:\n  vibes now       vibes play       vibes pause       vibes next       vibes prev\n  vibes queue     vibes volume 70  vibes play \"Teardrop\"  vibes add"
)]
struct Cli {
    /// Start the silent offline demo
    #[arg(long)]
    demo: bool,
    /// Explain how to launch the separate Spotify test build
    #[arg(long, conflicts_with = "demo")]
    spotify: bool,
    /// Use ASCII interface symbols
    #[arg(long, global = true)]
    plain: bool,
    /// Choose a theme (default terminal)
    #[arg(long, value_enum, global = true)]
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
    /// Show the current song, artist, playback state and progress
    #[command(alias = "now-playing")]
    Now,
    /// Resume playback, play a song by title, or open local audio files
    #[command(
        after_help = "Examples:\n  vibes play\n  vibes play \"Teardrop\"\n  vibes play ./song.flac\n  vibes play --library"
    )]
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
        /// One quoted song title for YouTube Music, or trusted local WAV, FLAC, MP3 or Ogg files
        #[arg(value_name="TITLE_OR_FILE",num_args=0..=400)]
        files: Vec<PathBuf>,
    },
    /// Pause playback
    Pause,
    /// Play the next song
    Next,
    /// Play the previous song
    #[command(alias = "previous")]
    Prev,
    /// Set player volume from 0 to 100
    Volume {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
        percent: u8,
    },
    /// List upcoming songs in playback order
    Queue,
    /// Choose a playlist for the current song in the running YouTube Music player
    Add,
    /// Remove the remembered YouTube sign-in from this OS account
    Logout,
    /// YouTube Music with audio, playlist edits and public comments (private Linux preview)
    #[command(long_flag = "youtube")]
    Login {
        /// Check registration offline and, with --authorized-audio, verify the yt-dlp version
        #[arg(long)]
        check: bool,
        /// Use in-app playback (default). With --check, also verify audio helpers
        #[arg(long)]
        authorized_audio: bool,
        /// Open songs in YouTube Music in a browser instead of playing in Vibes
        #[arg(long, conflicts_with = "authorized_audio")]
        browser_player: bool,
        /// Personalize Browse, Related and automatic radio with a private ytmusicapi session file. Requires provider permission and risks account suspension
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
        /// Skip all on-disk YouTube caches including saved audio for this session
        #[arg(long)]
        no_cache: bool,
        /// Private Google Desktop app JSON file (defaults to the Vibes config directory)
        #[arg(long)]
        client_file: Option<PathBuf>,
    },
    /// Manage the local YouTube cache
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
    /// Install the vibes command and terminal themes, report capabilities and choose a source
    Setup {
        /// Check capabilities without installing the command or themes
        #[arg(long)]
        check: bool,
    },
    /// Create or validate a readable TOML configuration
    Config {
        #[command(subcommand)]
        action: ConfigCommand,
    },
    Version,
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
    /// Delete cached metadata and saved audio without changing YouTube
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
    if cli.spotify {
        if cli.cmd.is_some() {
            return fail(json, 2, "invalid_input", "Use --spotify on its own");
        }
        return fail(
            json,
            4,
            "spotify_unavailable",
            "Spotify requires the separate test build. Run ./vibes --spotify there. See INSTALL_SPOTIFY_STREAM.md",
        );
    }
    if let Some(request) = cli.cmd.as_ref().and_then(remote::request) {
        if cli.demo {
            return fail(
                json,
                2,
                "invalid_input",
                "Run player controls outside the demo",
            );
        }
        return remote::run(request, json);
    }
    if matches!(&cli.cmd, Some(Command::Play { files, library:false, .. }) if files.is_empty()) {
        return fail(
            json,
            2,
            "invalid_input",
            "Supply a file for local playback options",
        );
    }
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
                "Local YouTube cache cleared, including saved audio. YouTube is unchanged.",
            )
        } else {
            fail(
                json,
                3,
                "cache_unavailable",
                "Close other Vibes sessions and check private cache permissions",
            )
        };
    }
    let version = env!("CARGO_PKG_VERSION");
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    // Transport commands have already returned. Reserve the full session,
    // including the source picker, sign-in and background local playback.
    let starts_player = !cli.demo
        && !json
        && match cli.cmd {
            None | Some(Command::Login { check: false, .. } | Command::Setup { check: false }) => {
                tty
            }
            Some(Command::Play {
                silent: false,
                background,
                ..
            }) => tty || background,
            _ => false,
        };
    let instance = if starts_player {
        match Instance::acquire() {
            Ok(instance) => Some(instance),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::AddrInUse
                ) =>
            {
                return fail(
                    false,
                    5,
                    "already_running",
                    "A player is already running. Return to it or quit it before starting another.",
                );
            }
            Err(_) => {
                return fail(
                    false,
                    3,
                    "runtime_unavailable",
                    "Cannot reserve the player. Check that XDG_RUNTIME_DIR is private and owned by you.",
                );
            }
        }
    } else {
        None
    };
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
    let interactive_setup =
        matches!(cli.cmd, Some(Command::Setup { check: false })) && tty && !json;
    // Honor the validated privacy setting before starting a player or any
    // workers. Offline checks and one-shot commands never start the logger.
    if interactive_setup
        || matches!(
            cli.cmd,
            None | Some(Command::Play { .. } | Command::Login { check: false, .. })
        )
    {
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
            browser_player,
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
                match (check, authorized_audio) {
                    (false, _) => youtube::Launch::Interactive,
                    (true, false) => youtube::Launch::CheckClient,
                    (true, true) => youtube::Launch::CheckAudio,
                },
                json,
                &config,
                youtube::LoginOptions {
                    instance: instance.as_ref(),
                    authorized_audio: !browser_player,
                    music_home,
                    comments: !read_only,
                    remember,
                    auto_resume: false,
                    no_cache,
                },
                (source, input),
            )
        }
        Some(
            Command::Now
            | Command::Pause
            | Command::Next
            | Command::Prev
            | Command::Volume { .. }
            | Command::Queue
            | Command::Add
            | Command::Logout
            | Command::Cache { .. },
        ) => {
            unreachable!("commands handled before settings")
        }
        Some(Command::Version) => success(json, json!({"version":version}), version),
        Some(Command::Config { .. }) => {
            success(json, json!({"schema_version":1}), "Configuration valid")
        }
        Some(Command::Setup { check }) => {
            let status = setup::report(json, tty, &config, check);
            if interactive_setup && status == ExitCode::SUCCESS {
                choose(config, source, input, true, instance.as_ref())
            } else {
                status
            }
        }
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
                    "Vibes {version} · offline demo\nTerminal attached: {tty}\nSimulated playback · AI disabled · network skipped\nLocal playback via mpv ({mpv})\nAudio device not probed. yt-dlp path {}. JavaScript, database and keyring unused\nYouTube sign-in preview available. Run vibes login --check. In-app playback requires permission. For browser audio use vibes --youtube --browser-player.",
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
        None if !cli.demo => choose(config, source, input, false, instance.as_ref()),
        None | Some(Command::Play { .. }) => launch(cli.cmd, config, source, input),
    }
}

fn choose(
    config: vibes::config::Config,
    source: Source,
    input: InputOptions,
    setup: bool,
    instance: Option<&Instance>,
) -> ExitCode {
    use setup::chooser::{Start, choose};
    match choose(&config, setup, source.path().is_some()) {
        Ok(Start::Exit(code)) => code.into(),
        Ok(Start::Demo) => run_player(config, source, input, None, false, false),
        Ok(Start::Local(files)) => run_player(config, source, input, Some(*files), false, false),
        Ok(Start::YouTube) => youtube::login(
            None,
            youtube::Launch::Interactive,
            false,
            &config,
            youtube::LoginOptions {
                instance,
                authorized_audio: true,
                music_home: None,
                comments: true,
                remember: false,
                auto_resume: source.path().is_some(),
                no_cache: false,
            },
            (source, input),
        ),
        Err(_) => fail(
            false,
            1,
            "terminal_error",
            "Could not open source selection. Try vibes --demo",
        ),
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
    run_player(config, source, input, files, background, mpris)
}

fn run_player(
    config: vibes::config::Config,
    source: Source,
    input: InputOptions,
    files: Option<local::Selection>,
    background: bool,
    mpris: bool,
) -> ExitCode {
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
