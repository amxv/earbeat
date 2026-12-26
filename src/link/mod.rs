//! What the monitor needs from Bluetooth, and one implementation per system.

use std::io;
use std::sync::Arc;

#[cfg(target_os = "linux")]
pub mod bluez;
#[cfg(target_os = "macos")]
pub mod bridge;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// Ask for a [`LinkEvent::Device`].
    Status,
    /// Connect the AirPods to this computer, then report as for `Status`.
    Connect,
    /// Open the control channel.
    Open,
    Send(Vec<u8>),
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    Device {
        paired: bool,
        connected: bool,
    },
    Opened,
    Received(Vec<u8>),
    Closed(String),
    /// The user has not allowed Bluetooth.
    Denied,
}

/// One connection attempt. Dropping it closes the channel.
pub trait Link: Send {
    fn send(&mut self, command: LinkCommand);
}

/// Where a link delivers its events, with the number the monitor gave that link.
pub type Sink = Arc<dyn Fn(u64, LinkEvent) + Send + Sync>;

/// Makes a fresh link for every attempt: on macOS only the first channel of a process is reliable.
pub trait Links {
    fn fresh(&mut self, number: u64) -> io::Result<Box<dyn Link>>;
}
