# Pressure response design

The MK3 pad reports are delta packets: a pad only appears in a report when its
pressure changes. The first sample above the press threshold is therefore not a
strike velocity, and using it directly makes every note-on quiet. The keyboard
pipeline captures the strike over a short window, latches the resulting
velocity, and then treats pressure as a separate expression channel.

This note records the sources behind the design and the meaning of the k1..k8
settings. Licence and attribution details are recorded in
[`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md); remove an entry there if
the matching implementation or this note is removed.

## References

- **LinnStrument firmware** (`rogerlinndesign/linnstrument-firmware`)
  - `ls_touchInfo.ino`: `calcVelocity()` computes note-on velocity from the
    slope of the first pressure samples, discards the divergent first sample,
    and applies sensitivity/curve tables. `refreshZ()` starts a touch with
    `sensorLoZ` and continues it down to the lower `sensorFeatherZ`, which is the
    onset/release hysteresis. The same routine estimates release velocity from
    the last two pressure drops when the touch crosses the release threshold.
  - `ls_handleTouches.ino`: `handleZExpression()` uses an adaptive slew rate:
    small pressure changes pass quickly, large changes are averaged more. Note
    on/off are bracketed by a pressure reset.
- **Sensel Morph API documentation**
  - Dynamic baselining removes unintended resting force over time and is on by
    default.
  - Contacts Min Force defines the minimum force for a contact; the visualizer
    shows the force image and contact deltas.
  - MPE controls expose a separate threshold, pressure message and 14-bit
    option, confirming that pressure is treated independently of strike force.
- **DrivenByMoss** (`git-moss/DrivenByMoss`)
  - Push 3 exposes pad curve parameters named threshold, drive, compand and
    range, rather than a single sensitivity value.
  - Push 3 MPE settings also include per-pad pitch bend, in-tune location and
    slide height, showing that pad curve tuning is expected to be user-facing.
- **MPE specification** (via `svgeesus/MPE-notes`, MPE 1.0 final notes)
  - Channel pressure must be set to zero immediately before Note On and Note
    Off.
  - After Note Off, per-note controls do not affect the release portion.
  - Lift (note-off velocity) and strike (note-on velocity) are both expression
    dimensions.
- **MIDI community MPE guide** (`midi.community/docs/mpe`)
  - Shows the canonical per-note message order and a note-off velocity example.
  - Confirms Channel Pressure as the default pressure message.

## Pipeline

1. **Onset.** A sample above `ONSET_THRESHOLD` (256 raw units) starts a capture.
   The pad is not sounded yet.
2. **Velocity capture.** Samples are collected for `velocity_window_ms`
   (default 5 ms). The peak is mapped through the response curve to 1..127 and
   latched. The note-on is sent after the window.
3. **Onset fade.** Expression is multiplied by a smoothstep gain that rises from
   0 to 1 over `onset_fade_ms` (default 10 ms). This avoids both the strike spike
   and the hard zero-then-jump of the earlier mask.
4. **Expression.** Effective pressure is `raw - onset` (the onset already
   includes the baseline). The result is shaped by the gamma **curve** and then
   by the **S-curve**, ignored below the dead zone, and smoothed with a time
   constant derived from `smoothing` (50–200, default 150). Sends are limited to
   one message per 10 ms per note.
5. **Hysteresis.** A note releases when pressure falls below
   `onset * (100 - hysteresis) / 100`, not at the onset threshold. This stops
   chatter at the trip point.
6. **Release velocity.** Note-off velocity is always measured from the last two
   pressure drops, then scaled by `release_tune`. MPE note-off is preceded by
   Channel Pressure 0.
7. **Baseline.** While no pad is active, samples below the onset threshold move
   the baseline slowly toward the resting force. The baseline is subtracted from
   onset, velocity and expression.

The response curve is a composition:

```text
gamma  = 2 ** (curve / 100)
base   = normalized ** (1 / gamma)
smooth = base² * (3 - 2·base)
shaped = base + (s_curve / 100) * (smooth - base)
```

With `curve = 34` the base is slightly more sensitive at light pressure. A
positive `s_curve` adds contrast around the middle of the range, a negative one
lifts the middle.

## Adaptive attack slew

The fixed smoothing is complemented by an attack-only adaptive stage. It begins
at note-on and fades out over `adaptation_time_ms`; after that it is disabled
entirely. It never affects release.

- A sliding window (`analysis_window_ms`) keeps the recent raw pressures.
- `magnitude` is the current pressure above the onset floor, normalised.
- `delta` is max-minus-min pressure inside the window, normalised.
- `energy = pressure_sensitivity% × (0.3·magnitude + 0.7·delta)`.
- `fade = 1 − smoothstep(elapsed / adaptation_time)`.
- `adaptive_tau = (slew_amount% × 250 ms) × energy × fade`.

The adaptive tau is added to the fixed smoothing time constant. A hard strike
has a large delta and magnitude, so it receives strong smoothing; a gradual
pressure movement has a small window delta, so it stays responsive. The fade
reaches zero at the end of the adaptation period, returning the body of the note
to the normal fixed smoothing.

## Settings menu

In keyboard mode, press the MK3 **Settings** button to open the pressure menu.
The keyboard display switches to a settings screen and the eight macro encoders
edit the marked values. Press Settings again, or leave keyboard mode, to close
it; the encoders then return to the current page.

The menu shows the **Default** profile, which is the tuned starting point.

| Encoder | Setting | Range | Default | Purpose |
|---|---|---|---|---|
| k8 | Slew amount | 0..100 | 60 | Maximum extra attack smoothing. |
| k7 | Adaptation time | 0..1000 ms | 250 | How long the adaptive stage fades out. |
| k6 | Pressure sensitivity | 0..100 | 60 | How strongly magnitude and deltas drive the slew. |
| k5 | Analysis window | 10..500 ms | 80 | Sliding window for recent pressure deltas. |
| k4 | S-curve | -100..100 | -100 | Contrast around the middle, composed on top of the base curve. |
| k3 | Hysteresis | 0..80 % | 80 | Release threshold below onset. |
| k2 | Smoothing | 50..200 % | 150 | Fixed slew/time constant outside the adaptive window. |
| k1 | Release tune | -100..100 | +100 | Scales the measured note-off velocity. |

These are shell-only because they are set once and then played:

| Setting | Range | Default | Purpose |
|---|---|---|---|
| Curve | -100..100 | +34 | Base gamma for velocity and pressure. |
| Onset fade | 0..120 ms | 10 | Smooth fade-in of expression after note-on. |
| Velocity window | 5..40 ms | 5 | Capture time before note-on. Shorter is snappier. |
| Baseline | 0..100 % | 20 | Idle drift tracking. 0 disables it. |
| Dead zone | 0..200 | 15 | Raw change ignored while held. |

The shell exposes all values under **Live Pages → Keyboard → Pressure
response**, with a **Reset to default** action for this profile. They are stored
in `live.json` under `keyboard.pressure`.

The same card shows a live response diagram: the configured curve, the current
raw pad pressure, the resulting MPE value and a smoothed ghost trail. A compact
version appears on the Dashboard. The diagram redraws at 30 fps while a pad is
moving and keeps animating for two seconds after the last movement.

## Edge cases

- **Fast tap.** If the pad drops below the release threshold before the velocity
  window ends, the captured peak is used and the note-on is immediately followed
  by a note-off. Fast taps are not dropped.
- **Mode change.** Changing layout, root, MPE state or leaving keyboard mode
  cancels pending captures and releases held notes.
- **Voice stealing.** A delayed note-on is allocated when it is sent. The 16th
  held pad steals the oldest voice and sends Pressure 0 before its Note Off.
- **Connection loss.** The controller clears held notes and captures; note-offs
  cannot be delivered after the port disappears.
- **Pressure below the floor.** Expression is zero; it cannot go negative.
- **Steady hold.** Smoothing converges in `tick`, so the last pressure value is
  reached even if the sensor stops sending deltas.
- **Adaptive expiry.** Once `adaptation_time_ms` has passed, the adaptive tau is
  exactly zero; only the fixed smoothing remains.
- **Release unaffected.** The adaptive stage only shapes pressure messages.
  Note-off velocity still comes from the raw last two pressure drops.
- **MPE off.** Velocity capture, hysteresis and release velocity still apply;
  Channel Pressure is not sent. The Settings menu remains available in keyboard
  mode.

## Tuning advice

- If soft playing is too quiet, raise **Curve** or add a little positive
  **S-curve**; both are shell settings.
- If fast notes feel late, lower **Velocity window** (5–8 ms is the responsive
  range).
- If the strike still jumps pressure, raise **Slew amount** or **Pressure
  sensitivity**, or shorten **Analysis window** so only the newest movement is
  smoothed. **Onset fade** and **Smoothing** are the fallback shell settings.
- If the attack feels sluggish after a hard strike, lower **Adaptation time** or
  **Slew amount**.
- If notes stick or chatter at release, raise **Hysteresis**.
- If resting fingers trigger expression, raise **Baseline**.
- If note-off velocity feels wrong, adjust **Release tune**; many synths ignore
  it entirely.

