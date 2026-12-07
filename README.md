# OpenMachina

A Windows-first, NI-independent control surface for the Native Instruments
Maschine MK3.

This repository is currently in the hardware-validation phase. `mk3-lab` proves
direct HID input, LED output, display control, MIDI and Ableton integration. The
Tauri/React desktop shell is implemented and browser-verified; full runtime
validation still requires the hardware session.

## Current status

- USB/HID enumeration works.
- HID input parsing is implemented and waiting for physical-control validation.
- Button, pad and touch-strip LED output is implemented.
- Display encoding is verified: Legacy16 packets render on both 480x272 screens.
- MI_05 is bound to WinUSB without disturbing the MI_00 audio driver.
- HID input, LED output and display output are all confirmed on hardware.
- A Max for Live master tap sends stereo peak/RMS levels over OSC while Live
  keeps using the MK3 ASIO driver. The Tauri host listens on the tap port and
  displays the levels in the Audio page and Dashboard.
- The Tauri host also reads the Windows render endpoint's peak meter
  (`IAudioMeterInformation`) for system-audio reference levels. This remains
  readable while Live owns the MK3 through native ASIO. It is peak-only; deeper
  system-audio metering is a stretch goal.
- The master tap now also forwards EBU R128 momentary/short-term/integrated
  loudness, loudness range, sample peak and true peak. The Audio page displays
  them alongside peak/RMS.
- Stereo pass-through and the live dashboard on both MK3 displays are confirmed.
- The reusable `mk3-hardware` crate owns HID discovery, a background input event
  stream and the WinUSB display handle.
- The reusable `mk3-display` crate owns the framebuffer, text drawing and
  dirty-rectangle tracking. The monitor sends only changed regions (about 3.6
  bulk transfers per frame at 10 fps on the current dashboard) and reconnects
  the display handle if it disappears.
- The `mk3-config` and `mk3-midi` crates provide JSON profiles and a testable
  MIDI mapping engine. The default profile maps pads to notes and buttons,
  encoders, analog knobs and touch strips to CCs.
- `mk3-lab midi` can list ports, dry-run the mapped messages, or send to a MIDI
  output. See [`docs/midi-profiles.md`](docs/midi-profiles.md).
- The Ableton Remote Script and `mk3-ableton` OSC client are active and verified
  for state feedback, track selection, transport, volume, pan and tempo.
- `mk3-lab live` turns the MK3 into an Ableton control surface with Channel,
  Device and Mixer pages, labelled encoder strips, transport, track selection,
  clip launching, volume/pan/sends/device parameters and a two-screen dashboard.
- The display renderer uses embedded IBM Plex Mono via `ab_glyph` by default.
  The desktop shell can point it at an absolute `.ttf`/`.otf` path; the live
  surface restarts and falls back to an error state if the font cannot load.
- `app/desktop` is a Tauri 2 + React shell with Dashboard, Hardware, Ableton,
  Live Pages, MIDI Profiles, Display, Audio and Settings views. It persists
  settings, profiles and the editable live layout under `%APPDATA%\OpenMachina`.
- The Tauri host now runs the live surface in-process. `crates/mk3-live` owns the
  HID/display/Ableton loop and is shared with `mk3-lab live`; a file lock prevents
  both processes from driving the MK3 at once. Saved live layouts are applied on
  startup and restart the surface when saved.
- The shell can switch the MK3 between the Ableton live surface and a standalone
  MIDI bridge. MIDI mode uses the saved profile and a selectable output port;
  the two modes are mutually exclusive and share the same surface lock.
- The MK3 mixer page now has per-track output meters above the encoder cards,
  plus mixer-screen modes for loudness and spectrum. Metering screens refresh
  at 60 fps, fed by a ~60 Hz meter-only stream from the Remote Script.
- The master tap also carries a twelve-band stereo spectrum; the live surface
  draws left/right spectrum views when the Mixer button is pressed again while
  already in Mixer mode.
- MIDI mode can apply Live 12's project scale to the keyboard pads. The MK3
  Keyboard button toggles scale pad mode; Drum Racks and non-instrument tracks
  are excluded. The note stream is sent to the selected MIDI output, so a
  virtual MIDI port must be routed into Live to play a Live instrument.
- The shell and the MK3 UI share one palette defined in
  [`design/palette.json`](design/palette.json). `npm run palette` generates the
  CSS custom properties and the `mk3-palette` Rust crate; see
  [`DESIGN.md`](DESIGN.md).
- Ableton-driven LED feedback is confirmed on hardware: Play, Record, selected
  group and page navigation LEDs follow the Live state, pads reflect clip
  states, and every live-surface control that is available on the current page
  or track is dimly backlit so the active controls stand out. Active/available
  group and pad colours are editable from the shell's Display page using the
  exact 18-hue × 4-brightness MK3 LED palette.
- See [`docs/ableton-remote.md`](docs/ableton-remote.md).
- Direct WASAPI loopback of the MK3 while Live owns ASIO is unavailable.
  FlexASIO was validated as an optional fallback but its global test config
  has been removed. See `docs/decisions/0002-audio-capture.md`.

See [`docs/windows-baseline.md`](docs/windows-baseline.md) and
[`docs/protocol/usb-interfaces.md`](docs/protocol/usb-interfaces.md).

## Quick start

```powershell
cargo build --workspace
cargo test --workspace
cargo run -p mk3-lab -- inspect --descriptor
cargo run -p mk3-lab -- input --learn
cargo run -p mk3-lab -- leds --mode all
cargo run -p mk3-lab -- leds --mode walk
cargo run -p mk3-lab -- leds --mode off
cargo run -p mk3-lab -- display --display both --pattern bars
cargo run -p mk3-lab -- monitor --fps 10
cargo run -p mk3-lab -- midi --list-ports
cargo run -p mk3-lab -- midi --dry-run --verbose
cargo run -p mk3-lab -- ableton --status --seconds 5
cargo run -p mk3-lab -- live
cargo run -p mk3-lab -- live --live-config .\live.json
```

`mk3-lab live` reads `%APPDATA%\OpenMachina\live.json` when no
`--live-config` path is supplied. Do not run `mk3-lab live` or `mk3-lab midi`
while the desktop shell is running; all three share the MK3 surface lock.

For the desktop shell:

```powershell
cd app\desktop
npm install
npm run dev
npm run tauri dev
```

`npm run dev` serves the browser demo at `http://localhost:1420`;
`npm run tauri dev` opens the native shell.

`input` waits for physical controls; press one control at a time when mapping
slots. `leds --mode walk` lights one slot at a time so the physical map can be
recorded.

For `monitor`, install the master tap first:

```powershell
Copy-Item 'tools\m4l-tap\OpenMachina Tap.amxd' `
  "$env:USERPROFILE\Documents\Ableton\User Library\Presets\Audio Effects\OpenMachina Tap.amxd" -Force
```

Drag **OpenMachina Tap** onto Live's Master track and play audio. See
[`tools/m4l-tap/README.md`](tools/m4l-tap/README.md).

## Layout

```text
crates/mk3-protocol/   Pure wire-format codecs and mapping data
crates/mk3-hardware/   HID discovery, background input events, WinUSB display transport
crates/mk3-display/    Framebuffer, text drawing and dirty-rectangle tracking
crates/mk3-config/     JSON control profiles and validation
crates/mk3-midi/       MIDI mapping engine and edge tracker
crates/mk3-ableton/    OSC/UDP client and Ableton state types
crates/mk3-palette/    Shared shell/device palette (generated)
crates/mk3-live/       Reusable MK3 live-surface engine
crates/mk3-audio/      OSC audio-tap listener and level model
app/desktop/           Tauri 2 + React desktop shell
app/ableton-remote/    Ableton Remote Script
design/                Canonical palette source
tools/mk3-lab/         Diagnostic CLI (inspect/input/leds/display/monitor/midi/ableton/watch)
tools/m4l-tap/         Max for Live master tap and generator
tools/audio-probe/     WASAPI/OSC feasibility probes
profiles/              Editable MIDI profiles
scripts/               Windows baseline and driver helpers
docs/                  Baseline, protocol notes and decisions
```

## Driver policy

- Interface 4 (HID) stays on the Microsoft HID driver.
- Interface 5 (displays) requires WinUSB. This is the only interface that may be
  moved off the Native Instruments driver, and the change must be reversible.
- Interfaces 0 (audio) and 6 (DFU) stay untouched.

The exported Native Instruments driver package and rollback procedure are
recorded in [`docs/windows-baseline.md`](docs/windows-baseline.md).

## References

This work builds on public reverse-engineering research. See
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
