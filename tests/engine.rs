//! The whole engine against a stand-in for the Bluetooth helper.
#![cfg(target_os = "macos")]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Accepts the handshake, says the sensor is on, then sends one warm-up value and two real ones.
const HELPER: &str = r#"#!/bin/sh
sample() { echo "rx 3a1608141a1201$1000000000000000000000000000000$2"; }
while read -r line; do
  echo "$line" >>"$(dirname "$0")/log"
  case "$line" in
    status) echo "device paired=1 connected=1" ;;
    open) echo opened ;;
    "tx 0000"*) echo "rx 010004000000"; echo "rx 0400040009003001000000" ;;
    "tx 0400"*40420f00) sample be 01; sample 48 00; sample 4a 00 ;;
    close) echo closed ;;
  esac
done
"#;

struct Engine {
    folder: PathBuf,
    child: Child,
}

impl Engine {
    fn start(name: &str) -> Self {
        Self::start_with(name, "exec \"$0\" \"$@\"")
    }

    /// `shell` runs the engine, which is "$0" "$@".
    fn start_with(name: &str, shell: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("eb-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let helper = folder.join("helper");
        fs::write(&helper, HELPER).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                shell,
                env!("CARGO_BIN_EXE_earbeat"),
                "engine",
                "--bridge",
            ])
            .arg(&helper)
            .env("EARBEAT_DIR", &folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // The first status line comes once the socket is ready.
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert!(line.contains(r#""state":"off""#), "{line}");
        std::thread::spawn(move || output.lines().for_each(drop));
        Self { folder, child }
    }

    fn cli(&self, args: &[&str]) -> assert_cmd::Command {
        let mut command = assert_cmd::Command::new(env!("CARGO_BIN_EXE_earbeat"));
        command
            .args(args)
            .env("EARBEAT_DIR", &self.folder)
            .timeout(Duration::from_secs(30));
        command
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn live_start_stop_and_quit() {
    let mut engine = Engine::start("live");
    engine
        .cli(&["status"])
        .assert()
        .success()
        .stdout("Monitoring is off.\n");

    let csv = engine.folder.join("out.csv");
    let live = engine
        .cli(&[
            "live",
            "--json",
            "--seconds",
            "5",
            "--csv",
            csv.to_str().unwrap(),
        ])
        .assert()
        .success();
    let printed = String::from_utf8(live.get_output().stdout.clone()).unwrap();
    let values: Vec<_> = printed
        .lines()
        .map(|line| line.split(r#""bpm":"#).nth(1).unwrap())
        .collect();
    assert_eq!(values.len(), 2, "{printed}");
    assert!(
        values[0].starts_with("72") && values[1].starts_with("74"),
        "{printed}"
    );
    assert_eq!(fs::read_to_string(csv).unwrap().lines().count(), 2);

    // Leaving `live` keeps the session, because new sessions can interrupt music.
    engine
        .cli(&["status"])
        .assert()
        .success()
        .stdout("74 BPM\n");
    engine.cli(&["stop"]).assert().success();
    engine
        .cli(&["status"])
        .assert()
        .success()
        .stdout("Monitoring is off.\n");

    // The app quitting ends the engine and removes its socket.
    engine.child.stdin.take().unwrap().flush().unwrap();
    assert!(engine.child.wait().unwrap().success());
    assert!(!engine.folder.join("earbeat.sock").exists());
    let log = fs::read_to_string(engine.folder.join("log")).unwrap();
    assert!(log.ends_with("tx 020004000000\nclose\n"), "{log}");
    assert_eq!(log.matches("open\n").count(), 1);
}

#[test]
fn scripts_can_ask_for_the_status_again_and_again() {
    // Few open files allowed, as launchd gives apps, so that a leak shows soon.
    let engine = Engine::start_with("again", "ulimit -n 40; exec \"$0\" \"$@\"");
    for _ in 0..80 {
        engine
            .cli(&["status"])
            .assert()
            .success()
            .stdout("Monitoring is off.\n");
    }
}
