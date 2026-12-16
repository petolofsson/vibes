use super::terminal::Ui;
use std::{
    io::{self, IsTerminal},
    process::ExitCode,
    time::Duration,
};
use tokio::signal::unix::{SignalKind, signal};
use vibes::config::files::{self, Source};
#[derive(Debug, PartialEq)]
pub(crate) enum Stop {
    Close,
    Interrupt,
    Terminal,
    Failure(&'static str),
}
pub(crate) type Result<T> = std::result::Result<T, Stop>;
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

async fn session(no_config: bool, entry: impl AsyncFnOnce(&mut Ui) -> Result<()>) -> Result<()> {
    let source = if no_config {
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
        result = entry(&mut ui) => result,
    }
}

pub fn run(
    no_config: bool,
    live: bool,
    entry: impl AsyncFnOnce(&mut Ui) -> Result<()>,
) -> ExitCode {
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
    let result = runtime.block_on(session(no_config, entry));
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
