# Decision 0002 — Audio capture path

Status: accepted. Master tap is the primary path; FlexASIO remains an optional
fallback. Updated 2026-12-09.

## What Live is using

From Ableton Live 12.2.7's log on this machine:

- Driver type: ASIO
- Input device: Maschine MK3
- Output device: Maschine MK3
- Sample rate: 96000 Hz
- ASIO input channels: 2
- ASIO output channels: 4
- ASIO buffer: 384 samples (minimum = maximum = default)
- Sample type: `ASIOSTInt32LSB`

`nimc3asio64.dll` is loaded in the Live process. This is the configuration the
project must support.

## Passive loopback result

The MK3's WDM "Main" render endpoint exposes a WASAPI loopback device at
48 kHz. Attempting to open that loopback endpoint while Live owns the MK3 ASIO
driver did not fail cleanly: `PyAudioWPatch` / PortAudio blocked indefinitely in
`Pa_OpenStream`. The process was killed after 30 seconds without producing a
stream.

This is consistent with ASIO taking exclusive control of the hardware and
bypassing the Windows audio engine. A WASAPI loopback endpoint cannot capture an
ASIO stream.

**Conclusion so far: direct passive capture of Ableton's ASIO output through the
MK3 WDM loopback is not available.**

## Candidate fallbacks

1. **FlexASIO shared-WASAPI route** — Live uses FlexASIO, which opens the MK3
   WDM output in shared mode. The application then captures the MK3 loopback
   endpoint. This changes Live's ASIO driver and adds shared-mode latency, but it
   is entirely software and does not require a device on Live's master.
2. **Master insert tap** — a Max for Live/VST device on Live's master sends
   analysis data or audio to the application. This preserves MK3 ASIO and is the
   most reliable capture point, but requires the user to add a device to the Live
   set.
3. **Physical loopback** — MK3 outputs to a second audio interface and capture
   there. Reliable but requires extra hardware; not suitable as the primary
   product path.

The plan's preferred order is master insert first, FlexASIO second. FlexASIO is
already installed and can be tested without building a plugin, so it is being
tested first for evidence.

## FlexASIO route — isolated test result

With Live closed, FlexASIO was configured for:

- backend: Windows WASAPI (shared mode)
- output: `Main (Maschine MK3 WDM Audio)`
- input: disabled
- buffer: 480 samples at 48 kHz

`FlexASIOTest.exe` played a 1 kHz float32 stereo tone through FlexASIO and passed
all 1000 buffer switches. The WASAPI loopback probe simultaneously captured the
MK3 Main endpoint:

- 288,768 frames in 6.04 s
- channel peaks 0.621 FS / 0.621 FS
- RMS -13.2 dBFS / -13.3 dBFS
- FlexASIO reported 2400 samples (50 ms) output latency

This proves the software route works: Live can use FlexASIO, and a separate
process can capture the MK3 WDM loopback without exclusive-access conflicts.

## FlexASIO route — Live end-to-end result

Live was switched to FlexASIO with a 48 kHz sample rate and 480-sample buffer.
Live's log reports:

- Driver: FlexASIO
- Input channels: 0
- Output channels: 2
- Buffer: 480 samples (min = max = default)
- Sample type: `ASIOSTFloat32LSB`
- No streaming errors in the captured log window

The loopback probe recorded 480,256 frames in 10.01 s:

- channel peaks 1.000 FS / 1.000 FS
- RMS -16.55 dBFS / -16.63 dBFS

So the software-only route is functional end to end. Its costs are:

- Live's audio driver is now FlexASIO, not the MK3 ASIO driver.
- FlexASIO exposes 0 input channels in this configuration, so the MK3 inputs
  disappear from Live.
- FlexASIO reports about 50 ms output latency at 480 samples/48 kHz.
- Shared-mode WASAPI adds a dependency on the Windows audio engine.

The remaining decision is whether those trade-offs are acceptable. If not, the
master-insert tap is the fallback that preserves MK3 ASIO and low-latency
monitoring.

## Master-insert tap — chosen primary path

A Max for Live master tap has been generated from Python with `py2max`:

- Source generator: `tools/m4l-tap/build_tap.py`
- Device: `tools/m4l-tap/OpenMachina Tap.amxd`
- Installed copy: `Documents\Ableton\User Library\Presets\Audio Effects\OpenMachina Tap.amxd`

The device receives Live's master audio through `plugin~`, passes it through
`plugout~`, and sends four OSC messages at roughly 29 Hz:

```text
/mk3/audio/peakL
/mk3/audio/peakR
/mk3/audio/rmsL
/mk3/audio/rmsR
```

Validation:

- The first build used `plugin~ 2` / `plugout~ 2` and passed only the left
  channel through.
- It was rebuilt with plain `plugin~` / `plugout~` so the default stereo
  configuration is used.
- Stereo pass-through and clean audio were confirmed by listening.
- `python-osc` received 3,456 messages in 30 seconds from the rebuilt device.
- `mk3-lab monitor --fps 8 --seconds 20` received both L/R values and rendered
  160 display frames in 20 seconds.
- Both MK3 displays showed the OpenMachina dashboard with moving meters.
- Live remained on the MK3 ASIO driver at 96 kHz / 384 samples; no FlexASIO
  switch is required.

The monitor uses `mk3-display` dirty-rectangle tracking. The current dashboard
sends about 3.6 bulk transfers per display frame at 10 fps instead of a full
frame per screen.

This makes the master tap the primary audio path. FlexASIO remains an optional
software-only fallback for users who do not want a device on the Live master.

## System endpoint peak metering — 2026-12-07

A new path was verified while Live continued to use native MK3 ASIO:

- Windows exposes `IAudioMeterInformation` on render endpoints.
- Reading the `Main (Maschine MK3 WDM Audio)` endpoint peak does not require
  opening a WASAPI loopback stream.
- With Live playing through native ASIO and system audio also playing through
  the MK3 WDM endpoint, a 10-second probe measured:
  - WDM Main peak: roughly `0.108?0.147` (`-19.4` to `-16.7 dBFS`)
  - Ableton master-tap RMS: roughly `0.066 / 0.055` (`-23.6 / -25.2 dBFS`)
- The WDM peak did not track the Ableton tap, confirming the two sources are
  independent.

This gives OpenMachina a system-only reference peak meter that coexists with
native ASIO and the master tap. It does not provide samples, so true RMS, LUFS,
spectra and per-application metering remain a stretch goal requiring a deeper
capture path.

## EBU R128 loudness feed — 2026-12-07

The master tap was extended with Max's built-in `loudness~ 2 @interval 33`:

- momentary LUFS (400 ms)
- short-term LUFS (3 s)
- integrated LUFS
- loudness range in LU
- sample peak in dBFS
- true peak in dBTP

The device still passes master audio through unchanged; analysis is added in
parallel. The Rust audio service parses these OSC values and the Audio page
shows them alongside peak/RMS. This avoids a separate sample-capture path for
loudness while keeping native MK3 ASIO.

The same tap now carries twelve log-spaced RMS spectrum bands per channel
(60 Hz to 10 kHz), generated with `svf~` band-pass filters and `average~` RMS
windows. The live surface uses these bands for the mixer spectrum screens.

## Test assets

- FlexASIO config: `C:\Users\Administrator\FlexASIO.toml`
  (`Windows WASAPI`, output `Main (Maschine MK3 WDM Audio)`, shared mode).
- Test tone: `C:\Users\Administrator\AppData\Local\Temp\opencode\flexasio-test.wav`
  (10 s, 1 kHz, stereo, 48 kHz).
- Probe: `tools/audio-probe/loopback_probe.py`.

The global FlexASIO config was a lab artifact and has been removed after
testing so it does not silently change other applications. The settings above
can be recreated if the fallback is needed again.
