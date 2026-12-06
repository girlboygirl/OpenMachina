# OpenMachina Ableton Remote Script

A dependency-free Ableton Remote Script that bridges Live to OpenMachina over
OSC/UDP.

## Install

The script is a normal user Remote Script:

```powershell
$dest = "$env:USERPROFILE\Documents\Ableton\User Library\Remote Scripts\OpenMachina"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item 'app\ableton-remote\OpenMachina\*' $dest -Force
```

In Live:

1. **Preferences → Link, Tempo & MIDI**
2. Set **Control Surface** to **OpenMachina**.
3. Leave its MIDI Input and Output set to **None**.

Restart Live if the entry does not appear. The script binds:

- control input: `127.0.0.1:57131`
- feedback output: `127.0.0.1:57132`

## Test

```powershell
cargo run -p mk3-lab -- ableton --status --seconds 5
cargo run -p mk3-lab -- ableton --select-track 1 --status --seconds 2
cargo run -p mk3-lab -- ableton --play
cargo run -p mk3-lab -- ableton --stop
```

## Control messages

```text
/live/transport/play
/live/transport/stop
/live/transport/record [0|1]
/live/tempo <bpm>
/live/track/select <index>
/live/track/volume <0..1>
/live/track/pan <-1..1>
/live/track/mute <0|1>
/live/track/solo <0|1>
/live/track/send <index> <0..1>
/live/device/param <device> <parameter> <0..1>
/live/clip/launch <track> <slot>
/live/scene/launch <scene>
/live/refresh
```

## Feedback

The script sends `/live/state` with one JSON string argument at roughly 4 Hz.
The JSON includes tempo, transport flags, selected track index, track names,
volume/pan/mute/solo/sends, clip-slot state and the selected track's device
parameters.

## Notes

- The script uses only the Python standard library and Live's `_Framework`.
- All sockets are loopback-only.
- The script does not use MIDI ports; it is independent of the MIDI mapping
  engine.
- The initial implementation polls every scheduled tick (about 1/16 note).
  Commands sent while Live is under heavy load are queued and processed on the
  main thread.
