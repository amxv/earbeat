//! What the engine tells the menu bar app and the command, as one JSON object per line.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Off,
    NotPaired,
    /// Paired, but not connected to this computer.
    Waiting,
    Connecting,
    WarmingUp,
    Live,
    /// Worn, but silent. The AirPods are going back to macOS for a moment.
    NoSignal,
    /// Connected, but not both in the ears.
    NotWorn,
    Denied,
    Failed,
}

impl State {
    pub fn message(self) -> &'static str {
        match self {
            Self::Off => "Monitoring is off",
            Self::NotPaired => "No AirPods are paired with this computer",
            Self::Waiting => "Waiting for your AirPods to connect",
            Self::Connecting => "Connecting to your AirPods",
            Self::WarmingUp => "Warming up. Keep the AirPods in your ears",
            Self::Live => "Reading your heart rate",
            Self::NoSignal => "Waking up the heart rate sensor. This takes about 20 seconds",
            Self::NotWorn => "Put both AirPods in to see your heart rate",
            Self::Denied => "Allow Bluetooth for Earbeat in System Settings > Privacy & Security",
            Self::Failed => {
                "The AirPods keep refusing. Put them in the case for a moment, then try again"
            }
        }
    }

    /// Nothing will change until the user does something.
    pub fn needs_user(self) -> bool {
        matches!(self, Self::NotPaired | Self::Denied | Self::Failed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Status {
        state: State,
        /// The user wants readings, whether or not there are any right now.
        monitoring: bool,
        message: String,
        /// The latest value, while the state is live.
        bpm: Option<u8>,
    },
    Reading {
        time: String,
        bpm: u8,
    },
}

pub fn now() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%dT%H:%M:%S%z")
        .to_string()
}
