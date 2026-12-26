---
title: Commands
description: Every earbeat command and what it does.
order: 3
category: Use
---

`earbeat --help` lists the commands, and `earbeat live --help` explains one.

## earbeat live

Prints a reading every second until you press Ctrl-C.

```text
$ earbeat live
Connecting to your AirPods.
Warming up. Keep the AirPods in your ears.
08:45:14  124 BPM
08:45:15  123 BPM
08:45:16  121 BPM
```

| Option | What it does |
| --- | --- |
| `--seconds 60` | Stops after 60 seconds, counted from the start |
| `--json` | Prints one JSON object per line |
| `--csv FILE` | Also adds each reading to a CSV file |
| `--device ADDRESS` | Linux only: the Bluetooth address of your AirPods, if they can't be found by name |

Only readings go to standard output. Messages such as "Warming up" go to standard error, so pipes stay clean:

```bash
earbeat live --json | jq .bpm
earbeat live --seconds 1800 --csv run.csv
```

A JSON line and a CSV line look like this:

```text
{"time":"2026-12-26T08:45:14+0530","bpm":124}
2026-12-26T08:45:14+0530,124
```

On a Mac, the readings come from the app, which opens if it isn't running. The app keeps monitoring after you press Ctrl-C.

## earbeat start, stop and status

Mac only. They do the same as the menu.

```bash
earbeat start            # start monitoring
earbeat stop             # stop, and give the AirPods back to macOS
earbeat status           # 91 BPM
earbeat status --json    # for scripts
```

## earbeat upgrade

Installs the newest version. `earbeat upgrade --check` only tells you if there is one.

## earbeat auto-update

`on`, `off` or `status`. When it is on, your system checks once a day, even when Earbeat isn't open.
