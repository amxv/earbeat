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
3. Ask for the sensor list, wait 6 seconds, then start sensor service 20 at 1 second intervals.
4. On exit, stop the sensor and release the session. macOS gets it back about 10 seconds later.

## Good to know

- While `hr` runs, macOS may not show AirPods battery level or noise control.
- Music through the AirPods works while readings are streaming. Starting used to knock them off Bluetooth while audio was playing. `hr` now skips the enable command when the sensor is already on, and waits longer before starting it. In a 12 round comparison on 26 Dec 2026, the new start had 0 drops and the old one dropped in 4 rounds.
- Stopping can still interrupt music. After 2 of the 12 new runs, the AirPods disconnected about 10 seconds after `hr` exited, then came back about 4 seconds later. This is not fixed.
- This uses undocumented Apple behavior, so a macOS or AirPods update could break it.
- `HR_DEBUG=1 ./hr` shows the handshake steps.
- Rebuilding the app changes its signature, so macOS will ask for Bluetooth access again:

      clang -Wno-everything -fobjc-arc -mmacosx-version-min=14.0 -framework Cocoa -framework IOBluetooth -framework CoreBluetooth bridge.m -o "AirPods HR Bridge.app/Contents/MacOS/bridge"
      codesign -s - -f "AirPods HR Bridge.app"

