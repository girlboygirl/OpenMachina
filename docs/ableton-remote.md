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
- `mk3-lab live` MK3 control surface with a two-screen status dashboard

## MK3 live mapping

`cargo run -p mk3-lab -- live` opens the MK3 HID, display and Ableton OSC
connections.

| MK3 control | Action |
|---|---|
| Play / Stop | Transport |
| Record | Toggle record |
| Group A–H (`g1`..`g8`) | Select track 1–8 |
| Mute / Solo | Toggle selected-track mute / solo |
| Left / Right arrows | Previous / next track |
| Master wheel | Previous / next track |
| Pads 1–16 | Launch the matching clip in the selected track |
| k1 | Selected track volume |
| k2 | Selected track pan |
| k3 / k4 | Send A / Send B |
| k5..k8 | Parameters 1–4 of the selected device |
| d1 / d2 | Previous / next device |

The dashboard shows the selected track name, transport state, volume, pan,
sends, track list, clip slots and selected device name.

Transport, selected-group and pad LEDs follow the Ableton state. This was
visually confirmed on hardware: Play/Record/Group A lit while playing and
recording on track 1. Pads remain dark for tracks without clips.

The macro encoders are stepless with a 0–999 position range. The app accumulates
encoder deltas and sends one **relative** Ableton command every 100 ms, matching
Live's Remote Script tick. This keeps slow, moderate and fast turns on the same
command cadence and avoids queued absolute values.

The live sensitivity is `0.001` per raw count for volume/sends and `0.002` for
pan and device parameters. These are constants in
`tools/mk3-lab/src/live.rs` and can be tuned.

A single +0.05 relative volume step reached Ableton in about 140 ms. The
coalesced encoder path was verified on hardware and passed testing.

## Not yet implemented

- Mute/solo shortcuts
- Device navigation feedback beyond the device name
- Clip/scene state colors from the MK3 pads
- Context-sensitive encoder pages
- Display hotplug recovery inside the live command
- Mapping profiles for the live control surface (the mapping is currently
  code-defined)
