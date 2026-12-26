//! Talks to the menu bar app, which owns the connection to the AirPods.

use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::wire::{Message, State};

/// Holds the socket. EARBEAT_DIR is for tests.
pub fn folder() -> Result<PathBuf> {
    if let Some(folder) = env::var_os("EARBEAT_DIR") {
        return Ok(folder.into());
    }
    let home = env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join("Library/Application Support/earbeat"))
}

pub fn socket() -> Result<PathBuf> {
    Ok(folder()?.join("earbeat.sock"))
}

/// A connection to the app's engine.
pub struct App(UnixStream);

impl App {
    pub fn connect() -> Option<Self> {
        UnixStream::connect(socket().ok()?).ok().map(Self)
    }

    /// Connects, opening the app first if it isn't running.
    pub fn open() -> Result<Self> {
        if let Some(app) = Self::connect() {
            return Ok(app);
        }
        let program = env::current_exe()?.canonicalize()?;
        let bundle = program
            .ancestors()
            .find(|path| path.extension().is_some_and(|kind| kind == "app"))
            .context("Earbeat isn't running. Open the Earbeat app first")?;
        let opened = Command::new("/usr/bin/open")
            .arg("-g")
            .arg(bundle)
            .status()?;
        if opened.success() {
            for _ in 0..75 {
                thread::sleep(Duration::from_millis(200));
                if let Some(app) = Self::connect() {
                    return Ok(app);
                }
            }
        }
        bail!("Could not open {}", bundle.display())
    }

    pub fn send(&mut self, command: &str) -> Result<()> {
        writeln!(self.0, "{command}").context("Earbeat quit")
    }

    /// The answer to the command just sent, then everything that changes.
    pub fn messages(self) -> Receiver<Message> {
        let (sender, receiver) = channel();
        thread::spawn(move || {
            for line in BufReader::new(self.0).lines().map_while(Result::ok) {
                if let Ok(message) = serde_json::from_str(&line)
                    && sender.send(message).is_err()
                {
                    return;
                }
            }
        });
        receiver
    }

    fn ask(mut self, command: &str) -> Result<Message> {
        self.send(command)?;
        self.messages()
            .recv_timeout(Duration::from_secs(5))
            .context("Earbeat did not answer")
    }
}

pub fn start() -> Result<()> {
    App::open()?.ask("start")?;
    println!("Monitoring is on. See the readings in the menu bar or with 'earbeat live'.");
    Ok(())
}

pub fn stop() -> Result<()> {
    if let Some(app) = App::connect() {
        app.ask("stop")?;
    }
    println!("{}.", State::Off.message());
    Ok(())
}

pub fn status(json: bool) -> Result<()> {
    let status = match App::connect() {
        Some(app) => app.ask("status")?,
        None => Message::Status {
            state: State::Off,
            monitoring: false,
            message: "The Earbeat app is not open".into(),
            bpm: None,
        },
    };
    if json {
        println!("{}", serde_json::to_string(&status)?);
    } else if let Message::Status { message, bpm, .. } = status {
        match bpm {
            Some(bpm) => println!("{bpm} BPM"),
            None => println!("{message}."),
        }
    }
    Ok(())
}
