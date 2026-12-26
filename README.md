# earbeat

Live heart rate from your AirPods Pro 3, in the Mac menu bar and the terminal.

- **In the menu bar:** your heart rate, and a chart of the last ten minutes.
- **In the terminal:** `earbeat live` prints a reading every second, as text or JSON, and can save them to a CSV file.
- **Private:** readings go from your AirPods to your Mac. Earbeat sends them nowhere.

The menu bar app needs a Mac with Apple silicon, macOS 14 or newer, and AirPods Pro 3 paired with it. On Linux there is only the command, which has not been tested with real AirPods yet.

## Install

```bash
curl -fsSL https://earbeat.ashray.xyz/install.sh | sh
```

The [install guide](https://earbeat.ashray.xyz/docs/install) covers updating and removing it, and the [docs](https://earbeat.ashray.xyz/docs) cover the rest.

## Use it

```bash
earbeat live                              # until Ctrl-C
earbeat live --seconds 60 --csv run.csv   # one minute, also saved to a file
earbeat live --json | jq .bpm
earbeat start                             # monitor in the menu bar
earbeat stop
earbeat status
```

The first reading takes about 7 seconds, most of it the sensor warming up.

## Good to know

- While Earbeat monitors, macOS may not show the AirPods' battery level or noise control. They come back about 10 seconds after you stop.
- Stopping can interrupt music for a few seconds. Leaving monitoring on avoids that.
- Apple doesn't document how AirPods send heart rate, so an update of macOS or the AirPods could break Earbeat.
- It is not a medical device.

## Build it

```bash
just menubar-build && open target/Earbeat.app
```

[GUIDE.md](GUIDE.md) explains how it works and how it is released.

## License

Apache-2.0
