//! Standalone capability experiment. The player has no dependency on this example.
#![forbid(unsafe_code)]
mod demo;
mod live;
mod terminal;

use clap::Parser;
mod runner;
use runner::{Result, Stop};
use std::process::ExitCode;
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
    runner::run(args.no_config, args.check_live, async |ui| {
        if args.check_live {
            live::run(ui).await
        } else {
            demo::run(ui).await
        }
    })
}
