//! `earbeat live`: readings from the menu bar app on macOS, or straight from the AirPods on Linux.

use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::cli::LiveArgs;
use crate::wire::{Message, State};

pub fn run(args: LiveArgs) -> Result<()> {
    let mut csv = match &args.csv {
        Some(path) => Some(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .with_context(|| format!("Cannot write {}", path.display()))?,
        ),
        None => None,
    };
    let source = source(&args)?;
    let end = args
        .seconds
        .map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let result = print(&source.messages, args.json, end, |line| match &mut csv {
        Some(file) => file.write_all(line.as_bytes()),
        None => Ok(()),
    });
    source.finish();
    result
}

fn print(
    messages: &Receiver<Message>,
    json: bool,
    end: Option<Instant>,
    mut record: impl FnMut(&str) -> io::Result<()>,
) -> Result<()> {
    let mut any = false;
    loop {
        let wait = end.map_or(Duration::MAX, |end| {
            end.saturating_duration_since(Instant::now())
        });
        let message = match messages.recv_timeout(wait) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) if any => return Ok(()),
            Err(RecvTimeoutError::Timeout) => bail!("There were no readings in that time"),
            Err(RecvTimeoutError::Disconnected) => bail!("Earbeat quit"),
        };
        match message {
            Message::Status {
                state: State::Off, ..
            } => {
                eprintln!("Monitoring was stopped.");
                return Ok(());
            }
            Message::Status { state, message, .. } if state.needs_user() => bail!(message),
            Message::Status {
                state: State::Live, ..
            } => {}
            Message::Status { message, .. } => eprintln!("{message}."),
            Message::Reading { time, bpm } => {
                any = true;
                let line = if json {
                    format!(r#"{{"time":"{time}","bpm":{bpm}}}"#)
                } else {
                    format!("{}  {bpm:>3} BPM", time.get(11..19).unwrap_or(&time))
                };
                record(&format!("{time},{bpm}\n")).context("Cannot write the CSV file")?;
                match writeln!(io::stdout(), "{line}") {
                    // The reader, such as `head`, has seen enough.
                    Err(error) if error.kind() == ErrorKind::BrokenPipe => return Ok(()),
                    other => other?,
                }
            }
        }
    }
}

struct Source {
    messages: Receiver<Message>,
    #[cfg(target_os = "linux")]
    worker: linux::Worker,
}

#[cfg(target_os = "macos")]
fn source(_: &LiveArgs) -> Result<Source> {
    use super::control::App;

    let mut app = App::open()?;
    app.send("start")?;
    Ok(Source {
        messages: app.messages(),
    })
}

#[cfg(target_os = "macos")]
impl Source {
    /// The app keeps monitoring: starting and stopping often is what interrupts music.
    fn finish(self) {}
}

#[cfg(target_os = "linux")]
fn source(args: &LiveArgs) -> Result<Source> {
    let (messages, worker) = linux::start(args.device.clone())?;
    Ok(Source { messages, worker })
}

#[cfg(target_os = "linux")]
impl Source {
    fn finish(self) {
        self.worker.stop();
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use anyhow::Result;

    use crate::link::LinkEvent;
    use crate::link::bluez::BluezLinks;
    use crate::monitor::Monitor;
    use crate::wire::Message;

    enum Event {
        Link(u64, LinkEvent),
        Stop,
    }

    pub struct Worker {
        events: Sender<Event>,
        thread: JoinHandle<()>,
    }

    impl Worker {
        pub fn stop(self) {
            let _ = self.events.send(Event::Stop);
            let _ = self.thread.join();
        }
    }

    pub fn start(device: Option<String>) -> Result<(Receiver<Message>, Worker)> {
        let (events, incoming) = channel();
        let interrupted = events.clone();
        ctrlc::set_handler(move || {
            let _ = interrupted.send(Event::Stop);
        })?;
        let from_link = events.clone();
        let mut monitor = Monitor::new(BluezLinks {
            device,
            sink: Arc::new(move |number, event| {
                let _ = from_link.send(Event::Link(number, event));
            }),
        });
        let (sender, messages) = channel();
        let thread = thread::spawn(move || {
            monitor.start(Instant::now());
            let mut stopping = false;
            while !(stopping && monitor.is_idle()) {
                monitor.tick(Instant::now());
                for message in monitor.take_messages() {
                    let _ = sender.send(message);
                }
                let wait = monitor.deadline().map_or(Duration::MAX, |at| {
                    at.saturating_duration_since(Instant::now())
                });
                match incoming.recv_timeout(wait) {
                    Ok(Event::Link(number, event)) => monitor.event(number, event, Instant::now()),
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => {
                        stopping = true;
                        monitor.stop(Instant::now());
                    }
                }
            }
        });
        Ok((messages, Worker { events, thread }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    fn status(state: State) -> Message {
        Message::Status {
            state,
            monitoring: true,
            message: state.message().into(),
            bpm: None,
        }
    }

    #[test]
    fn records_readings_until_monitoring_stops() {
        let (sender, messages) = channel();
        sender.send(status(State::WarmingUp)).unwrap();
        sender
            .send(Message::Reading {
                time: "2026-12-26T10:00:01+0530".into(),
                bpm: 72,
            })
            .unwrap();
        sender.send(status(State::Off)).unwrap();
        let mut csv = String::new();
        print(&messages, true, None, |line| {
            csv.push_str(line);
            Ok(())
        })
        .unwrap();
        assert_eq!(csv, "2026-12-26T10:00:01+0530,72\n");
    }

    #[test]
    fn fails_when_the_user_has_to_act_or_nothing_arrives() {
        let (sender, messages) = channel();
        sender.send(status(State::NotPaired)).unwrap();
        let error = print(&messages, false, None, |_| Ok(())).unwrap_err();
        assert!(error.to_string().contains("No AirPods"));
        assert!(print(&messages, false, Some(Instant::now()), |_| Ok(())).is_err());
    }
}
