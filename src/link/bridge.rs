//! macOS: the Objective-C helper `earbeat-bridge` (apps/menubar/Bridge/main.m) owns the channel.
//! It takes one command per line on stdin and prints one event per line.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::Duration;

use super::{Link, LinkCommand, LinkEvent, Links, Sink};
use crate::core::packets;

pub struct Bridges {
    pub program: PathBuf,
    pub sink: Sink,
}

struct Bridge {
    input: Option<ChildStdin>,
    child: Option<Child>,
}

impl Links for Bridges {
    fn fresh(&mut self, number: u64) -> io::Result<Box<dyn Link>> {
        let mut child = Command::new(&self.program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take();
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let sink = self.sink.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(event) = parse(&line) {
                    sink(number, event);
                }
            }
            sink(
                number,
                LinkEvent::Closed("the Bluetooth helper quit".into()),
            );
        });
        Ok(Box::new(Bridge {
            input,
            child: Some(child),
        }))
    }
}

impl Link for Bridge {
    fn send(&mut self, command: LinkCommand) {
        let line = match command {
            LinkCommand::Status => "status\n".to_owned(),
            LinkCommand::Connect => "connect\n".to_owned(),
            LinkCommand::Open => "open\n".to_owned(),
            LinkCommand::Send(packet) => format!("tx {}\n", packets::to_hex(&packet)),
            LinkCommand::Close => "close\n".to_owned(),
        };
        if let Some(input) = &mut self.input {
            // A helper that is gone also ends its output, which the monitor hears about.
            let _ = input.write_all(line.as_bytes());
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // The helper closes the channel and quits when its input ends.
        self.input = None;
        let Some(mut child) = self.child.take() else {
            return;
        };
        thread::spawn(move || {
            for _ in 0..30 {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

fn parse(line: &str) -> Option<LinkEvent> {
    let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
    Some(match name {
        "device" => LinkEvent::Device {
            paired: rest.contains("paired=1"),
            connected: rest.contains("connected=1"),
        },
        "opened" => LinkEvent::Opened,
        "rx" => LinkEvent::Received(packets::from_hex(rest)?),
        "closed" => LinkEvent::Closed(rest.to_owned()),
        "denied" => LinkEvent::Denied,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_helper_lines() {
        assert_eq!(
            parse("device paired=1 connected=0"),
            Some(LinkEvent::Device {
                paired: true,
                connected: false,
            })
        );
        assert_eq!(parse("rx 0104"), Some(LinkEvent::Received(vec![1, 4])));
        assert_eq!(parse("rx 01x"), None);
        assert_eq!(parse("closed gone"), Some(LinkEvent::Closed("gone".into())));
        assert_eq!(parse("noise"), None);
    }
}
