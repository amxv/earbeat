//! One control session, from handshake to release, on a channel that is already open.
//!
//! macOS usually holds the AirPods session. Asking for it makes the AirPods drop macOS, but they then
//! refuse us until the session is released, so a refused handshake is followed by a release and a
//! second handshake.

use std::time::{Duration, Instant};

use super::Reading;
use super::packets::{self, Sensor};

/// The AirPods answer within a few hundredths of a second, or not at all.
const REPLY_WAIT: Duration = Duration::from_millis(600);
/// They describe themselves right after the handshake: which sensors are on, and if they are worn.
const REPORT_WAIT: Duration = Duration::from_millis(400);
/// Switching the sensor on while music plays can knock the AirPods off Bluetooth unless the link has
/// had time to settle. It is nearly always on already.
const SETTLE: Duration = Duration::from_secs(6);
const SENSOR_START: Duration = Duration::from_secs(1);
const MAX_HANDSHAKES: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Send(Vec<u8>),
    /// Values should come from now on.
    Streaming,
    /// How many AirPods are in an ear, when that changes.
    Worn(usize),
    Reading(Reading),
    /// The AirPods would not hand over the session.
    Refused,
}

#[derive(Debug)]
enum Phase {
    Handshake {
        until: Instant,
    },
    Release {
        until: Instant,
    },
    Reporting {
        until: Instant,
        sensor_on: bool,
    },
    Settling {
        until: Instant,
    },
    SensorStarting {
        until: Instant,
    },
    /// Nobody wears the AirPods, so the sensor rests.
    Quiet,
    Streaming,
    Ended,
}

#[derive(Debug)]
pub struct Session {
    phase: Phase,
    handshakes: u32,
    sequence: u32,
    worn: Option<usize>,
}

impl Session {
    pub fn start(now: Instant) -> (Self, Vec<Output>) {
        let mut session = Self {
            phase: Phase::Ended,
            handshakes: 0,
            sequence: 0,
            worn: None,
        };
        let outputs = session.handshake(now);
        (session, outputs)
    }

    pub fn is_streaming(&self) -> bool {
        matches!(self.phase, Phase::Streaming)
    }

    pub fn receive(&mut self, packet: &[u8], now: Instant) -> Vec<Output> {
        let mut outputs = vec![];
        if let Some(worn) = packets::worn(packet)
            && self.worn.replace(worn) != Some(worn)
        {
            outputs.push(Output::Worn(worn));
        }
        outputs.extend(match &mut self.phase {
            Phase::Handshake { .. } => match packets::handshake_reply(packet) {
                Some(true) => self.set_up(now),
                Some(false) => self.release(now),
                None => vec![],
            },
            Phase::Release { .. } if packets::is_release_reply(packet) => self.handshake(now),
            Phase::Reporting { sensor_on, .. } => {
                *sensor_on |= packets::reports_sensor_on(packet);
                if *sensor_on && self.worn.is_some() {
                    self.stream_heart_rate()
                } else {
                    vec![]
                }
            }
            Phase::Quiet if self.worn != Some(0) => self.stream_heart_rate(),
            Phase::Streaming if self.worn == Some(0) => {
                self.phase = Phase::Quiet;
                vec![self.stream(Sensor::HeartRate, false)]
            }
            Phase::Streaming => packets::reading(packet)
                .map(Output::Reading)
                .into_iter()
                .collect(),
            _ => vec![],
        });
        outputs
    }

    pub fn tick(&mut self, now: Instant) -> Vec<Output> {
        match self.phase {
            Phase::Handshake { until } if now >= until => self.release(now),
            Phase::Release { until } if now >= until => self.handshake(now),
            Phase::Reporting { until, sensor_on } if now >= until => {
                if sensor_on {
                    return self.stream_heart_rate();
                }
                self.phase = Phase::Settling {
                    until: now + SETTLE,
                };
                vec![]
            }
            Phase::Settling { until } if now >= until => {
                self.phase = Phase::SensorStarting {
                    until: now + SENSOR_START,
                };
                vec![Output::Send(packets::SENSOR_ON.to_vec())]
            }
            Phase::SensorStarting { until } if now >= until => self.stream_heart_rate(),
            _ => vec![],
        }
    }

    /// When `tick` has something to do next.
    pub fn deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Handshake { until }
            | Phase::Release { until }
            | Phase::Reporting { until, .. }
            | Phase::Settling { until }
            | Phase::SensorStarting { until } => Some(until),
            Phase::Quiet | Phase::Streaming | Phase::Ended => None,
        }
    }

    /// Asks for values once more, which also makes worn AirPods say that they are.
    pub fn ask_again(&mut self) -> Vec<Output> {
        vec![self.stream(Sensor::HeartRate, true)]
    }

    /// Stops the sensor and hands the session back.
    pub fn stop(&mut self) -> Vec<Output> {
        self.phase = Phase::Ended;
        vec![
            self.stream(Sensor::HeartRate, false),
            Output::Send(packets::RELEASE.to_vec()),
        ]
    }

    fn handshake(&mut self, now: Instant) -> Vec<Output> {
        if self.handshakes == MAX_HANDSHAKES {
            self.phase = Phase::Ended;
            return vec![Output::Refused];
        }
        self.handshakes += 1;
        self.phase = Phase::Handshake {
            until: now + REPLY_WAIT,
        };
        vec![Output::Send(packets::HANDSHAKE.to_vec())]
    }

    fn release(&mut self, now: Instant) -> Vec<Output> {
        self.phase = Phase::Release {
            until: now + REPLY_WAIT,
        };
        vec![Output::Send(packets::RELEASE.to_vec())]
    }

    fn set_up(&mut self, now: Instant) -> Vec<Output> {
        self.phase = Phase::Reporting {
            until: now + REPORT_WAIT,
            sensor_on: false,
        };
        let mut outputs: Vec<_> = packets::SETUP
            .iter()
            .map(|p| Output::Send(p.to_vec()))
            .collect();
        // Stopping any stream makes the AirPods list their sensors and which ones are on.
        outputs.push(self.stream(Sensor::HeadTracking, false));
        outputs
    }

    fn stream_heart_rate(&mut self) -> Vec<Output> {
        if self.worn == Some(0) {
            self.phase = Phase::Quiet;
            return vec![];
        }
        self.phase = Phase::Streaming;
        vec![self.stream(Sensor::HeartRate, true), Output::Streaming]
    }

    fn stream(&mut self, sensor: Sensor, on: bool) -> Output {
        self.sequence += 1;
        Output::Send(packets::stream(self.sequence, sensor, on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCEPT: &[u8] = &[1, 0, 4, 0, 0, 0];
    const REFUSE: &[u8] = &[1, 0, 4, 0, 0x85, 0];
    const RELEASED: &[u8] = &[3, 0, 4, 0, 0, 0];
    const WORN: &[u8] = &[4, 0, 4, 0, 6, 0, 0, 1];
    const NOT_WORN: &[u8] = &[4, 0, 4, 0, 6, 0, 1, 2];

    fn send(packet: &[u8]) -> Vec<Output> {
        vec![Output::Send(packet.to_vec())]
    }

    fn heart_rate(sequence: u32, on: bool, then: Output) -> Vec<Output> {
        let packet = packets::stream(sequence, Sensor::HeartRate, on);
        vec![Output::Send(packet), then]
    }

    fn accepted(now: Instant) -> Session {
        let (mut session, _) = Session::start(now);
        session.receive(ACCEPT, now);
        session
    }

    #[test]
    fn takes_the_session_over_from_macos() {
        let now = Instant::now();
        let (mut session, first) = Session::start(now);
        assert_eq!(first, send(packets::HANDSHAKE));
        assert_eq!(session.receive(REFUSE, now), send(packets::RELEASE));
        assert_eq!(session.receive(RELEASED, now), send(packets::HANDSHAKE));
        assert_eq!(session.receive(ACCEPT, now).len(), 3);
    }

    #[test]
    fn streams_at_once_when_the_sensor_is_on() {
        let now = Instant::now();
        let mut session = accepted(now);
        assert_eq!(session.receive(packets::SENSOR_ON, now), vec![]);
        let packet = packets::stream(2, Sensor::HeartRate, true);
        assert_eq!(
            session.receive(WORN, now),
            [Output::Worn(1), Output::Send(packet), Output::Streaming]
        );
        assert!(session.is_streaming());
    }

    #[test]
    fn streams_when_the_airpods_do_not_say_if_they_are_worn() {
        let now = Instant::now();
        let mut session = accepted(now);
        session.receive(packets::SENSOR_ON, now);
        assert_eq!(
            session.tick(now + REPORT_WAIT),
            heart_rate(2, true, Output::Streaming)
        );
    }

    #[test]
    fn reports_each_change_of_ears_once() {
        let now = Instant::now();
        let mut session = accepted(now);
        assert_eq!(session.receive(WORN, now), [Output::Worn(1)]);
        assert_eq!(session.receive(WORN, now), []);
        assert_eq!(session.receive(NOT_WORN, now), [Output::Worn(0)]);
    }

    #[test]
    fn rests_the_sensor_while_nobody_wears_the_airpods() {
        let now = Instant::now();
        let mut session = accepted(now);
        session.receive(NOT_WORN, now);
        assert_eq!(session.receive(packets::SENSOR_ON, now), []);
        let on = Output::Send(packets::stream(2, Sensor::HeartRate, true));
        assert_eq!(
            session.receive(WORN, now),
            [Output::Worn(1), on, Output::Streaming]
        );
        let off = Output::Send(packets::stream(3, Sensor::HeartRate, false));
        assert_eq!(session.receive(NOT_WORN, now), [Output::Worn(0), off]);
        assert!(!session.is_streaming());
    }

    #[test]
    fn lets_the_link_settle_before_switching_the_sensor_on() {
        let now = Instant::now();
        let mut session = accepted(now);
        let reported = now + REPORT_WAIT;
        assert_eq!(session.tick(reported), vec![]);
        assert_eq!(session.tick(reported + Duration::from_secs(5)), vec![]);
        assert_eq!(session.tick(reported + SETTLE), send(packets::SENSOR_ON));
        assert!(!session.is_streaming());
        session.tick(reported + SETTLE + SENSOR_START);
        assert!(session.is_streaming());
    }

    #[test]
    fn gives_up_after_five_silent_handshakes() {
        let mut now = Instant::now();
        let (mut session, _) = Session::start(now);
        for _ in 0..9 {
            now += REPLY_WAIT;
            assert_eq!(session.tick(now).len(), 1);
        }
        assert_eq!(session.tick(now + REPLY_WAIT), vec![Output::Refused]);
        assert_eq!(session.tick(now + REPLY_WAIT * 2), vec![]);
    }

    #[test]
    fn stopping_ends_the_stream_and_releases_the_session() {
        let (mut session, _) = Session::start(Instant::now());
        assert_eq!(
            session.stop(),
            heart_rate(1, false, Output::Send(packets::RELEASE.to_vec()))
        );
    }
}
