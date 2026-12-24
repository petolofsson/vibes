#![forbid(unsafe_code)]
mod audio;
mod cli;
mod control;
mod desktop;
mod diagnostics;
mod local;
mod settings;
mod setup;
mod terminal;
mod youtube;

fn main() -> std::process::ExitCode {
    let status = cli::run();
    diagnostics::log::flush();
    status
}
