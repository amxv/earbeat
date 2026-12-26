---
title: Changelog
description: What changed in each version.
order: 99
category: Reference
---

## 0.1.3 - 2026-12-26

- Nothing looks or works differently. On a Mac, the menu bar app is now built with a newer compiler (Swift 6.4.4), with stricter checks that background work can only change the menu safely.

## 0.1.2 - 2026-12-26

- After you put your AirPods back in, your heart rate returns within about 20 seconds. Before, it could take more than a minute.

## 0.1.1 - 2026-12-26

- The app no longer stops answering commands when a script asks for `earbeat status` thousands of times.
- An update that is interrupted halfway no longer removes the app.
- On Linux, `earbeat` is installed where your terminal finds it, in `~/.local/bin`. If you installed 0.1.0 and the command was not found, install again.

## 0.1.0 - 2026-12-26

The first release.

- Your heart rate in the Mac menu bar, with a chart of the last ten minutes.
- `earbeat live` prints readings every second, as text or JSON, and can save them to a CSV file.
- Waits when you take your AirPods out, and continues when they are back in.
- `earbeat live` for Linux, not yet tested with real AirPods.
