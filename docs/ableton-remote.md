# Ableton Remote Script integration

The Ableton side is a user Remote Script in
[`app/ableton-remote/OpenMachina`](../app/ableton-remote/OpenMachina). It uses
OSC/UDP and has no external Python dependencies.

## Architecture

```text
MK3 HID  ──►  mk3-hardware event stream  ──►  Rust app / mapping
                                                    │
                                                    │ OSC/UDP :57131
                                                    ▼
                                         OpenMachina Remote Script
                                                    │
                                                    │ JSON state :57132
                                                    ▼
                                         Rust app / dashboard
```

The Remote Script runs on Live's main thread for Live API access. A background
thread only receives UDP packets and queues commands; the scheduled `_poll`
callback drains the queue and sends state. This avoids calling the Live API from
an arbitrary thread.

## Installation

```powershell
Copy-Item 'app\ableton-remote\OpenMachina\*' `
  "$env:USERPROFILE\Documents\Ableton\User Library\Remote Scripts\OpenMachina\" -Force
```

Select **OpenMachina** as a Control Surface in Live's Link/Tempo/MIDI
preferences. No MIDI ports are required.

## Client

The Rust client lives in `crates/mk3-ableton` and is exposed through:

```powershell
cargo run -p mk3-lab -- ableton --status --seconds 5
cargo run -p mk3-lab -- ableton --select-track 2
cargo run -p mk3-lab -- ableton --volume 0.7 --pan -0.2
cargo run -p mk3-lab -- ableton --clip 0 3
cargo run -p mk3-lab -- ableton --device-param 0 1 0.5
```

## Current scope

Implemented:

- Transport play/stop/record
- Tempo
- Track selection
- Selected-track volume, pan, mute, solo and sends
- Device parameter setting
- Clip and scene launching
- JSON state feedback for tracks, clips and selected-track devices

Not yet wired to MK3 controls:

- Play/record/stop mapping
- Track selection via group buttons
- Encoder-to-mixer/device mappings
- Clip launching from pads
- Context-sensitive display feedback

Those mappings are the next integration step.
