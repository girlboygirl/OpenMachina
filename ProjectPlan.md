# OpenMachina project plan

Updated: 2026-12-09

## Objective

Turn the Native Instruments Maschine MK3 into a standalone Windows control
surface for Ableton Live without Maschine software, NI background services or
a custom audio driver.

Ableton keeps ownership of the MK3 ASIO device. OpenMachina talks to the
hardware directly over HID and WinUSB and listens to audio through a Max for
Live master tap.

## Current state

The core product is implemented and in hardware validation.

### Hardware

- Direct HID input on interface 4: buttons, pads, pad pressure, macro encoders,
  master wheel, analog knobs and touch strips.
- Button, pad and touch-strip LED output.
- Both 480x272 displays render through the WinUSB display interface.
- HID disconnect/reconnect and display recovery are implemented.
- MI_05 is bound to WinUSB; MI_00 audio, MI_04 HID and MI_06 DFU remain on their
  original drivers.

### Live surface

- Reusable `mk3-live` engine shared by `mk3-lab live` and the desktop shell.
- Channel, Device and Mixer pages with editable page order, names, channel
  slots and device-parameter skips.
- Track selection, volume, pan, mute, solo, sends, device parameters, device
  on/off, clip launch and scene launch.
- Mixer track meters, loudness screens and left/right spectrum screens.
- Pad keyboard with chromatic and scale-fit layouts.
- MPE with 15 member voices, per-note channel pressure, oldest-voice stealing
  and an assignable touch-strip CC.
- Pressure response pipeline with onset fade, velocity capture, hysteresis,
  smoothing, adaptive attack slew, baseline tracking and measured release.
- Live pressure diagram in the shell with curve preview, raw/output readout and
  a smoothed ghost trail.

### Ableton integration

- Dependency-free Python Remote Script with OSC control and JSON state
  feedback.
- Background receive thread plus scheduled main-thread polling.
- State feedback for transport, selected track, tracks, clips, devices, scale
  root/intervals and meters.
- Compact meter stream for 60 fps mixer screens.

### Desktop shell

- Tauri 2 + React + TypeScript.
- Dashboard, Ableton, Live Pages, MIDI Profiles, Display, Audio, Status and
  Settings pages.
- Persistent settings, MIDI profile and live layout under
  `%APPDATA%\OpenMachina`.
- In-process live surface and standalone MIDI bridge, mutually exclusive through
  one MK3 surface lock.
- Shared shell/device palette generated from `design/palette.json`.
- Windows MSI and NSIS installers build from the release profile.

### Audio

- Max for Live master tap preserves native MK3 ASIO.
- Stereo peak/RMS, EBU R128 momentary/short-term/integrated loudness, loudness
  range, sample peak, true peak and twelve-band stereo spectrum.
- Windows render-endpoint peak meter for system-audio reference while ASIO is
  active.

### Verification

- `cargo fmt`, Clippy, workspace tests, desktop build and Python tests run in CI.
- The full Live page/control acceptance test passed on hardware.
- Keyboard/MPE pressure behaviour is covered by unit tests; remaining pressure
  tuning is in `docs/pressure-response.md`.

## Architecture

```text
MK3 HID ──► mk3-hardware ──► mk3-live / mk3-midi ──► MIDI loopback ──► Live
                  │                    │
                  │                    └── OSC :57131 ──► OpenMachina Remote Script
                  │                                              │
                  └── WinUSB displays ◄── mk3-display            │
                                                                  │ JSON :57132
                                                                  ▼
                                                        Tauri host / shell
                                                                  ▲
Ableton master ──► M4L tap ──► OSC :57130 ──► mk3-audio ───────────┘
```

## Remaining work

Priority order:

1. **Runtime hardening.** Remote Script truncation/error reporting (ISS-13),
   startup diagnostics (ISS-18), event-driven live loop (ISS-23) and CLI polling
   (ISS-24).
2. **Pressure quality.** Slope-based velocity capture (ISS-21) and
   window-sized analysis history (ISS-20).
3. **Audio scope decision.** Time-box deeper system-audio capture (ISS-11); if
   ASIO loopback remains unavailable, document peak-only system metering as a
   platform limit.
4. **Test coverage.** Add shell behaviour tests and Remote Script state tests
   (ISS-32), then enforce the TODO convention (ISS-25).
5. **Release validation.** Long-duration soak, hotplug repetition and installer
   validation on a clean Windows profile.

Stretch work:

- Smart slides and other per-note MPE dimensions.
- Deeper system-audio analysis.
- Shell visual design pass.
- Display writer worker with frame dropping if 250 ms writes ever stall.

## Risks

| Risk | Mitigation |
|---|---|
| Windows MIDI Services loopback unavailable | Setup script and documented fallback check; the transport package can be installed separately |
| ASIO exclusive access blocks system-audio capture | Keep the master tap as primary path; system meter stays peak-only |
| Remote Script API changes | Keep the script dependency-free and covered by OSC/state tests |
| USB or display stalls | Surface lock, retry loops, display reconnect and bounded write timeouts |
| Hardware regression | Hardware acceptance checklist and unit tests around codecs and pressure |

## Out of scope

- Depending on Maschine software, NI services or NI's control application.
- Replacing the MK3 ASIO driver as the primary path.
- A custom Windows audio driver.
- Injecting keyboard notes through the Remote Script instead of MIDI.

## Commands

```powershell
cargo build --workspace
cargo test --workspace
cargo run -p mk3-lab -- live
cargo run -p mk3-lab -- midi --list-ports

cd app\desktop
npm ci
npm run build
npm run tauri dev
```

See [`ISSUES.md`](ISSUES.md) for the live debt ledger and
[`README.md`](README.md) for setup.
