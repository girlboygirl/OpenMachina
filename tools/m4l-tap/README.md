# OpenMachina master tap

A Max for Live audio effect that sits on Live's master track, passes audio
through unchanged, and sends peak/RMS levels to the OpenMachina application over
OSC/UDP.

## Build

```powershell
uv pip install --python tools\audio-probe\.venv\Scripts\python.exe py2max
tools\audio-probe\.venv\Scripts\python.exe tools\m4l-tap\build_tap.py
```

The generator writes `OpenMachina Tap.amxd` next to the script. The generated
device is checked in for convenience.

## Install

Copy the device into the Live User Library:

```powershell
Copy-Item 'tools\m4l-tap\OpenMachina Tap.amxd' `
  "$env:USERPROFILE\Documents\Ableton\User Library\Presets\Audio Effects\OpenMachina Tap.amxd" -Force
```

Then drag it onto Live's Master track. It must stay enabled; the device is a
pass-through effect.

## Protocol

OSC/UDP to `127.0.0.1:57130`:

```text
/mk3/audio/peakL <float>
/mk3/audio/peakR <float>
/mk3/audio/rmsL  <float>
/mk3/audio/rmsR  <float>
```

Values are linear amplitude (`0.0..1.0+`; values above 1.0 indicate clipping).
The messages are sent at about 29 Hz.

## Test

With Live playing and the device enabled:

```powershell
tools\audio-probe\.venv\Scripts\python.exe tools\audio-probe\osc_listen.py --seconds 10
cargo run -p mk3-lab -- monitor --fps 8
```

## Notes

- `plugin~` and `plugout~` must be used without channel arguments for stereo.
  The initial `plugin~ 2` / `plugout~ 2` build passed only the left channel.
- The device intentionally does no audio processing; it only analyses and
  forwards levels. DSP and spectrum work stay in the Rust application.
- Max for Live is part of Ableton Live Suite. A future production tap may be a
  VST3 if Max is not available.
