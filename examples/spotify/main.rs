//! Standalone capability experiment. The player has no dependency on this example.
#![forbid(unsafe_code)]
mod demo;
mod live;
mod terminal;

use clap::Parser;
use std::{
    io::{self, IsTerminal},
    process::ExitCode,
    time::Duration,
};
use terminal::Ui;
use tokio::signal::unix::{SignalKind, signal};
use vibes::config::files::{self, Source};

#[derive(Parser)]
#[command(
    about = "Standalone Spotify feasibility check. Defaults to a silent, offline simulation."
)]
struct Args {
    /// Ask for consent before checking a real account. No playback commands.
    #[arg(long)]
    check_live: bool,
    /// Use the built-in keys and theme.
    #[arg(long)]
    no_config: bool,
}

#[derive(Debug, PartialEq)]
enum Stop {
    Close,
    Interrupt,
    Terminal,
    Failure(&'static str),
}
type Result<T> = std::result::Result<T, Stop>;
impl From<vibes_spotify::Error> for Stop {
    fn from(error: vibes_spotify::Error) -> Self {
        Self::Failure(error.message())
    }
}
impl From<io::Error> for Stop {
    fn from(_: io::Error) -> Self {
        Self::Terminal
    }
}

async fn session(args: Args) -> Result<()> {
    let source = if args.no_config {
        Source::BuiltIn
    } else {
        files::default_path().map_or(Source::BuiltIn, Source::User)
    };
    let config = source
        .load(Default::default(), true)
        .map_err(|_| Stop::Failure("Check vibes config or try --no-config."))?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let mut ui = Ui::new(config)?;
    tokio::select! {
        _ = interrupt.recv() => Err(Stop::Interrupt),
        _ = terminate.recv() => Err(Stop::Interrupt),
        _ = hangup.recv() => Err(Stop::Interrupt),
        result = async {
            if args.check_live {live::run(&mut ui).await} else {demo::run(&mut ui).await}
        } => result,
    }
}

fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(e) if e.kind() == clap::error::ErrorKind::DisplayHelp => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(_) => {
            eprintln!("Use --help. Never supply keys or login data as arguments.");
            return 2.into();
        }
    };
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("Run in a private interactive terminal.");
        return 2.into();
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return 1.into();
    };
    let live = args.check_live;
    let result = runtime.block_on(session(args));
    runtime.shutdown_timeout(Duration::from_secs(1));
    if live {
        eprintln!("Local check closed. Remove access at https://www.spotify.com/account/apps/");
    }
    match result {
        Ok(()) | Err(Stop::Close) => ExitCode::SUCCESS,
        Err(Stop::Interrupt) => 130.into(),
        Err(Stop::Terminal) => {
            eprintln!("Terminal unavailable.");
            1.into()
        }
        Err(Stop::Failure(reason)) => {
            eprintln!("{reason}");
            4.into()
        }
    }
}
