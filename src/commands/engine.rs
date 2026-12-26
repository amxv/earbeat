//! `earbeat engine`: the long-running half of the menu bar app.
//!
//! The app starts it, sends commands on stdin and reads messages from stdout. `earbeat live` and the
//! other commands do the same over a socket. When stdin ends, the app is gone: the engine gives the
//! AirPods session back and quits.

use std::env;
use std::fs::{self, File, Permissions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::control;
use crate::link::bridge::Bridges;
use crate::link::{LinkEvent, Links};
use crate::monitor::Monitor;
use crate::wire::Message;

enum Event {
    Link(u64, LinkEvent),
    Command { client: Option<u64>, line: String },
    Joined { client: u64, stream: UnixStream },
    Left { client: u64 },
    AppGone,
}

pub fn run(bridge: Option<PathBuf>) -> Result<()> {
    let program = match bridge {
        Some(path) => path,
        None => env::current_exe()?
            .canonicalize()?
            .with_file_name("earbeat-bridge"),
    };
    let folder = control::folder()?;
    fs::create_dir_all(&folder)?;
    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    // After an update, the engine of the old app may still be giving the session back.
    let lock = File::create(folder.join("engine.lock"))?;
    let give_up = Instant::now() + Duration::from_secs(10);
    while lock.try_lock().is_err() {
        if Instant::now() > give_up {
            bail!("Another Earbeat engine is running");
        }
        thread::sleep(Duration::from_millis(100));
    }

    let (events, incoming) = channel();
    let socket = control::socket()?;
    let _ = fs::remove_file(&socket);
    let listener =
        UnixListener::bind(&socket).with_context(|| format!("Cannot use {}", socket.display()))?;
    listen(listener, events.clone());
    let from_app = events.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let _ = from_app.send(Event::Command { client: None, line });
        }
        let _ = from_app.send(Event::AppGone);
    });

    let mut monitor = Monitor::new(Bridges {
        program,
        sink: Arc::new(move |number, event| {
            let _ = events.send(Event::Link(number, event));
        }),
    });
    let mut clients: Vec<(u64, UnixStream)> = vec![];
    let mut leaving = !to_app(&monitor.status());
    loop {
        // Sleeps until a packet, a command or a deadline, so that waiting costs nothing.
        let wait = monitor.deadline().map_or(Duration::MAX, |at| {
            at.saturating_duration_since(Instant::now())
        });
        let event = incoming.recv_timeout(wait);
        let now = Instant::now();
        match event {
            Ok(Event::Link(number, event)) => monitor.event(number, event, now),
            Ok(Event::Joined { client, stream }) => clients.push((client, stream)),
            Ok(Event::Left { client }) => clients.retain(|(number, _)| *number != client),
            Ok(Event::Command { client, line }) => {
                command(&mut monitor, line.trim(), now);
                if let Some(at) = clients
                    .iter()
                    .position(|(number, _)| Some(*number) == client)
                {
                    // Changes this command made are in the answer, so others hear about them first.
                    let answer = monitor.status();
                    let changes = monitor.take_messages();
                    let asker = clients.remove(at);
                    leaving |= !broadcast(&changes, &mut clients);
                    clients.push(asker);
                    clients.retain_mut(|(number, stream)| {
                        Some(*number) != client || to_client(stream, &answer)
                    });
                }
            }
            Ok(Event::AppGone) | Err(RecvTimeoutError::Disconnected) => leaving = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if leaving {
            monitor.stop(now);
        }
        monitor.tick(now);
        leaving |= !broadcast(&monitor.take_messages(), &mut clients);
        if leaving && monitor.is_idle() {
            let _ = fs::remove_file(&socket);
            return Ok(());
        }
    }
}

fn command<L: Links>(monitor: &mut Monitor<L>, line: &str, now: Instant) {
    match line {
        "start" => monitor.start(now),
        "resume" => monitor.resume(now),
        "stop" => monitor.stop(now),
        // "status" only needs the answer.
        _ => {}
    }
}

fn listen(listener: UnixListener, events: Sender<Event>) {
    thread::spawn(move || {
        for (client, stream) in (1..).zip(listener.incoming()) {
            let pair = stream.and_then(|stream| Ok((stream.try_clone()?, stream)));
            let Ok((reader, stream)) = pair else {
                // Too many open files, for example. Clients that leave make room again.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            // A client that stops reading must not hold up the readings.
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            let _ = events.send(Event::Joined { client, stream });
            let events = events.clone();
            thread::spawn(move || {
                for line in BufReader::new(reader).lines().map_while(Result::ok) {
                    let _ = events.send(Event::Command {
                        client: Some(client),
                        line,
                    });
                }
                let _ = events.send(Event::Left { client });
            });
        }
    });
}

/// False when the app no longer listens.
fn broadcast(messages: &[Message], clients: &mut Vec<(u64, UnixStream)>) -> bool {
    let mut app = true;
    for message in messages {
        app &= to_app(message);
        clients.retain_mut(|(_, stream)| to_client(stream, message));
    }
    app
}

fn to_app(message: &Message) -> bool {
    let mut output = io::stdout().lock();
    line(message).is_some_and(|line| {
        output
            .write_all(line.as_bytes())
            .and_then(|()| output.flush())
            .is_ok()
    })
}

fn to_client(stream: &mut UnixStream, message: &Message) -> bool {
    line(message).is_some_and(|line| stream.write_all(line.as_bytes()).is_ok())
}

fn line(message: &Message) -> Option<String> {
    serde_json::to_string(message).ok().map(|json| json + "\n")
}
