# MIDI profiles

OpenMachina maps MK3 controls to MIDI through JSON profiles in `profiles/`.
The default profile is [`profiles/default.json`](../profiles/default.json).

## Commands

```powershell
# Show available MIDI output ports
cargo run -p mk3-lab -- midi --list-ports

# Validate and print the generated messages without opening a port
cargo run -p mk3-lab -- midi --dry-run --verbose

# Send to a MIDI output port (default: Maschine MK3 Ctrl MIDI)
cargo run -p mk3-lab -- midi --port "Maschine MK3 Ctrl MIDI"
```

`--profile <path>` selects another profile. `--seconds N` stops after N
seconds.

The desktop shell can run this bridge in-process. Select **MIDI mode** on the
MIDI Profiles page; the shell validates the saved profile, opens the configured
output port and streams mapped controls. The live Ableton surface and the MIDI
bridge are mutually exclusive because both own the MK3 HID interface. Do not
run `mk3-lab midi` while the desktop shell is running in either mode.

## Profile format

```json
{
  "name": "Default",
  "controls": {
    "play": {
      "type": "note",
      "channel": 1,
      "note": 36,
      "mode": "momentary"
    },
    "shift": {
      "type": "cc",
      "channel": 1,
      "cc": 27,
      "mode": "toggle"
    },
    "k1": {
      "type": "encoder",
      "channel": 1,
      "cc": 100,
      "mode": "relative_offset",
      "max": 999,
      "sensitivity": 8
    },
    "pad1": {
      "type": "note",
      "channel": 1,
      "note": 36,
      "mode": "momentary"
    }
  }
}
```

### Mappings

- `note` — note on with velocity 127 for buttons; pads use pressure-derived
  velocity. Release sends note off.
- `cc` — 127 on press, 0 on release.
- `encoder` — relative or absolute CC output.
- `disabled` — explicitly ignored.

### Button modes

- `momentary` — on while held.
- `toggle` — alternates on/off on each press; releases are ignored.

### Encoder modes

- `relative_offset` — 64 = no movement, 65 = one step up, 63 = one step down.
- `relative_signed` — 1 = up, 127 = down.
- `absolute` — scale the raw absolute position to 0..=127 using `max`.

The macro encoders are **stepless** and report a 0–999 position. `sensitivity`
is the number of raw counts per MIDI step in relative modes. The default uses
`8` for the macro encoders, which is about 125 MIDI steps for a full
1000-count revolution. Remainders are accumulated, so slow movement is not
lost. The master wheel uses `max: 15` and `sensitivity: 1`.

### Control names

- Buttons: `play`, `shift`, `g1`...`g8`, `scene`, `pattern`, `d1`...`d8`, etc.
  The full set comes from `crates/mk3-protocol/assets/maschine_mk3_config.json`.
- Macro encoders: `k1`...`k8`.
- Master wheel: `master`.
- Analog knobs: `micInGain`, `headphoneVolume`, `masterVolume`.
- Touch strips: `touchStrip1`, `touchStrip2`.
- Pads: `pad1`...`pad16`.

Profiles are validated against the embedded MK3 control map at startup.

## Default mapping

- Pads: notes 36..51 on channel 1.
- Buttons: sequential CC numbers starting at 20 in the embedded button order.
- Macro encoders: CC 100..107, relative offset.
- Master wheel: CC 108, relative offset.
- Master volume: CC 7.
- Headphone volume: CC 8.
- Mic gain: CC 9.
- Touch strips: CC 10 and 11.

## Ableton scale keyboard pads

The desktop MIDI bridge can apply Live 12's project scale to the sixteen pads:

- Enable **Apply Live scale to keyboard pads** on the MIDI Profiles page.
- Press the MK3 **Keyboard** button to toggle scale pad mode. Its LED reflects the
  state.
- The bridge reads `scale_mode`, `scale_name`, `root_note` and
  `scale_intervals` from the Remote Script.
- Scale pad mode is ignored for the selected track when a top-level Drum Rack is
  present, when no MIDI instrument is selected, or when Live's scale mode is off.
- Pads map to ascending scale degrees starting at MIDI note 60 plus the Live root
  note. The bottom-left pad is the lowest note; the grid ascends to the right and
  then upward, continuing into the next octave.
- Pad pressure becomes MIDI velocity and releases send matching note-offs.
- The MIDI output must be routed back into Live through the OpenMachina loopback
  (see the README) and enabled as a track input. The bridge sends to the selected
  output port; it does not inject notes through the Remote Script.

## Routing to Ableton

`Maschine MK3 Ctrl MIDI` is a device port, not a software loopback. To feed
Ableton with this MIDI bridge, point the output at the Windows MIDI Services
loopback (`OpenMachina Keyboard (A)`) and enable `OpenMachina Keyboard (B)` as a
MIDI input in Live. The same pair carries the live surface's keyboard and MPE
notes. The primary Ableton integration path remains the Remote Script over
OSC/UDP, which does not need a virtual MIDI port.
