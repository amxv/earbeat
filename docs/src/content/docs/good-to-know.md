---
title: Good to know
description: Limits, privacy, and what to do when there are no readings.
order: 4
category: Reference
---

## Limits

- **Only AirPods Pro 3** have the heart rate sensor.
- **Wear both AirPods.** Readings stop when one comes out.
- **Battery level and noise control** may be missing from macOS while Earbeat monitors. They return about 10 seconds after you stop.
- **Stopping can interrupt sound.** Sometimes the AirPods drop off Bluetooth for a few seconds, about 10 seconds after you stop. In tests with sound playing, this happened in 4 of 20 stops. Starting did not interrupt it. If you listen all day, leave monitoring on.
- **It can break.** Apple doesn't document how AirPods send heart rate. An update of macOS or the AirPods can stop Earbeat from working.
- **It is not a medical device.** Don't use it for medical decisions.

Earbeat is an independent project. Apple didn't make it and doesn't support it.

## Privacy

Readings go from your AirPods to your Mac and stay there. Earbeat has no account and no tracking. It goes online only to look for updates, when you ask or when automatic updates are on. It writes readings to a file only if you use `--csv`.

## No readings?

1. Check that both AirPods are in your ears and connected to this Mac.
2. If the menu says "Waking up the heart rate sensor", wait about 20 seconds.
3. If it asks for Bluetooth, open **System Settings > Privacy & Security > Bluetooth** and turn on Earbeat.
4. Otherwise, put the AirPods in their case for a moment, then try again.

Still nothing? [Open an issue](https://github.com/amxv/earbeat/issues) with the versions of macOS and of your AirPods.

## What it uses

On an M1 MacBook Air, Earbeat uses about 0.5% of one processor core while it reads, and about 26 MB of memory. When monitoring is off, it uses no measurable processor time.
