# Third-party notices

This project adapts protocol knowledge and mapping data from public
reverse-engineering projects. No Native Instruments software, firmware or
proprietary content is distributed here.

## asutherland/ni-controllers-lib

- Source: https://github.com/asutherland/ni-controllers-lib
- Licence: ISC (declared in `package.json`)
- Used for: `crates/mk3-protocol/assets/maschine_mk3_config.json` (MK3 button,
  knob, LED and display mappings) and the display packet layout used as the first
  hardware experiment.

The mapping file is copied verbatim as a data asset. The surrounding Rust code is
an independent implementation.

## shaduzlabs/cabl and Drachenkaetzchen/cabl

- Sources: https://github.com/shaduzlabs/cabl and
  https://github.com/Drachenkaetzchen/cabl
- Licence: MIT
- Used for: architectural reference (device/coordinator abstraction, display
  and LED concepts) and MK3 protocol documentation pointers. The local
  shaduzlabs checkout does not contain MK3 support; the MK3 notes are from the
  Drachenkaetzchen fork and related research.

## cannuri/openmk3

- Source: https://github.com/cannuri/openmk3
- Licence: MIT OR Apache-2.0
- Used for: Rust workspace architecture, transport abstractions and a second
  opinion on display/HID packet layouts. The Windows backend in that project is a
  stub and its codecs are not treated as hardware-verified.

## py2max

- Source: https://github.com/shakfu/py2max
- Licence: MIT
- Used for: generating the `OpenMachina Tap.amxd` Max for Live device from a
  Python script. This is a development-time tool; it is not shipped to users.

## Expression and pressure-response references

These projects informed the keyboard pressure pipeline in
`crates/mk3-midi/src/keyboard.rs`, its settings in
`crates/mk3-live/src/keyboard.rs`, and the design notes in
`docs/pressure-response.md`. The OpenMachina implementation is independent Rust;
no source code, tables or prose were copied. Remove an entry here if the
corresponding implementation or design note is removed later.

### rogerlinndesign/linnstrument-firmware

- Source: https://github.com/rogerlinndesign/linnstrument-firmware
- Licence: Apache-2.0
- Copyright: Roger Linn Design
- Used for: design reference for note-on velocity capture and latching
  (`calcVelocity`), separate onset and continuation thresholds (`sensorLoZ` and
  `sensorFeatherZ`), adaptive pressure slew (`handleZExpression`), and release
  velocity estimated from the last pressure drops (`refreshZ`). The algorithms
  were reimplemented for the MK3's 12-bit, delta-packet pressure stream rather
  than copied.

### Sensel Morph API documentation

- Sources: https://sensel.github.io/morph-docs/app/ and
  https://github.com/sensel/morph-docs
- Licence: no explicit repository licence; referenced as factual documentation
  only, with no text or code reproduced.
- Copyright: Sensel, Inc.
- Used for: the dynamic baseline concept (removing unintended resting force over
  time), minimum contact force, and the force-image/contact-delta model used to
  reason about pad pressure and release behaviour.

### git-moss/DrivenByMoss

- Source: https://github.com/git-moss/DrivenByMoss
- Licence: LGPL-3.0
- Copyright: Jürgen Moßgraber
- Used for: design reference for exposing pad response as several user-facing
  parameters (Push 3's threshold, drive, compand and range) rather than a single
  sensitivity value, and for the MPE configuration surface. No Java source was
  copied; the OpenMachina settings are an independent Rust design.

### svgeesus/MPE-notes

- Source: https://github.com/svgeesus/MPE-notes
- Licence: MIT
- Used for: comparison notes on the final MPE 1.0 specification, especially the
  requirement that Channel Pressure is zero immediately before Note On and Note
  Off, and that Lift (note-off velocity) is a separate expression dimension.

### MIDI Association MPE specification

- Source: https://midi.org/mpe-midi-polyphonic-expression (M1-100-UM v1.1)
- Licence: MIDI Association specification; not redistributed.
- Used for: normative behaviour implemented by the keyboard pipeline — Channel
  Pressure zero before Note On and Note Off, per-note member-channel pressure,
  note-off velocity as Lift, and the rule that expression after Note Off does not
  affect the release.

### MIDI community MPE field guide

- Source: https://midi.community/docs/mpe/
- Licence: documentation; referenced only, with no text reproduced.
- Used for: the canonical per-note message order (CC74, Pressure 0, Pitch Bend,
  Note On) and the note-off velocity example used in
  `docs/pressure-response.md`.

## midir

- Source: https://github.com/Boddlnagg/midir
- Licence: MIT
- Used for: Windows MIDI output in the `mk3-lab midi` bridge and the live
  keyboard/MPE note output in `mk3-live`.

## IBM Plex Mono

- Source: https://github.com/IBM/plex
- Licence: SIL Open Font License 1.1 (`crates/mk3-display/assets/OFL.txt`)
- Used for: the default display typeface on the MK3 dashboard.

## Lucide icons

- Source: https://lucide.dev
- Licence: ISC
- Used for: the shell status and transport SVG paths (link, unlink,
  triangle-alert, minus, play, record) in `app/desktop/src/components.tsx` and
  the page-order arrows in `app/desktop/src/pages/LivePages.tsx`.

New icons are copied from https://icon-sets.iconify.design/ after checking the
licence of the set they come from. Add that set to this file when one is used.

## ab_glyph

- Source: https://github.com/alexheretic/ab-glyph
- Licence: Apache-2.0 / MIT
- Used for: rasterising the embedded IBM Plex Mono font into RGB565 text.

## Native Instruments

Maschine, Maschine MK3 and Native Instruments are trademarks of Native
Instruments GmbH. This project is not affiliated with or endorsed by Native
Instruments. Users are expected to own the hardware. The application does not
bundle or redistribute NI drivers, firmware or software.
