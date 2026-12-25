# AirPods Pro 3 heart rate on a Mac

    ./hr                 live readings, one per second, until Ctrl-C
    ./hr --seconds 60    stop after 60 seconds
    ./hr --json          one JSON object per line, for piping
    ./hr --csv FILE      also append time,bpm to FILE

Wear the AirPods and pair them with this Mac first. The first few readings are warm-up noise and are skipped.

## How it works

`AirPods HR Bridge.app` (source: `bridge.m`) opens the AirPods control channel (L2CAP PSM 0x1001) and relays raw packets over a private socket in `/tmp/airpods-hr`. `hr` does everything else.

1. Send the handshake (`0000 0400 ...`). If macOS holds the session, the AirPods drop it but then refuse us with 0x85.
2. If so, send a release (`0200 0400 0000`) and handshake again.
3. Ask for the sensor list, then start sensor service 20 at 1 second intervals.
4. On exit, stop the sensor and release the session. macOS gets it back about 10 seconds later.

## Good to know

- While `hr` runs, macOS may not show AirPods battery level or noise control.
- Music through the AirPods works while readings are streaming, but starting `hr` can knock them off Bluetooth for a few seconds. In testing on 26 Dec 2026 that happened on 2 of 7 starts with music playing. The AirPods stopped responding right around the time the heart rate sensor was switched on. `hr` reconnects by itself, but the music may stay paused or move to the Mac speakers.
- This uses undocumented Apple behavior, so a macOS or AirPods update could break it.
- `HR_DEBUG=1 ./hr` shows the handshake steps.
- Rebuilding the app changes its signature, so macOS will ask for Bluetooth access again:

      clang -Wno-everything -fobjc-arc -mmacosx-version-min=14.0 -framework Cocoa -framework IOBluetooth -framework CoreBluetooth bridge.m -o "AirPods HR Bridge.app/Contents/MacOS/bridge"
      codesign -s - -f "AirPods HR Bridge.app"

