---
title: Install
description: Install, update and remove Earbeat.
order: 1
category: Start
---

## On a Mac

You need a Mac with Apple silicon and AirPods Pro 3 that are paired with it. Earbeat is built for macOS 14 and newer, and tested on macOS 27.

```bash
curl -fsSL https://earbeat.ashray.xyz/install.sh | sh
```

This puts the Earbeat app in `~/Applications` and links the `earbeat` command into `~/.local/bin`. Then it opens the app.

1. macOS asks if Earbeat may use Bluetooth. Click **Allow**.
2. Put both AirPods in.
3. After about 7 seconds, your heart rate appears in the menu bar.

If the command isn't found, add `~/.local/bin` to your `PATH`.

## On Linux

Linux gets the `earbeat live` command, without the app. It needs BlueZ and its `bluetoothctl`, and AirPods Pro 3 that are already paired.

```bash
curl -fsSL https://earbeat.ashray.xyz/install.sh | sh
```

The Linux version has not been tested with real AirPods yet. If you try it, please [say how it went](https://github.com/amxv/earbeat/issues).

## Update

```bash
earbeat upgrade           # install the newest version
earbeat auto-update on    # check every day and install new versions
```

In the app, both are in the **Configure** menu. Automatic updates are off until you turn them on.

## Remove

On a Mac, turn off **Launch at Login** and **Automatic Updates** in the **Configure** menu, quit Earbeat, then:

```bash
rm -r ~/Applications/Earbeat.app ~/.local/bin/earbeat
rm -rf "$HOME/Library/Application Support/earbeat"
```

On Linux:

```bash
earbeat auto-update off
rm "$(command -v earbeat)"
```
