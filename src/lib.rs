pub mod cli;
pub mod commands;
pub mod core;
pub mod link;
pub mod monitor;
pub mod wire;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command};

pub fn run() -> Result<()> {
    run_with(Cli::parse())
}

pub fn run_with(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Live(args) => commands::live::run(args),
        #[cfg(target_os = "macos")]
        Command::Start => commands::control::start(),
        #[cfg(target_os = "macos")]
        Command::Stop => commands::control::stop(),
        #[cfg(target_os = "macos")]
        Command::Status { json } => commands::control::status(json),
        #[cfg(target_os = "macos")]
        Command::Engine { bridge } => commands::engine::run(bridge),
        Command::AutoUpdate { action } => commands::auto_update::run(action),
        Command::Upgrade { check, automatic } => commands::upgrade::run(check, automatic),
    }
}
