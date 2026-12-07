# OpenMachina master tap

A Max for Live audio effect that sits on Live's master track, passes audio
through unchanged, and sends peak/RMS plus EBU R128 loudness and true-peak
measurements to the OpenMachina application over OSC/UDP.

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

Then drag the updated device onto Live's Master track, replacing any existing
tap instance. It must stay enabled; the device is a pass-through effect. Live
does not hot-reload an already loaded Max device, so replace the device after
rebuilding it.

## Protocol

OSC/UDP to `127.0.0.1:57130`:

```text
/mk3/audio/peakL <float>
/mk3/audio/peakR <float>
/mk3/audio/rmsL  <float>
/mk3/audio/rmsR  <float>
/mk3/audio/lufsM <float>
/mk3/audio/lufsS <float>
/mk3/audio/lufsI <float>
/mk3/audio/lra   <float>
/mk3/audio/peakDb <float>
/mk3/audio/truePeakDb <float>
/mk3/audio/specL0..11 <float>
/mk3/audio/specR0..11 <float>
```

Peak/RMS values are linear amplitude (`0.0..1.0+`; values above 1.0 indicate
clipping). Loudness values are LUFS, range is LU, and peak values are dBFS/dBTP.
The messages are sent at about 29 Hz. The twelve spectrum bands are
log-spaced from 60 Hz to 10 kHz and use RMS values per channel.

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
  forwards measurements. EBU R128 analysis uses Max's built-in `loudness~`
  object. Spectrum work remains future work.
- Max for Live is part of Ableton Live Suite. A future production tap may be a
  VST3 if Max is not available.
