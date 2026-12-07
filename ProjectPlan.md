# MK3 Control — Project Plan

## 1. Objective

Develop a standalone Windows application that turns the Native Instruments Maschine MK3 into a configurable, NI-independent hardware control surface for Ableton Live.

The application will communicate directly with the MK3 over USB, control its buttons, encoders, pads, LEDs and two displays, and provide configurable MIDI control, DAW integration and audio visualisation.

**Core design decision:** Ableton continues using the Maschine MK3 ASIO driver. The standalone application monitors audio passively and must not interfere with Ableton's ownership of the audio device.

## 2. Existing Projects to Reuse

We should build on existing reverse-engineering and implementation work rather than rediscovering the hardware protocol.

| Project | Reuse for | Approach |
|---|---|---|
| [cabl](https://github.com/shaduzlabs/cabl local docs at C:/Users/Administrator/cabl/docs/html/index.html) | MK3 hardware communication, device abstractions and display/control concepts | Primary architectural and protocol reference |
| [openmk3](https://github.com/cannuri/openmk3) | Direct USB/HID access, Rust implementation, display and controller protocols | Primary Rust implementation reference |
| [rebellion](https://github.com/terminar/rebellion) | Existing MK3 interaction and control concepts | Review and adapt useful components |
| [MMK3-HID-Control](https://github.com/Emerah/MMK3-HID-Control) | HID communication and hardware behaviour | Reference for input/output reports |
| [machinista](https://github.com/photogeen/machinista) | Existing MK3 software behaviour and workflow ideas | Reference for feature design |
| [Encdr](https://github.com/RufusIbiza/Encdr) | Windows HID handling and display-related research | Reference only; avoid dependencies on NI services |

**Reuse principle:** inspect licenses, protocol coverage and Windows compatibility before incorporating code. Prefer adapting proven implementations over copying entire projects. The final application must not depend on Maschine software, NI background services or NI's control application.

## 3. Target Architecture

The application will consist of four primary subsystems:

### Desktop application
- Tauri 2
- React
- Configuration interface
- Profile management
- Hardware diagnostics

### Rust core
- Application state and coordination
- Configuration and profiles
- MIDI mapping engine
- Hardware abstraction
- Audio processing coordination

### Hardware subsystem
- Direct USB/HID communication
- Display rendering
- Button, encoder and pad input
- LED and pad RGB control
- Device reconnection and diagnostics

### Audio subsystem
- Maschine MK3 ASIO investigation
- Passive audio capture
- DSP processing
- Metering and spectrum analysis

### Ableton integration
- Python Remote Script
- OSC/UDP communication
- Bidirectional control and state feedback
- Context-sensitive encoder assignments

The Ableton Remote Script should communicate with the desktop application over OSC/UDP for control and feedback, with WebSocket available for configuration and status where useful.

## 4. Development Phases

The order is deliberate: validate the hardware and audio risks before building the full application.

### Phase 1 — Research and Hardware Validation

**Priority: First**

Review `cabl` and `openmk3`, then build a small Rust hardware test application.

Deliverables:
- USB device and interface inspection
- Direct HID communication
- Button, encoder and pad input detection
- LED and pad RGB tests
- Both display test patterns
- USB reconnection handling
- Windows driver compatibility report

**Acceptance criteria:** The MK3 can be operated directly without NI software or services.

### Phase 2 — ASIO and Audio Feasibility

**Priority: Critical technical gate**

Investigate the MK3 audio driver while Ableton is using it.

Deliverables:
- Detect and identify the MK3 ASIO driver
- Determine available playback and capture channels
- Investigate simultaneous capture and driver loopback
- Test whether a second process can access playback audio
- Test WASAPI loopback as a fallback
- Document actual sample rate, buffer and signal-path information

**Acceptance criteria:** Establish a reliable way to monitor the desired playback signal without disrupting Ableton.

**Stop/go decision:** If passive capture is unavailable, investigate alternatives before committing to the audio visualisation implementation.

### Phase 3 — Rust Hardware Core

Turn the working test harness into reusable application modules.

Deliverables:
- Hardware abstraction and USB transport
- Input event processing
- Display framebuffer and rendering engine
- LED and pad lighting control
- Device state and reconnection management
- Hardware diagnostics

**Acceptance criteria:** Stable standalone operation with both screens and all supported controls.

### Phase 4 — Audio Monitoring and Visualisation

Implement the capture method established in Phase 2.

Deliverables:
- Output level meters
- Sample peak and true peak
- RMS and LUFS momentary, short-term and integrated
- Frequency spectrum
- Stereo correlation
- Audio device and driver information

**Acceptance criteria:** Accurate, stable measurements displayed on the MK3 screens while Ableton is running.

### Phase 5 — MIDI Mapping Engine

Build a flexible mapping system independent of Ableton.

Deliverables:
- MIDI CC, note and relative encoder modes
- Per-control mapping and scaling
- Toggle, momentary and incremental behaviour
- MIDI input/output monitoring
- Saveable profiles and presets

**Acceptance criteria:** Any supported MK3 control can be mapped to a MIDI message and configured without modifying application code.

### Phase 6 — Ableton Remote Script

Build the companion Python Remote Script.

Deliverables:
- Transport and tempo control
- Track selection and mixer control
- Volume, pan and sends
- Device and parameter control
- Clip and scene control
- Selected-track/device feedback
- Contextual encoder assignments

**Acceptance criteria:** Bidirectional control and feedback between Ableton and the MK3, including context-sensitive controls inspired by Push.

### Phase 7 — Desktop Application and Integration

Build the full Tauri/React configuration interface.

Deliverables:
- Hardware status and diagnostics
- MIDI mapping editor
- Display layout editor
- Audio monitoring settings
- Ableton integration settings
- Profile management
- Startup and connection management

**Acceptance criteria:** The complete system can be configured and operated without command-line tools.

### Phase 8 — Stability and Release

Deliverables:
- Long-duration operation tests
- USB disconnect/reconnect recovery
- Ableton restart and reconnection tests
- Audio driver conflict testing
- CPU and memory profiling
- Installer and documentation

**Acceptance criteria:** Reliable daily use without NI software dependencies.

## 5. Proposed Repository Structure

```text
mk3-control/
├── app/
│   ├── desktop/             # Tauri + React
│   └── ableton-remote/      # Python Remote Script
├── crates/
│   ├── mk3-hardware/        # USB/HID and device protocol
│   ├── mk3-display/         # Display rendering
│   ├── mk3-midi/            # MIDI mapping engine
│   ├── mk3-audio/           # Capture and DSP
│   ├── mk3-core/            # State and coordination
│   └── mk3-config/          # Profiles and settings
├── tools/
│   ├── usb-inspector/
│   ├── hid-monitor/
│   ├── display-test/
│   └── audio-test/
├── profiles/
├── docs/
└── tests/
```

## 6. Main Technical Risks

| Risk | Mitigation |
|---|---|
| Windows USB interface access | Validate HID/WinUSB bindings before changing drivers |
| Display protocol complexity | Reuse `cabl` and `openmk3` research |
| ASIO exclusive access | Validate passive capture before building audio features |
| Ableton API limitations | Keep the Remote Script separate and use explicit feedback messages |
| USB and audio timing | Keep hardware and DSP processing asynchronous |
| Protocol changes or undocumented behaviour | Maintain hardware tests and protocol documentation |

**Important Windows constraint:** Do not replace Windows' existing HID driver with WinUSB simply because one interface requires it. First establish which interfaces need which driver and whether the change would interfere with other MK3 functions.

## 7. Estimated Schedule

For one experienced developer, assuming the existing research is reusable:

| Phase | Estimate |
|---|---:|
| Hardware validation | 1–3 weeks |
| Audio feasibility | 1–2 weeks |
| Rust hardware core | 1–2 weeks |
| Audio monitoring | 2–3 weeks |
| MIDI mapping | 2–3 weeks |
| Ableton integration | 2–4 weeks |
| Desktop application | 2–3 weeks |
| Stability and release | 1–2 weeks |

These tasks can overlap after the initial technical gates.

**Planning estimate: approximately 12–20 weeks**, with ASIO capture feasibility and Windows USB compatibility being the largest sources of uncertainty.

## 8. Immediate Next Steps

Start with two small, independent proof-of-concept tools rather than the complete application.

### A. MK3 Hardware Test Harness

Technology: Rust.

Based on `openmk3` and `cabl`.

Tasks:
- Enumerate and inspect USB interfaces
- Test all physical controls
- Draw test patterns on both displays
- Test LEDs and pad illumination
- Verify direct communication without NI software
- Document driver requirements

### B. MK3 ASIO Test Harness

Tasks:
- Detect the MK3 ASIO driver
- Inspect channel and format capabilities
- Test playback monitoring while Ableton is running
- Determine whether a usable loopback or parallel capture path exists
- Record any driver ownership conflicts

Once these two tests pass, establish the core interfaces and start building the actual application.

## 9. First Milestone

The first milestone is not a polished interface.

It is proof that we can:

1. Independently control the Maschine MK3 hardware.
2. Access both displays and all required physical controls.
3. Monitor the MK3's playback audio while Ableton continues using its ASIO driver.
4. Operate without Maschine software, NI background services or other NI dependencies.

These are the two foundational technical risks. They should be resolved before committing to the full application implementation.

## 10. Implementation Progress

Status as of 2026-12-07.

### Proven on hardware

- Direct HID input on interface 4 without NI user-mode software.
- All button, pad-pressure, encoder, touch-strip and analog-knob reports decode.
- Button, pad and touch-strip LED output over HID reports `0x80` and `0x81`.
- Both 480x272 displays render test patterns using the **Legacy16** display
  packet layout (16-byte header, 4-byte command chunks).
- MI_05 is bound to WinUSB while MI_00 (audio) and MI_04 (HID) remain on their
  original drivers.
- Ableton Live continues to play through the MK3 ASIO driver after the MI_05
  change.
- HID disconnect/reconnect and pad input recovery were verified across two
  unplug/replug cycles.
- A Max for Live master tap (`tools/m4l-tap/OpenMachina Tap.amxd`) sends stereo
  peak/RMS levels over OSC/UDP while Live keeps using MK3 ASIO.
- Stereo pass-through and clean audio through the tap are confirmed.
- `mk3-lab monitor` renders live levels on both MK3 displays; the dashboard was
  visually confirmed on hardware at 8 fps.
- The lab logic has been split into reusable crates:
  - `mk3-hardware` — HID discovery, background input event stream and WinUSB
    display transport.
  - `mk3-display` — framebuffer, text drawing and dirty-rectangle tracking.
- The monitor now transfers only changed display regions. The current dashboard
  averages about 3.6 bulk transfers per frame at 10 fps.
- `mk3-config` and `mk3-midi` provide validated JSON profiles and a testable
  MIDI mapping engine.
- `mk3-lab midi` lists ports, dry-runs mapped messages and can send to a MIDI
  output. The default profile maps pads, buttons, macro encoders, master wheel,
  analog knobs and touch strips.
- Encoder inputs are stepless with a 0–999 position range; relative MIDI output
  uses an 8-count-per-step sensitivity with remainder accumulation.
- Live encoder updates accumulate raw deltas and flush one relative OSC command
  per 100 ms Remote Script tick. The 1000-count seam is fixed, and the coalesced
  encoder path passed hardware testing without jitter.
- The Ableton Remote Script (`app/ableton-remote/OpenMachina`) and the
  `mk3-ableton` OSC client implement transport, track selection, mixer
  volume/pan/mute/solo/sends, device parameters, clip/scene launching and JSON
  state feedback.
- The Remote Script is active in Live and verified for state feedback, track
  selection, transport, volume, pan and tempo.
- `mk3-lab live` provides an MK3 Ableton control surface with three pages:
  Channel (selected-track volume/pan/sends), Device (eight parameters, Device On
  moved to `d8`) and Mixer (eight-track volume bank with wheel/arrow navigation).
- The dashboard uses embedded IBM Plex Mono (rendered with `ab_glyph`) and
  labelled four-encoder strips on each screen. Page and device-navigation LEDs
  are dimly lit, with full brightness for the active page.
- The full Ableton page/control acceptance test passed on a populated set:
  page switching, encoder parameters, device on/off, mixer bank volumes,
  wheel/arrow navigation, pad clip launch/colour and navigation LED contrast.
- Ableton-driven LED feedback is confirmed on hardware: Play/Record/Group A
  lit while playing and recording on the selected track. LEDs clear on exit.
- Selected-track Mute and Solo shortcuts and their LEDs are implemented; they
  still need a hardware press test.

### Desktop shell (implemented, browser-verified)

- `app/desktop` is a Tauri 2 + React + TypeScript shell with Dashboard, Hardware,
  Ableton, Live Pages, MIDI Profiles, Display, Audio and Settings pages.
- Settings, MIDI profiles and the editable live layout persist under
  `%APPDATA%\OpenMachina`; the Tauri host exposes hardware diagnostics, display
  tests and a 10 Hz Ableton state/command service.
- The shell and device UI share `design/palette.json`. Generated outputs are
  `app/desktop/src/palette.css` and `crates/mk3-palette/src/lib.rs`, checked by
  `npm run palette:check` during the shell build.
- `crates/mk3-live` is the reusable live-surface engine shared by `mk3-lab live`
  and the Tauri host. The host starts it with the saved layout, applies page
  order/names, channel slots, skipped device parameters and mixer navigation,
  and restarts it when the layout or FPS settings change.
- An MK3 surface lock file prevents the CLI and desktop host from driving the
  MK3 simultaneously. The host waits for its OSC bridge before opening the live
  surface.
- The desktop host can switch between the Ableton live surface and a standalone
  MIDI bridge. MIDI mode validates the saved profile, opens the configured MIDI
  output and streams note/CC/encoder messages. The modes are mutually exclusive.
- The native shell was switched Live -> MIDI -> Live: MIDI mode opened the saved
  profile and `Maschine MK3 Ctrl MIDI`, the live surface stopped, and switching
  back restored the Ableton surface. A physical-control note/CC press test is
  still pending.
- MIDI mode now supports Live 12 scale keyboard pads. The Keyboard button
  toggles the mode and its LED; the bridge reads scale root/name/intervals and
  excludes top-level Drum Racks and tracks without a MIDI instrument. Notes are
  emitted on the selected MIDI output and require a virtual MIDI route into Live.
- `crates/mk3-audio` owns the master-tap UDP listener and the Windows render
  endpoint peak meter. The Tauri host exposes both to the Dashboard and Audio
  page and restarts the tap when its port changes.
- Audio levels were verified both with synthetic OSC packets on 57130 and with
  the live M4L tap. Changing the port to 57140 and back restarted the listener
  and resumed the feed.
- The M4L master tap now uses Max's `loudness~` for EBU R128 momentary,
  short-term and integrated LUFS, loudness range, sample peak and true peak.
  The Rust audio service parses these OSC messages and the Audio page displays
  them alongside the existing peak/RMS meters. Existing Live sets must replace
  the loaded tap device to pick up the new analysis.
- Windows system-audio peak metering via `IAudioMeterInformation` was verified
  while Live held native MK3 ASIO and both Live and system audio were playing.
  The WDM endpoint peak moved independently of the master tap, so the two
  sources can be displayed side by side.
- Stretch goal: investigate deeper system-audio metering access (true RMS, LUFS,
  spectra and per-application levels). Endpoint metering exposes peak only; a
  sample capture path is still required for those metrics.
- The display renderer accepts a custom `.ttf`/`.otf` path from settings and
  validates it before starting the live surface. Embedded IBM Plex Mono remains
  the default.
- Mixer view now uses Ableton track output meters above the encoder cards and
  cycles through Tracks, Loudness and Spectrum screens with the Mixer button.
  Metering screens run at 60 fps, driven by a ~60 Hz meter-only OSC stream from
  the Remote Script's track output-meter listeners.
- The master tap now provides twelve log-spaced stereo spectrum bands
  (60 Hz-10 kHz) in addition to peak/RMS, EBU R128 loudness and true peak.
- The native shell was launched with the in-process live surface: it acquired
  the MK3, applied the saved layout, received Ableton state, restarted after a
  page-name change, and stopped/started cleanly. Physical-control and display
  acceptance still need the hands-on pass.
- The shell renders without console errors in browser demo mode, and all shell
  pages pass the Impeccable UI detector.
- Windows MSI and NSIS installers build through `npm run tauri build`.
  Start-minimised and single-instance launch behavior were verified against the
  release binary; a second launch focuses and restores the existing window.
  Installer artifacts are under `target/release/bundle/`.

### Corrected assumptions

- The local `shaduzlabs/cabl` checkout has no Maschine MK3 support. The MK3
  protocol references are the Drachenkaetzchen/cabl notes,
  `asutherland/ni-controllers-lib` and `cannuri/openmk3`.
- `openmk3` is not a Windows implementation. Its Windows transport is a stub,
  and parts of its HID/display codecs differ from the hardware-verified
  `ni-controllers-lib` mapping. Treat it as architecture, not ground truth.
- Displays cannot be reached through MI_04. MI_05 must be bound to WinUSB; this
  is a per-interface change and does not require replacing the HID driver.
- Direct passive capture of Ableton's MK3 ASIO output through WASAPI loopback is
  not available. The chosen path is a master-insert tap. FlexASIO is a fallback
  but changes Live's driver, removes MK3 inputs and reports about 50 ms output
  latency.

### Next implementation steps

1. Add the spectrum feed. LUFS, loudness range and true peak are now delivered
   by the tap; spectrum still needs an FFT/audio-sample path.
2. Validate the in-process live surface and standalone MIDI bridge together on
   hardware, including mode switching, physical controls and hotplug recovery.
3. Finish runtime hardening and validate the packaged installer on a clean
   Windows profile.
4. Stretch: deeper system-audio metering access for RMS, LUFS, spectra and
   per-application levels beyond the Windows endpoint peak meter.

### Working artifact layout

```text
crates/mk3-protocol/       verified HID/display codecs and mapping data
crates/mk3-hardware/       HID event stream and WinUSB display transport
crates/mk3-display/        framebuffer, drawing and dirty rectangles
crates/mk3-config/         JSON profiles and validation
crates/mk3-midi/           MIDI mapping engine
crates/mk3-ableton/        OSC client and Ableton state types
crates/mk3-palette/        Shared shell/device palette (generated)
crates/mk3-live/           Reusable MK3 live-surface engine
crates/mk3-audio/          OSC audio-tap listener and level model
app/desktop/               Tauri 2 + React desktop shell
app/ableton-remote/        Ableton Remote Script
design/                    Canonical palette source
tools/mk3-lab/             inspect/input/leds/display/monitor/midi/ableton/watch CLI
tools/m4l-tap/             generated Max for Live master tap and builder
tools/audio-probe/         WASAPI and OSC feasibility probes
profiles/                  editable MIDI profiles
drivers/mk3-winusb/        lab INF for WinUSB on MI_05
docs/                      baseline, protocol notes and decisions
```

### Reproduction commands

```powershell
cargo test --workspace
cargo run -p mk3-lab -- inspect --descriptor
cargo run -p mk3-lab -- input --learn
cargo run -p mk3-lab -- leds --mode all
cargo run -p mk3-lab -- display --display both --pattern bars
cargo run -p mk3-lab -- monitor --fps 10
```