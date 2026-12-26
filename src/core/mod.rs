//! The AirPods protocol: bytes in, bytes and heart rate readings out.
//! Nothing here does I/O or reads a clock, so any platform can drive it.

pub mod packets;
pub mod session;

/// One heart rate value from the AirPods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub bpm: u8,
    /// False while the sensor warms up. Those values are far off.
    pub settled: bool,
}
