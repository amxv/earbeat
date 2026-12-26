use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(version, about = env!("CARGO_PKG_DESCRIPTION"))]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print heart rate readings, one a second, until Ctrl-C.
    #[command(after_help = LIVE_HELP)]
    Live(LiveArgs),
    /// Start monitoring in the menu bar app.
    #[cfg(target_os = "macos")]
    Start,
    /// Stop monitoring and give the AirPods session back to macOS.
    #[cfg(target_os = "macos")]
    Stop,
    /// Show whether Earbeat is monitoring, and the latest reading.
    #[cfg(target_os = "macos")]
    Status {
        /// Print one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Runs inside the menu bar app.
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    Engine {
        /// The Bluetooth helper to use.
        #[arg(long)]
        bridge: Option<PathBuf>,
    },
    /// Enable, disable, or inspect daily automatic upgrades.
    AutoUpdate {
        #[command(subcommand)]
        action: AutoUpdateAction,
    },
    /// Install the latest release or check for updates.
    Upgrade {
        /// Only say if there is a newer version.
        #[arg(long)]
        check: bool,
        /// Reserved for the daily system scheduler.
        #[arg(long, hide = true, conflicts_with = "check")]
        automatic: bool,
    },
}

const LIVE_HELP: &str = "Examples:
  earbeat live
  earbeat live --seconds 60 --csv workout.csv
  earbeat live --json | jq .bpm";

#[derive(Debug, Args)]
pub struct LiveArgs {
    /// Stop after this many seconds, counted from the start.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    pub seconds: Option<u64>,
    /// Print one JSON object per line.
    #[arg(long)]
    pub json: bool,
    /// Also append time,bpm lines to this file.
    #[arg(long, value_name = "FILE")]
    pub csv: Option<PathBuf>,
    /// Bluetooth address of the AirPods, if they can't be found by name.
    #[cfg(target_os = "linux")]
    #[arg(long, value_name = "ADDRESS")]
    pub device: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum AutoUpdateAction {
    /// Enable daily update checks and installation.
    On,
    /// Disable daily automatic updates.
    Off,
    /// Show the saved setting and last check time.
    Status,
}
