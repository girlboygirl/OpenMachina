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

## midir

- Source: https://github.com/Boddlnagg/midir
- Licence: MIT
- Used for: Windows MIDI output in the `mk3-lab midi` bridge.

## font8x8

- Source: https://github.com/s-nakaoka/font8x8
- Licence: MIT / Apache-2.0
- Used for: rendering text on the MK3 display dashboard.

## Native Instruments

Maschine, Maschine MK3 and Native Instruments are trademarks of Native
Instruments GmbH. This project is not affiliated with or endorsed by Native
Instruments. Users are expected to own the hardware. The application does not
bundle or redistribute NI drivers, firmware or software.
