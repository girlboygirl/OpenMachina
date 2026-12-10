# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Ableton Live users who own a Native Instruments Maschine MK3 and want to keep
using the hardware without launching Maschine software or depending on NI
background services.

They work at a desk or in a live setup with Live open, the MK3 connected over
USB, and the MK3 audio interface already in use by Live.

## Product Purpose

OpenMachina turns the MK3 into a standalone Windows control surface for Ableton
Live. It drives the MK3 directly over HID and WinUSB, renders both displays and
LEDs, and provides live mixing, clip launching, a pad keyboard and MPE control.

Success means the surface is reliable enough for daily Ableton sessions: pages
switch predictably, notes do not stick, hardware reconnects recover, and the
shell never gets in the way of the physical controls.

## Positioning

A neighboring controller app would need to reproduce all of this together:
direct MK3 HID and display control, MPE keyboard input over a local Windows MIDI
Services loopback, and audio analysis without taking Live off the MK3 ASIO
driver. OpenMachina keeps the hardware workflow authoritative and uses the
master-tap path instead of replacing Live's audio driver.

## Operating Context

- Windows 11 with the MK3 connected over USB.
- Ableton Live 12 with the MK3 ASIO driver as the primary audio device.
- A Max for Live master tap on Live's Master track for metering and analysis.
- Windows MIDI Services loopback for keyboard and MPE notes.
- The desktop shell is used for setup, page layout, pressure tuning, diagnostics
  and audio reference; the MK3 remains the performance surface.

## Capabilities and Constraints

- Direct HID input for buttons, pads, pressure, encoders, wheel, knobs and touch
  strips.
- WinUSB display output on both MK3 screens and LED output for buttons and pads.
- Ableton Remote Script over OSC/UDP for transport, tracks, devices, clips,
  scenes, scale state and meter feedback.
- Live pages for Channel, Device and Mixer, with editable names, order, encoder
  slots and device-parameter skips.
- Pad keyboard with chromatic and scale-fit layouts, MPE with 15 voices and
  per-note channel pressure.
- Audio from the master tap: peak/RMS, EBU R128 loudness, true peak and stereo
  spectrum. System-audio metering is peak-only.
- Ableton must keep the MK3 ASIO device. OpenMachina must not replace it with a
  custom driver or require FlexASIO for the primary path.
- Keyboard and MPE routing require the Windows MIDI Services loopback pair.
- The physical MK3 controls stay authoritative; the shell is configuration and
  reference, not the primary performance interface.
- Direct WASAPI capture of Live's ASIO output is unavailable and is an accepted
  platform limit.

## Brand Commitments

The product name is OpenMachina. The shell and device UI share one restrained
palette defined in `design/palette.json`; hardware diagnostics are the only
place for raw test colours. No customer logos, testimonials or third-party brand
assets are available or should be invented.

## Evidence on Hand

- `README.md`: setup, loopback procedure, remote script and audio-tap guidance.
- `ProjectPlan.md`: current architecture, status, remaining work and risks.
- `ISSUES.md`: open debt and accepted limitations.
- `docs/ableton-remote.md`, `docs/midi-profiles.md`,
  `docs/pressure-response.md`, `docs/windows-baseline.md` and
  `docs/decisions/0001-winusb-mi05.md`,
  `docs/decisions/0002-audio-capture.md`: hardware, protocol, audio and pressure
  evidence.
- `DESIGN.md` and `design/palette.json`: incumbent shared visual system.
- Hardware validation notes in the README and Project Plan. There are no
  customer testimonials, benchmarks, pricing claims or press assets.

## Product Principles

1. **Physical controls first.** The MK3 remains the performance surface; the
   shell supports setup, tuning and diagnostics.
2. **Preserve Live's audio path.** Keep native MK3 ASIO and the master tap;
   never trade the primary path for convenience.
3. **No NI runtime dependency.** Direct hardware access is the product, not a
   wrapper around Maschine software.
4. **Recover without stuck state.** Notes, LEDs, displays, sockets and hardware
   reconnects must fail safely.
5. **Earn trust through restraint.** Predictable pages, honest status and a
   low-chrome interface beat expressive chrome during a session.
