# OpenMachina

A Windows-first, NI-independent control surface for the Native Instruments
Maschine MK3.

OpenMachina talks directly to the MK3 over HID and WinUSB, drives both displays
and all LEDs, and turns the hardware into an Ableton Live surface, a pad
keyboard/MPE controller and a standalone MIDI bridge. Ableton keeps using the
MK3 ASIO driver; OpenMachina only listens to audio through a Max for Live tap.

## Status

The core application is implemented and hardware-validated. CI runs Rust
formatting, Clippy, workspace tests, the desktop build and Python tests.

- Direct HID input and LED/display output work without NI user-mode software.
- The live surface has Channel, Device and Mixer pages with editable layout,
  transport, track selection, clip/scene launch, mixer meters, loudness and
  spectrum screens.
- The pad keyboard supports chromatic and scale-fit layouts, MPE with 15
  voices, per-note channel pressure and an assignable touch-strip CC.
- Pressure settings are editable from the MK3 and the shell, with a live
  raw-versus-output diagram and a smoothed ghost trail.
- The desktop shell runs the live surface in-process and can switch to a
  standalone MIDI bridge. Settings, profiles and the live layout persist under
  `%APPDATA%\OpenMachina`.
- Audio comes from a Max for Live master tap: peak/RMS, EBU R128 loudness,
  sample/true peak and an even-band (12 to 256) stereo spectrum. Windows endpoint
  peak metering provides a system-audio reference while ASIO is active.
- See [`ISSUES.md`](ISSUES.md) for remaining debt and accepted limitations.

## Quick start

```powershell
cargo build --workspace
cargo test --workspace
cargo run -p mk3-lab -- live
cargo run -p mk3-lab -- midi --list-ports
```

Desktop shell:

```powershell
cd app\desktop
npm ci
npm run dev          # browser demo on http://localhost:1420
npm run tauri dev    # native shell
```

Do not run `mk3-lab live`, `mk3-lab midi` or a second desktop shell while the
shell is running. All of them share one MK3 surface lock.

## Keyboard and MPE

The live surface turns the 16 pads into a keyboard without leaving Live mode.

- **Keyboard** toggles chromatic and scale-fit layouts.
- **Shift + Keyboard** toggles MPE.
- **Pad Mode** returns the pads to clip launching.
- **Shift + main wheel** shifts the local root by one semitone, or one scale
  degree in scale-fit.
- **Shift + wheel tilt** shifts by one octave.

Root changes only affect the pad layout, never Live's project scale.

Keyboard notes travel over a Windows MIDI Services loopback. The MK3 Settings
button in keyboard mode opens the pressure menu. The shell exposes the full
pressure profile under **Live Pages → Keyboard → Pressure response**.

MPE uses member channels 2–16 with the master channel for the touch strip. The
16th held pad steals the oldest voice. See
[`docs/pressure-response.md`](docs/pressure-response.md) for the pipeline and
tuning guidance.

## MIDI loopback setup

Windows 11 25H2 (build 26200) or later includes the MIDI service and loopback
transport. Install the Microsoft **Windows MIDI Services Tools** package from
<https://aka.ms/midireleases> to get the `midi` command and the Loopback Setup
app. If the transport itself is unavailable, install the **Transports**
package from the same release.

Create the pair once from an elevated terminal:

```powershell
midi loopback create --root-name "OpenMachina Keyboard" `
  --unique-identifier OpenMachinaKeyboard --save-to-config
```

This creates `OpenMachina Keyboard (A)` and `(B)` across reboots. Point the
shell's **Keyboard output** setting at `(A)`, then enable **Track** and **MPE**
on `(B)` as an input in Live's Link/Tempo/MIDI preferences.
`scripts/setup-midi-loopback.ps1` performs the same check and creation.

## Ableton Remote Script

The Remote Script lives in
[`app/ableton-remote/OpenMachina`](app/ableton-remote/OpenMachina). It has no
external Python dependencies.

```powershell
Copy-Item 'app\ableton-remote\OpenMachina\*' `
  "$env:USERPROFILE\Documents\Ableton\User Library\Remote Scripts\OpenMachina\" -Force
```

Select **OpenMachina** as a Control Surface in Live's Link/Tempo/MIDI
preferences. No MIDI ports are required for the Remote Script.

See [`docs/ableton-remote.md`](docs/ableton-remote.md) for commands, state
feedback and page mappings.

## Audio tap

The master tap is a Max for Live device with a `poly~` voice patch:

```powershell
$dest = "$env:USERPROFILE\Documents\Ableton\User Library\Presets\Audio Effects"
$maxLibrary = "$env:USERPROFILE\Documents\Max 9\Library"
New-Item -ItemType Directory -Force $maxLibrary | Out-Null
Copy-Item 'tools\m4l-tap\OpenMachina Tap.amxd' $dest -Force
Copy-Item 'tools\m4l-tap\OpenMachinaTapVoice.maxpat' $maxLibrary -Force
```

Drag **OpenMachina Tap** onto Live's Master track. It passes audio through
unchanged and sends peak, RMS, EBU R128 loudness, true peak and spectrum bands
over OSC. The app can change the spectrum band count live over UDP 57133. See
[`tools/m4l-tap/README.md`](tools/m4l-tap/README.md) and
[`docs/decisions/0002-audio-capture.md`](docs/decisions/0002-audio-capture.md).

Direct WASAPI capture of Live's MK3 ASIO output is not available. FlexASIO is
an optional fallback but changes Live's driver, removes MK3 inputs and adds
about 50 ms latency.

## Layout

```text
crates/mk3-protocol/   HID/display codecs and shared mapping data
crates/mk3-hardware/   HID discovery, input events and WinUSB display transport
crates/mk3-display/    Framebuffer, text drawing and dirty rectangles
crates/mk3-config/     JSON control profiles and validation
crates/mk3-midi/       MIDI mapping, keyboard/scale layouts and MPE voices
crates/mk3-osc/        Shared strict OSC parser/encoder
crates/mk3-ableton/    Ableton OSC client and state types
crates/mk3-palette/    Shared shell/device palette (generated)
crates/mk3-live/       Reusable MK3 live-surface engine
crates/mk3-audio/      Audio-tap listener and level model
app/desktop/           Tauri 2 + React desktop shell
app/ableton-remote/    Ableton Remote Script
design/                Canonical palette and volume-table source
tools/mk3-lab/         inspect/input/leds/display/monitor/midi/ableton/watch CLI
tools/m4l-tap/         Max for Live master tap and builder
tools/audio-probe/     WASAPI/OSC feasibility probes
profiles/              Editable MIDI profiles
scripts/               Windows baseline, driver and loopback helpers
docs/                  Baseline, protocol notes, decisions and pressure design
```

## Driver policy

- Interface 4 (HID) stays on the Microsoft HID driver.
- Interface 5 (displays) requires WinUSB. This is the only interface moved off
  the Native Instruments driver, and the change is reversible.
- Interfaces 0 (audio) and 6 (DFU) stay untouched.

The exported driver package and rollback procedure are in
[`docs/windows-baseline.md`](docs/windows-baseline.md).

## References

This work builds on public reverse-engineering research. See
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
