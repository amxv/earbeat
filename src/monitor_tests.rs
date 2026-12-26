use std::io;
use std::sync::{Arc, Mutex};

use super::*;
use crate::core::packets;

type Log = Arc<Mutex<Vec<LinkCommand>>>;

struct FakeLinks(Log);
struct FakeLink(Log);

impl Links for FakeLinks {
    fn fresh(&mut self, _: u64) -> io::Result<Box<dyn Link>> {
        Ok(Box::new(FakeLink(self.0.clone())))
    }
}

impl Link for FakeLink {
    fn send(&mut self, command: LinkCommand) {
        self.0.lock().unwrap().push(command);
    }
}

struct Bench {
    monitor: Monitor<FakeLinks>,
    log: Log,
    now: Instant,
}

impl Bench {
    fn new() -> Self {
        let log = Log::default();
        Self {
            monitor: Monitor::new(FakeLinks(log.clone())),
            log,
            now: Instant::now(),
        }
    }

    fn after(&mut self, seconds: u64) {
        for _ in 0..seconds * 10 {
            self.now += Duration::from_millis(100);
            self.monitor.tick(self.now);
            // The engine sleeps until the deadline, so one in the past would keep it spinning.
            assert!(self.monitor.deadline().is_none_or(|at| at > self.now));
        }
    }

    fn event(&mut self, event: LinkEvent) {
        self.monitor.event(self.monitor.number, event, self.now);
    }

    fn device(&mut self, connected: bool) {
        self.event(LinkEvent::Device {
            paired: true,
            connected,
        });
    }

    fn sample(&mut self, bpm: u8, warmup: u8) {
        let mut packet = vec![0x3a, 0x16, 8, 0x14, 0x1a, 0x12, 1, bpm];
        packet.extend([0; 15]);
        packet.push(warmup);
        self.event(LinkEvent::Received(packet));
    }

    fn go_live(&mut self) {
        self.monitor.start(self.now);
        self.after(1);
        self.device(true);
        self.after(1);
        self.event(LinkEvent::Opened);
        self.event(LinkEvent::Received(vec![1, 0, 4, 0, 0, 0]));
        self.event(LinkEvent::Received(packets::SENSOR_ON.to_vec()));
        self.after(7);
        self.sample(72, 0);
    }

    fn sent(&self, command: &LinkCommand) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|sent| *sent == command)
            .count()
    }
}

#[test]
fn reads_heart_rate_and_hides_warm_up_values() {
    let mut bench = Bench::new();
    bench.go_live();
    bench.sample(190, 1);
    bench.sample(74, 0);
    let messages = bench.monitor.take_messages();
    let values: Vec<_> = messages
        .iter()
        .filter_map(|message| match message {
            Message::Reading { bpm, .. } => Some(*bpm),
            Message::Status { .. } => None,
        })
        .collect();
    assert_eq!(values, [72, 74]);
    assert_eq!(bench.monitor.state, State::Live);
}

#[test]
fn only_an_explicit_start_connects_the_airpods() {
    let mut bench = Bench::new();
    bench.monitor.resume(bench.now);
    bench.after(1);
    bench.device(false);
    bench.after(10);
    assert_eq!(bench.monitor.state, State::Waiting);
    assert_eq!(bench.sent(&LinkCommand::Connect), 0);

    bench.monitor.start(bench.now);
    bench.after(1);
    bench.device(false);
    assert_eq!(bench.sent(&LinkCommand::Connect), 1);
    bench.device(false);
    assert_eq!(bench.monitor.state, State::Waiting);
    bench.after(10);
    bench.device(false);
    assert_eq!(bench.sent(&LinkCommand::Connect), 1);
}

#[test]
fn stops_trying_after_five_failures_until_the_airpods_reconnect() {
    let mut bench = Bench::new();
    bench.monitor.start(bench.now);
    for _ in 0..5 {
        bench.after(11);
        bench.device(true);
        bench.after(1);
        bench.event(LinkEvent::Closed("refused".into()));
    }
    bench.after(11);
    bench.device(true);
    assert_eq!(bench.monitor.state, State::Failed);
    let opens = bench.sent(&LinkCommand::Open);
    bench.after(30);
    bench.device(true);
    bench.after(30);
    assert_eq!(bench.sent(&LinkCommand::Open), opens);

    bench.device(false);
    bench.device(true);
    bench.after(4);
    assert_eq!(bench.sent(&LinkCommand::Open), opens + 1);
}

fn ears(first: u8, second: u8) -> LinkEvent {
    LinkEvent::Received(vec![4, 0, 4, 0, 6, 0, first, second])
}

#[test]
fn a_stuck_sensor_goes_back_to_macos_for_longer_each_time() {
    let mut bench = Bench::new();
    bench.go_live();
    for rest in [12, 60, 300, 300] {
        let opens = bench.sent(&LinkCommand::Open);
        bench.event(ears(0, 0));
        bench.after(9);
        assert_eq!(bench.monitor.state, State::NoSignal);
        bench.event(LinkEvent::Closed(String::new()));
        bench.after(rest - 3);
        assert!(!matches!(bench.monitor.stage, Stage::Probing));
        bench.after(3);
        bench.device(true);
        bench.after(1);
        assert_eq!(bench.sent(&LinkCommand::Open), opens + 1);
        bench.event(LinkEvent::Opened);
        bench.event(LinkEvent::Received(vec![1, 0, 4, 0, 0, 0]));
        bench.event(LinkEvent::Received(packets::SENSOR_ON.to_vec()));
        bench.after(1);
    }
    bench.sample(75, 0);
    assert_eq!(bench.monitor.state, State::Live);
    assert_eq!(bench.monitor.silences, 0);
}

#[test]
fn hands_back_airpods_once_when_they_come_out_then_waits_quietly() {
    let mut bench = Bench::new();
    bench.go_live();
    let closes = |bench: &Bench| bench.sent(&LinkCommand::Close);
    bench.event(ears(1, 1));
    bench.after(1);
    assert_eq!(closes(&bench), 1);
    bench.event(LinkEvent::Closed(String::new()));
    bench.after(12);
    bench.device(true);
    bench.after(1);
    bench.event(LinkEvent::Opened);
    bench.event(LinkEvent::Received(vec![1, 0, 4, 0, 0, 0]));
    bench.event(ears(1, 1));
    bench.event(LinkEvent::Received(packets::SENSOR_ON.to_vec()));
    bench.after(600);
    assert_eq!(bench.monitor.state, State::NotWorn);
    assert_eq!(bench.monitor.deadline(), None);
    assert_eq!(closes(&bench), 1);

    // Back in during our session, the sensor is usually stuck.
    bench.event(ears(0, 1));
    bench.event(ears(0, 0));
    assert_eq!(bench.monitor.state, State::WarmingUp);
    bench.after(4);
    assert_eq!(bench.monitor.state, State::NoSignal);
    assert_eq!(closes(&bench), 2);
}

/// 26 December 2026: both were still out when the session came back, and they did not say so. Taking
/// that for a stuck sensor made Earbeat pause for a minute, right when they went back in.
#[test]
fn silence_without_an_ear_report_means_not_worn() {
    let mut bench = Bench::new();
    bench.go_live();
    bench.event(ears(1, 1));
    bench.after(1);
    bench.event(LinkEvent::Closed(String::new()));
    bench.after(12);
    bench.device(true);
    bench.after(1);
    bench.event(LinkEvent::Opened);
    bench.event(LinkEvent::Received(vec![1, 0, 4, 0, 0, 0]));
    bench.event(LinkEvent::Received(packets::SENSOR_ON.to_vec()));
    bench.after(600);
    assert_eq!(bench.monitor.state, State::NotWorn);
    assert_eq!(bench.monitor.deadline(), None);
    assert_eq!(bench.sent(&LinkCommand::Close), 1);
    // It asks once more and no further: every answer would lead to another question.
    let again = LinkCommand::Send(packets::stream(3, packets::Sensor::HeartRate, true));
    let log = bench.log.lock().unwrap().clone();
    assert_eq!(log.last(), Some(&again));

    bench.event(ears(0, 0));
    bench.after(1);
    bench.sample(150, 1);
    bench.sample(75, 0);
    assert_eq!(bench.monitor.state, State::Live);
    assert_eq!(bench.sent(&LinkCommand::Close), 1);
}

#[test]
fn keeps_the_session_while_one_airpod_is_out() {
    let mut bench = Bench::new();
    bench.go_live();
    bench.event(ears(0, 1));
    bench.after(60);
    assert_eq!(bench.monitor.state, State::NotWorn);
    assert_eq!(bench.sent(&LinkCommand::Close), 0);
    bench.event(ears(0, 0));
    assert_eq!(bench.monitor.state, State::WarmingUp);
    bench.sample(75, 0);
    assert_eq!(bench.monitor.state, State::Live);
}

#[test]
fn stopping_releases_the_session_before_closing() {
    let mut bench = Bench::new();
    bench.go_live();
    bench.monitor.stop(bench.now);
    assert_eq!(bench.monitor.state, State::Off);
    assert!(!bench.monitor.is_idle());
    bench.after(1);
    let log = bench.log.lock().unwrap().clone();
    assert_eq!(
        log[log.len() - 2..],
        [
            LinkCommand::Send(packets::RELEASE.to_vec()),
            LinkCommand::Close
        ]
    );
    bench.event(LinkEvent::Closed(String::new()));
    assert!(bench.monitor.is_idle());
}

#[test]
fn events_of_an_earlier_link_are_ignored() {
    let mut bench = Bench::new();
    bench.go_live();
    bench
        .monitor
        .event(0, LinkEvent::Closed("old".into()), bench.now);
    assert_eq!(bench.monitor.state, State::Live);
}
