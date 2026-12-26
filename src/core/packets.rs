//! Packets of the AirPods control channel (L2CAP PSM 0x1001).

use super::Reading;

pub const HANDSHAKE: &[u8] = &[0, 0, 4, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const RELEASE: &[u8] = &[2, 0, 4, 0, 0, 0];
/// Announces our features and asks for notifications.
pub const SETUP: [&[u8]; 2] = [
    &[4, 0, 4, 0, 0x4d, 0, 0xd7, 0, 0, 0, 0, 0, 0, 0],
    &[4, 0, 4, 0, 0x0f, 0, 0xff, 0xff, 0xff, 0xff, 0xff],
];
/// Switches the heart rate sensor on. The AirPods send the same bytes when it already is.
pub const SENSOR_ON: &[u8] = &[4, 0, 4, 0, 9, 0, 0x30, 1, 0, 0, 0];

const HANDSHAKE_REPLY: &[u8] = &[1, 0, 4, 0];
const RELEASE_REPLY: &[u8] = &[3, 0, 4, 0];
const EARS: &[u8] = &[4, 0, 4, 0, 6, 0];
const SAMPLE: &[u8] = &[0x3a, 0x16, 8, 0x14, 0x1a, 0x12];
const SAMPLE_LEN: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensor {
    HeadTracking = 0x0e,
    HeartRate = 0x14,
}

/// Starts a sensor stream with one value a second, or stops it.
pub fn stream(sequence: u32, sensor: Sensor, on: bool) -> Vec<u8> {
    let mut body = vec![8];
    let mut rest = sequence;
    while rest >= 0x80 {
        body.push((rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    body.push(rest as u8);
    body.extend([0x42, 0x0b, 8, sensor as u8, 0x10, 2, 0x1a, 5, 1]);
    let interval_us: u32 = if on { 1_000_000 } else { 0 };
    body.extend(interval_us.to_le_bytes());

    let mut packet = vec![4, 0, 4, 0, 0x17, 0, 0, 0, 0x10, 0];
    packet.extend((body.len() as u16).to_le_bytes());
    packet.extend(body);
    packet
}

/// `Some(true)` when the AirPods accepted the handshake, `Some(false)` when they refused it.
pub fn handshake_reply(packet: &[u8]) -> Option<bool> {
    let status = packet.strip_prefix(HANDSHAKE_REPLY)?;
    Some(status.starts_with(&[0, 0]))
}

pub fn is_release_reply(packet: &[u8]) -> bool {
    packet.starts_with(RELEASE_REPLY)
}

pub fn reports_sensor_on(packet: &[u8]) -> bool {
    packet
        .windows(SENSOR_ON.len())
        .any(|part| part == SENSOR_ON)
}

/// How many AirPods are in an ear, if the packet says so. The AirPods often join several messages into
/// one packet, so this one can be anywhere in it.
pub fn worn(packet: &[u8]) -> Option<usize> {
    let at = packet.windows(EARS.len()).rposition(|part| part == EARS)? + EARS.len();
    // One byte per AirPod: 0 in the ear, 1 out of it, 2 in the case.
    let ears = packet.get(at..at + 2)?;
    let in_ear = ears.iter().filter(|ear| **ear == 0).count();
    ears.iter().all(|ear| *ear <= 3).then_some(in_ear)
}

/// The newest heart rate sample in a packet.
pub fn reading(packet: &[u8]) -> Option<Reading> {
    let start = packet
        .windows(SAMPLE.len())
        .rposition(|part| part == SAMPLE)?
        + SAMPLE.len();
    let sample = packet.get(start..start + SAMPLE_LEN)?;
    (sample[0] == 1).then(|| Reading {
        bpm: sample[1],
        settled: sample[SAMPLE_LEN - 1] == 0,
    })
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample(bpm: u8, warmup: u8) -> Vec<u8> {
        let mut packet = vec![4, 0, 4, 0, 0x17, 0];
        packet.extend(SAMPLE);
        packet.extend([1, bpm]);
        packet.extend([0; 15]);
        packet.push(warmup);
        packet
    }

    // Expected bytes come from the Python prototype, which was tested on real AirPods Pro 3.
    #[test]
    fn stream_packets_match_the_prototype() {
        assert_eq!(
            to_hex(&stream(1, Sensor::HeadTracking, false)),
            "040004001700000010000f000801420b080e10021a050100000000"
        );
        assert_eq!(
            to_hex(&stream(2, Sensor::HeartRate, true)),
            "040004001700000010000f000802420b081410021a050140420f00"
        );
        assert_eq!(
            to_hex(&stream(300, Sensor::HeartRate, true)),
            "04000400170000001000100008ac02420b081410021a050140420f00"
        );
    }

    #[test]
    fn decodes_the_newest_sample() {
        let mut packet = sample(70, 0);
        packet.extend(sample(72, 0));
        assert_eq!(
            reading(&packet),
            Some(Reading {
                bpm: 72,
                settled: true
            })
        );
        assert_eq!(
            reading(&sample(180, 3)),
            Some(Reading {
                bpm: 180,
                settled: false
            })
        );
    }

    #[test]
    fn ignores_short_and_foreign_packets() {
        let packet = sample(72, 0);
        assert_eq!(reading(&packet[..packet.len() - 1]), None);
        assert_eq!(reading(&[]), None);
        assert_eq!(reading(HANDSHAKE), None);
        let mut other = sample(72, 0);
        other[12] = 2;
        assert_eq!(reading(&other), None);
    }

    #[test]
    fn reads_replies() {
        assert_eq!(handshake_reply(&[1, 0, 4, 0, 0, 0, 1]), Some(true));
        assert_eq!(handshake_reply(&[1, 0, 4, 0, 0x85, 0]), Some(false));
        assert_eq!(handshake_reply(&[3, 0, 4, 0]), None);
        assert!(is_release_reply(&[3, 0, 4, 0, 0, 0]));
        assert!(reports_sensor_on(&[&[9, 9], SENSOR_ON, &[7]].concat()));
    }

    #[test]
    fn finds_ear_detection_in_joined_messages() {
        assert_eq!(worn(&[4, 0, 4, 0, 6, 0, 0, 0]), Some(2));
        assert_eq!(worn(&[4, 0, 4, 0, 6, 0, 1, 0, 4, 0, 4, 0, 9, 0]), Some(1));
        assert_eq!(worn(&[9, 9, 4, 0, 4, 0, 6, 0, 1, 2]), Some(0));
        assert_eq!(worn(&[4, 0, 4, 0, 6, 0, 0]), None);
        assert_eq!(worn(SENSOR_ON), None);
    }

    #[test]
    fn hex_round_trips_and_rejects_junk() {
        assert_eq!(from_hex(&to_hex(RELEASE)).as_deref(), Some(RELEASE));
        for bad in ["0", "zz", "é"] {
            assert_eq!(from_hex(bad), None);
        }
    }
}
