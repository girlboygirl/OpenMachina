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

The live surface has three pages:

- **Channel** — the selected track's channel strip. k1 volume, k2 pan, k3–k8
  sends A–F (where available).
- **Device** — eight parameters of the selected device. Device On is excluded
  from the encoders; use `d8` to toggle the device.
- **Mixer** — eight track volumes at a time. The master wheel moves focus by one
  track; the left/right arrows move the bank by eight tracks.

Page buttons:

| Button | Page |
|---|---|
| Channel | Single-channel page |
| Plugin | Device page |
| Mixer | Eight-track volume bank |

Other controls:

| MK3 control | Action |
|---|---|
| Play / Stop | Transport |
| Record | Toggle record |
| Group A–H (`g1`..`g8`) | Select track (within the bank on Mixer) |
| Mute / Solo | Toggle selected-track mute / solo |
| Left / Right arrows | Previous/next track, or ±8 tracks on Mixer |
| Master wheel | Previous/next track, or ±1 focus on Mixer |
| Pads 1–16 | Launch the matching clip in the selected track |
| d1 / d2 | Previous / next device |
| d8 | Toggle selected device on/off |

The navigation buttons stay dimly lit with the active page at full brightness
(4/63 dim, 63/63 active on this hardware). `d1`/`d2`/`d8` use 3/63 when
available.

The dashboard uses the embedded IBM Plex Mono typeface and shows page-specific
content plus a labelled four-encoder strip on each screen.

Transport, selected-group and pad LEDs follow the Ableton state. This was
visually confirmed on hardware: Play/Record/Group A lit while playing and
recording on track 1. Pads remain dark for tracks without clips.

The macro encoders are stepless with a 0–999 position range. The app accumulates
encoder deltas and sends one **relative** Ableton command every 100 ms, matching
Live's Remote Script tick. This keeps slow, moderate and fast turns on the same
command cadence and avoids queued absolute values.

The live sensitivity is `0.001` per raw count for volume/sends and `0.002` for
pan and device parameters. These are constants in
`crates/mk3-live/src/engine.rs` and can be tuned.

A single +0.05 relative volume step reached Ableton in about 140 ms. The
coalesced encoder path was verified on hardware and passed testing.

In keyboard mode the same surface owns the pads and touch strip. Keyboard notes
go to the Windows MIDI Services loopback, not through the Remote Script. The
Remote Script continues to supply Live scale, track, device and clip state.

## Verification

The full page/control acceptance test passed on hardware with a populated set
(track 1: four Session clips, Operator + EQ Eight):

- Channel/Device/Mixer page switching and navigation LEDs.
- Device page parameter control; `k5` no longer maps to Device On.
- `d1`/`d2` device selection and `d8` device on/off.
- Mixer bank volume control across tracks, wheel focus and arrow bank movement.
- Pad clip launching and clip-state pad colours.
- IBM Plex Mono display labels without problematic overlap.

## Configuration

Live pages, names, encoder slots, skipped device parameters, mixer navigation
and keyboard pressure settings are stored in `live.json` and edited from the
shell's **Live Pages** page. Page selection stays independent of track focus.

## Remaining work

- Context-sensitive automatic page switching beyond the current Device page.
- Explicit truncation/error reporting for Remote Script state and commands
  (tracked as ISS-13 in [`ISSUES.md`](../ISSUES.md)).
