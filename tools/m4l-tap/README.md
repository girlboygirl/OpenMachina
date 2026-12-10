# OpenMachina master tap

A Max for Live audio effect that sits on Live's master track, passes audio
through unchanged, and sends peak/RMS plus EBU R128 loudness and true-peak
measurements to the OpenMachina application over OSC/UDP.

## Build

```powershell
uv pip install --python tools\audio-probe\.venv\Scripts\python.exe py2max
tools\audio-probe\.venv\Scripts\python.exe tools\m4l-tap\build_tap.py
```

The generator writes `OpenMachina Tap.amxd` plus the `poly~` voice patch
`OpenMachinaTapVoice.maxpat` next to the script. Both are checked in for
convenience.

The initial band count is an even number from 12 to 256. Without `--bands`, the
builder reads the app's `spectrum_bands` setting from
`%APPDATA%\OpenMachina\settings.json`; the app also updates the running device
at runtime.

```powershell
tools\audio-probe\.venv\Scripts\python.exe tools\m4l-tap\build_tap.py --bands 24
```

## Install

Copy the device into the Live User Library and the `poly~` voice into Max's
user Library. Max does not search Ableton's `Presets\Audio Effects` folder for
the voice:

```powershell
$dest = "$env:USERPROFILE\Documents\Ableton\User Library\Presets\Audio Effects"
$maxLibrary = "$env:USERPROFILE\Documents\Max 9\Library"   # Max 8: Documents\Max 8\Library
New-Item -ItemType Directory -Force $maxLibrary | Out-Null
Copy-Item 'tools\m4l-tap\OpenMachina Tap.amxd' $dest -Force
Copy-Item 'tools\m4l-tap\OpenMachinaTapVoice.maxpat' $maxLibrary -Force
```

Then drag the updated device onto Live's Master track, replacing any existing
tap instance. It must stay enabled; the device is a pass-through effect. If the
Max console says `no patcher OpenMachinaTapVoice`, the voice is not on Max's
search path.

The band count is live. The app sends `/mk3/tap/bands N` to the device on UDP
57133 whenever the setting changes (and every couple of seconds). The bank
keeps 256 voices; voices past N mute themselves, so their DSP stops and the
tap's cost follows the selected count. Live still does not hot-reload a changed
device file; that only matters when rebuilding the patch itself.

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
/mk3/audio/specL0..N-1 <float>
/mk3/audio/specR0..N-1 <float>
```

Incoming control, OSC/UDP to `127.0.0.1:57133`:

```text
/mk3/tap/bands <int>    even count, 12..256
```

Peak/RMS values are linear amplitude (`0.0..1.0+`; values above 1.0 indicate
clipping). Loudness values are LUFS, range is LU, and peak values are dBFS/dBTP.
The messages are sent at about 29 Hz. The `N` spectrum bands (even, 12 to 256)
are log-spaced from 60 Hz to 10 kHz and use RMS values per channel.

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
  object, and the spectrum uses a `poly~` bank of `svf~` band-pass filters with
  `average~` RMS windows.
- Max for Live is part of Ableton Live Suite. A future production tap may be a
  VST3 if Max is not available.
