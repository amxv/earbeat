//! Keeps readings coming for as long as they are wanted.
//!
//! Every new session can interrupt music, so the monitor holds one session for as long as it can, and
//! never pulls the AirPods away from another device unless the user has just asked for readings.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::core::session::{Output, Session};
use crate::link::{Link, LinkCommand, LinkEvent, Links};
use crate::wire::{self, Message, State};

/// For what the helper does not announce by itself: a new pairing, or Bluetooth being allowed.
const POLL: Duration = Duration::from_secs(10);
/// Opening takes a fraction of a second. When it takes longer, a new helper works better than waiting.
const OPEN_WAIT: Duration = Duration::from_secs(2);
const CONNECT_WAIT: Duration = Duration::from_secs(20);
/// Between the AirPods connecting and our channel, so that audio is set up first.
const CONNECTED_PAUSE: Duration = Duration::from_secs(3);
/// Values come every second. After this long without one, the sensor is stuck.
const SILENCE: Duration = Duration::from_secs(8);
/// The AirPods return to macOS about 10 seconds after we let go.
const REST: Duration = Duration::from_secs(12);
/// Values resume within two seconds of the AirPods going back in, or not at all.
const BACK_IN: Duration = Duration::from_secs(3);
const MAX_FAILURES: u32 = 5;

enum Stage {
    Idle,
    /// Waits out a failure, or the end of the previous helper.
    Paused {
        until: Instant,
    },
    /// Asked for the device. No timeout: macOS may be asking the user about Bluetooth.
    Probing,
    /// Not usable now. The link reports when AirPods connect or disconnect.
    Waiting {
        next: Option<Instant>,
    },
    Connecting {
        until: Instant,
    },
    Ready {
        at: Instant,
    },
    Opening {
        until: Instant,
    },
    Running {
        session: Session,
        last_value: Instant,
        /// AirPods in an ear, once they have said so.
        worn: Option<usize>,
        /// This session has had values.
        valued: bool,
    },
    Closing {
        close_at: Option<Instant>,
        until: Instant,
    },
}

pub struct Monitor<L: Links> {
    links: L,
    link: Option<Box<dyn Link>>,
    number: u64,
    stage: Stage,
    wanted: bool,
    may_connect: bool,
    failures: u32,
    /// Times in a row that the sensor was stuck.
    silences: u32,
    /// Until when macOS keeps the AirPods.
    rest: Option<Instant>,
    state: State,
    bpm: Option<u8>,
    messages: Vec<Message>,
}

impl<L: Links> Monitor<L> {
    pub fn new(links: L) -> Self {
        Self {
            links,
            link: None,
            number: 0,
            stage: Stage::Idle,
            wanted: false,
            may_connect: false,
            failures: 0,
            silences: 0,
            rest: None,
            state: State::Off,
            bpm: None,
            messages: vec![],
        }
    }

    pub fn status(&self) -> Message {
        Message::Status {
            state: self.state,
            monitoring: self.wanted,
            message: self.state.message().to_owned(),
            bpm: self.bpm,
        }
    }

    pub fn take_messages(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.messages)
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.stage, Stage::Idle)
    }

    /// The user asks for readings now, which may connect the AirPods to this computer.
    pub fn start(&mut self, now: Instant) {
        let settled = matches!(
            self.stage,
            Stage::Running { .. } | Stage::Opening { .. } | Stage::Ready { .. }
        );
        if !(self.wanted && settled) {
            self.may_connect = true;
            self.failures = 0;
            self.silences = 0;
        }
        self.resume(now);
        if let Stage::Waiting { next } = &mut self.stage {
            *next = Some(now);
            self.show(State::Connecting);
        }
    }

    /// Reads whenever the AirPods are connected, without connecting them.
    pub fn resume(&mut self, now: Instant) {
        if self.wanted {
            return;
        }
        self.wanted = true;
        if self.is_idle() {
            self.stage = Stage::Paused { until: now };
        }
        self.announce(State::Connecting);
    }

    pub fn stop(&mut self, now: Instant) {
        if !self.wanted {
            return;
        }
        self.wanted = false;
        self.may_connect = false;
        if let Stage::Running { .. } = self.stage {
            self.close(now);
        } else if !matches!(self.stage, Stage::Closing { .. }) {
            self.link = None;
            self.stage = Stage::Idle;
        }
        self.announce(State::Off);
    }

    pub fn event(&mut self, number: u64, event: LinkEvent, now: Instant) {
        if number != self.number || self.link.is_none() {
            return;
        }
        match event {
            LinkEvent::Device { paired, connected } => self.device(paired, connected, now),
            LinkEvent::Denied => {
                self.wait(State::Denied, now);
            }
            LinkEvent::Opened => {
                if matches!(self.stage, Stage::Opening { .. }) {
                    let (session, outputs) = Session::start(now);
                    self.stage = Stage::Running {
                        session,
                        last_value: now,
                        worn: None,
                        valued: false,
                    };
                    self.apply(outputs, now);
                }
            }
            LinkEvent::Received(packet) => {
                debug(|| format!("Received({packet:02x?})"));
                if let Stage::Running { session, .. } = &mut self.stage {
                    let outputs = session.receive(&packet, now);
                    self.apply(outputs, now);
                }
            }
            LinkEvent::Closed(reason) => match self.stage {
                Stage::Closing { .. } => self.closed(now),
                _ => self.lose(&reason, now),
            },
        }
    }

    /// When `tick` has something to do next. Until then, only events matter.
    pub fn deadline(&self) -> Option<Instant> {
        match &self.stage {
            Stage::Idle | Stage::Probing => None,
            Stage::Waiting { next } => *next,
            Stage::Paused { until } | Stage::Connecting { until } | Stage::Opening { until } => {
                Some(*until)
            }
            Stage::Ready { at } => Some(*at),
            Stage::Running {
                session,
                last_value,
                ..
            } => match session.is_streaming() {
                true if self.state == State::NotWorn => None,
                true => Some(*last_value + SILENCE),
                false => session.deadline(),
            },
            Stage::Closing { close_at, until } => Some(close_at.unwrap_or(*until)),
        }
    }

    pub fn tick(&mut self, now: Instant) {
        match &mut self.stage {
            Stage::Paused { until } if now >= *until => {
                self.number += 1;
                match self.links.fresh(self.number) {
                    Ok(link) => {
                        self.link = Some(link);
                        self.stage = Stage::Probing;
                        self.send(LinkCommand::Status);
                    }
                    Err(error) => self.lose(&error.to_string(), now),
                }
            }
            Stage::Waiting { next } => {
                if next.take_if(|at| now >= *at).is_some() {
                    self.send(LinkCommand::Status);
                }
            }
            Stage::Connecting { until } if now >= *until => self.wait(State::Waiting, now),
            Stage::Ready { at } if now >= *at => {
                self.stage = Stage::Opening {
                    until: now + OPEN_WAIT,
                };
                self.send(LinkCommand::Open);
            }
            Stage::Opening { until } if now >= *until => self.lose("the channel did not open", now),
            Stage::Running {
                session,
                last_value,
                worn,
                ..
            } => {
                let mut outputs = session.tick(now);
                let silent = session.is_streaming()
                    && self.state != State::NotWorn
                    && now - *last_value >= SILENCE;
                let worn = *worn;
                if silent && worn.is_none() {
                    // AirPods in the ears report that when they are asked for values.
                    outputs.extend(session.ask_again());
                }
                self.apply(outputs, now);
                if silent && worn != Some(2) {
                    self.show(State::NotWorn);
                } else if silent {
                    self.silences += 1;
                    self.hand_back(State::NoSignal, now);
                }
            }
            Stage::Closing { close_at, until } => {
                if close_at.take_if(|at| now >= *at).is_some() {
                    self.send(LinkCommand::Close);
                } else if now >= *until {
                    self.closed(now);
                }
            }
            _ => {}
        }
    }

    fn device(&mut self, paired: bool, connected: bool, now: Instant) {
        let just_connected = match self.stage {
            Stage::Probing => false,
            Stage::Waiting { .. } | Stage::Connecting { .. } => true,
            _ => return,
        };
        if !paired {
            self.wait(State::NotPaired, now);
        } else if !connected {
            self.failures = 0;
            if std::mem::take(&mut self.may_connect) {
                self.stage = Stage::Connecting {
                    until: now + CONNECT_WAIT,
                };
                self.show(State::Connecting);
                self.send(LinkCommand::Connect);
            } else {
                self.wait(State::Waiting, now);
            }
        } else if self.failures >= MAX_FAILURES {
            // Every attempt can interrupt music, so wait for a reconnect or for the user.
            self.wait(State::Failed, now);
        } else {
            self.may_connect = false;
            self.stage = Stage::Ready {
                at: if just_connected {
                    now + CONNECTED_PAUSE
                } else {
                    now
                },
            };
            self.show(State::Connecting);
        }
    }

    fn apply(&mut self, outputs: Vec<Output>, now: Instant) {
        for output in outputs {
            match output {
                Output::Send(packet) => self.send(LinkCommand::Send(packet)),
                Output::Refused => {
                    return self.lose("the AirPods would not hand over the session", now);
                }
                Output::Streaming if self.state == State::NotWorn => {}
                Output::Streaming => {
                    if let Stage::Running { last_value, .. } = &mut self.stage {
                        *last_value = now;
                    }
                    self.show(State::WarmingUp);
                }
                Output::Worn(count) => {
                    let Stage::Running {
                        last_value,
                        worn,
                        valued,
                        ..
                    } = &mut self.stage
                    else {
                        return;
                    };
                    *worn = Some(count);
                    if self.state == State::NotWorn {
                        *last_value = now + BACK_IN - SILENCE;
                    }
                    if count == 0 && *valued {
                        // Put back in while macOS has them, the sensor works at once.
                        return self.hand_back(State::NotWorn, now);
                    }
                    if count < 2 {
                        self.show(State::NotWorn);
                    } else if self.state == State::NotWorn {
                        self.show(State::WarmingUp);
                    }
                }
                Output::Reading(reading) => {
                    if let Stage::Running {
                        last_value, valued, ..
                    } = &mut self.stage
                    {
                        *valued = true;
                        *last_value = now;
                    }
                    self.failures = 0;
                    self.silences = 0;
                    if reading.settled {
                        self.bpm = Some(reading.bpm);
                        self.show(State::Live);
                        self.messages.push(Message::Reading {
                            time: wire::now(),
                            bpm: reading.bpm,
                        });
                    } else if self.state != State::Live {
                        self.show(State::WarmingUp);
                    }
                }
            }
        }
    }

    fn lose(&mut self, reason: &str, now: Instant) {
        debug(|| reason.to_owned());
        self.link = None;
        self.failures += 1;
        self.stage = Stage::Paused {
            until: now + Duration::from_secs(1 << (self.failures - 1).min(3)),
        };
        self.show(State::Connecting);
    }

    /// Lets macOS have the AirPods for a moment. When one is put in during our session, they swap roles
    /// and the sensor stays silent until macOS has had them again. Nothing we can send wakes it.
    fn hand_back(&mut self, state: State, now: Instant) {
        // Handing over can interrupt music, so take longer each time it doesn't help.
        self.rest = Some(now + REST * 5_u32.pow(self.silences.saturating_sub(1).min(2)));
        self.close(now);
        self.show(state);
    }

    fn close(&mut self, now: Instant) {
        if let Stage::Running { session, .. } = &mut self.stage {
            let outputs = session.stop();
            self.apply(outputs, now);
            self.stage = Stage::Closing {
                close_at: Some(now + Duration::from_millis(300)),
                until: now + Duration::from_secs(4),
            };
        }
    }

    fn closed(&mut self, now: Instant) {
        self.link = None;
        self.stage = if self.wanted {
            Stage::Paused {
                until: self.rest.take().unwrap_or(now + Duration::from_secs(2)),
            }
        } else {
            Stage::Idle
        };
    }

    fn wait(&mut self, state: State, now: Instant) {
        self.stage = Stage::Waiting {
            next: match state {
                State::Waiting | State::Failed => None,
                _ => Some(now + POLL),
            },
        };
        self.show(state);
    }

    fn send(&mut self, command: LinkCommand) {
        debug(|| format!("{command:02x?}"));
        if let Some(link) = &mut self.link {
            link.send(command);
        }
    }

    fn show(&mut self, state: State) {
        if self.state != state {
            self.announce(state);
        }
    }

    fn announce(&mut self, state: State) {
        self.state = state;
        if state != State::Live {
            self.bpm = None;
        }
        self.messages.push(self.status());
    }
}

/// `EARBEAT_DEBUG=1` shows each step on stderr.
fn debug(line: impl FnOnce() -> String) {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var_os("EARBEAT_DEBUG").is_some());
    if *ON {
        eprintln!("{} {}", wire::now(), line());
    }
}

#[cfg(test)]
#[path = "monitor_tests.rs"]
mod tests;
