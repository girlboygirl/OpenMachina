# MK3 USB and HID protocol notes

## Transport split

- **Interface 4 / HID** — controls, buttons, encoders, pads, LEDs. Uses the
  Microsoft `HidUsb` driver; no driver replacement is needed. `hidapi` opens the
  vendor collection `UP:FF01_U:0000`.
- **Interface 5 / vendor bulk** — both 480x272 displays. Endpoint `0x04` OUT.
  On Windows this interface needs WinUSB. Leave MI_00 (audio), MI_04 (HID) and
  MI_06 (DFU) on their existing drivers.

The HID endpoint is reported as `0x83` by `ni-controllers-lib` and `0x84` by
`openmk3`. With `hidapi` the HID stack chooses the endpoint, so this difference
does not affect the lab. The report descriptor is the authority for report
lengths.

## HID report ids and lengths

From the device report descriptor (704 bytes) and the embedded mapping:

| Direction | Report | Payload | Total | Purpose |
|---|---|---|---|---|
| IN | `0x01` | 41 | 42 | 10 button bytes, 2x4-bit wheel values, 8x16-bit macro encoders, 3x16-bit touch data, 1x16-bit value, 3x16-bit analog knobs |
| IN | `0x02` | 63 | 64 | pad pressure delta tuples (index, validity/MSB nibble, LSB) |
| IN | `0x20` | 32 | 33 | additional input report (not yet decoded) |
| IN | `0x40` | 30 | 31 | additional input report (not yet decoded) |
| OUT | `0x80` | 62 | 63 | monochrome/indexed button and encoder LEDs |
| OUT | `0x81` | 41 | 42 | 25 touch-strip + 16 pad palette indices |
| OUT | `0xD0`... | varies | varies | other vendor functions, unused |

### Input `0x01` offsets

The mapping follows `ni-controllers-lib`:

- `1..10` — 80 button bits, including display buttons and encoder touches.
- `11` — two 4-bit values; the low nibble is the master wheel (0..15).
- `12..27` — eight 16-bit macro encoder values (`k1..k8`), logical range 0–999.
- `28..33` — three 16-bit touch-strip values (timestamp + two data values in the
  current map).
- `34..35` — one additional 16-bit touch value.
- `36..41` — three 16-bit analog knobs (mic gain, headphone, master volume).

The macro values are 16-bit, not the 10-bit values assumed by `openmk3`.

### Input `0x02` pad tuples

Each 3-byte tuple is:

```text
[pad index] [high nibble: validity/weird, low nibble: pressure MSB] [pressure LSB]
```

Pressure is `(low_nibble << 8) | lsb`. A zero index after the first tuple is the
end-of-packet sentinel. Up to 21 tuples fit in the 63-byte payload.

### Output `0x80`

62 bytes, addressed from 1. Monochrome slots use brightness `0..=63`; indexed
slots use a palette index. The named map currently contains transport/mode
buttons, group buttons, navigation buttons and display buttons. Unnamed gaps are
exercised by `mk3-lab leds --mode walk`.

### Output `0x81`

41 bytes: 25 touch-strip palette indices followed by 16 pad palette indices.
The palette has 72 entries in the current map: 18 hues (including off and
white) at four brightness levels each. The wire value is therefore a palette
index, not arbitrary RGB; colour matching should prioritise hue so desaturated
greens do not snap to the warm-yellow palette entries. The node implementation
uses a 42-byte packet including the report id; `hidapi`/Windows accepted a
42-byte write and reported 63 bytes written, so the lab logs the actual write
result.

## Display formats

Two public layouts exist:

1. **Legacy16** — 16-byte header, 4-byte command chunks, RGB565 big-endian pixel
   data, then `0x03` flush and `0x40` end commands. This is the format in the
   working `ni-controllers-lib` display test. **Confirmed on hardware: this is
   the layout the current MK3 firmware renders.**
2. **Padded32** — 32-byte header, 8-byte command chunks, used by `openmk3` and the
   cabl Mk3 notes. Not needed on this firmware, but retained as a diagnostic
   alternative.

Legacy16 full-frame transfers are 261,148 bytes per display and take roughly
50 ms on this machine. The reusable `mk3-display` crate compares 16x16 tiles
against the last sent frame and emits only the merged dirty rectangles. On the
current dashboard this averages about 3.6 bulk transfers per display frame at
10 fps, versus two full-frame transfers. Header fields:

- byte 0: `0x84`
- byte 2: display index (0 left, 1 right)
- byte 3: `0x60`
- header offsets 8/10/12/14 (Legacy16) or 16/18/20/22 (Padded32):
  x, y, width, height as big-endian 16-bit.

The blit command carries the number of pixel **pairs** as a 24-bit big-endian
value in bytes 1..4, after the opcode byte 0. Pixel data is RGB565 big-endian.

## Audio level tap

Because Ableton's MK3 ASIO driver takes exclusive control of the device, WASAPI
loopback cannot capture its output. The primary path is a Max for Live master
tap:

- `tools/m4l-tap/OpenMachina Tap.amxd` sits on Live's master.
- It passes stereo audio through `plugin~` / `plugout~`.
- It sends `/mk3/audio/peakL`, `/mk3/audio/peakR`, `/mk3/audio/rmsL` and
  `/mk3/audio/rmsR` over OSC/UDP to `127.0.0.1:57130` at about 29 Hz.
- `mk3-lab monitor` renders the values on both displays while Live keeps the
  MK3 ASIO driver.

## Unresolved items

- The exact semantics of the three 16-bit values at offsets 28..33 and the value
  at 34..35 (touch strip axes vs. pressure).
- Whether output `0x81` must be padded to 63 bytes on Windows.
- Dirty-rectangle display updates and a spectrum feed from the tap.
- Full hotplug recovery for the display connection (HID reconnection is
  verified).
