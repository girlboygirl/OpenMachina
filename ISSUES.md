# OpenMachina issue audit — first-party comments

Date: 2026-12-08

## Scope and method

This audit covers the first-party source tree, excluding dependencies and
build output: `target/`, `node_modules/`, `dist/`, `.git/`, `.venv/`,
`site-packages/` and generated palette files. It covers Rust, TypeScript/TSX,
Python, PowerShell, JavaScript and CSS: 80 files and 449 comment lines.

I extracted every comment line, read the surrounding code, and checked claims
against the implementation. The findings below are problems where a comment,
doc comment or adjacent comment-like note admits or hides an incomplete,
fragile or misleading implementation. Code-level findings are included only
where the audit exposed a concrete defect behind a comment.

Every extracted comment was reviewed. Comments not listed below are normal API
documentation, generated-file notices, protocol facts, or deliberate trade-offs
(summarised under “Reviewed and accepted”).

Impact scale:

- **High** — wrong behaviour, lost data, stuck notes, broken recovery, or an
  entire input path missing.
- **Medium** — degraded reliability/UX, silent failure, or a maintainability
  trap likely to cause regressions.
- **Low** — documentation drift, cosmetic issue, or a rare diagnostic path.

Complexity scale:

- **Low** — comment/constant/single-function change, testable locally.
- **Medium** — multi-file or threading/protocol change, needs hardware or Live
  validation.
- **High** — reverse engineering, a new subsystem, or a product decision.

## Summary

| ID | Issue | Evidence | Impact | Complexity |
|---|---|---|---|---|
| ISS-01 | Live display recovery is missing; README describes the monitor | `README.md:32-35`, `tools/mk3-lab/src/monitor.rs:115-128`, `mk3-live/src/engine.rs:301-311,493-499` | High | Medium |
| ISS-02 | README validation status contradicts itself | `README.md:6-9,14,18` | Medium | Low |
| ISS-03 | Keyboard module docs describe removed behaviour | `mk3-midi/src/keyboard.rs:11-19,587` | Medium | Low |
| ISS-04 | Padded32 described as an undecided experiment | `mk3-protocol/src/display.rs:5-12` | Low | Low |
| ISS-05 | Mapping called a pre-validation starting point | `mk3-protocol/src/config.rs:3-6` | Low | Low |
| ISS-06 | “Not yet implemented” list is partly stale | `docs/ableton-remote.md:132-138` | Low | Low |
| ISS-07 | HID reports `0x20`/`0x40` silently ignored | `mk3-hardware/src/hid.rs:181-183` | High | High |
| ISS-08 | Scene button always launches scene 0 | `mk3-live/src/engine.rs:742-743` | High | Low |
| ISS-09 | Keyboard MIDI loss can leave stuck notes | `mk3-live/src/keyboard.rs:374-386,633-639` | High | Medium |
| ISS-10 | Live mapping and context pages are code-defined | `docs/ableton-remote.md:135-138` | Medium | High |
| ISS-11 | System audio metering is peak-only | `mk3-audio/src/system.rs:3-6`, `Audio.tsx:229-232` | Medium | High |
| ISS-12 | Remote state/command polling is tempo-dependent | `OpenMachina.py:169,357`, `app/ableton-remote/README.md:68` | Medium | Medium |
| ISS-13 | Remote script truncates and swallows errors | `OpenMachina.py:45,226,248-256,341-354,498-540` | Medium | Low/Medium |
| ISS-14 | Keyboard prefs save errors ignored; write per encoder step | `live_service.rs:99`, `mk3-live/src/keyboard.rs:335,513-517` | Medium | Low |
| ISS-15 | LEDs stay off after one write error | `mk3-live/src/engine.rs:298,501-512` | Medium | Low |
| ISS-16 | Display writes can block the live loop for 5 s | `mk3-hardware/src/display.rs:61-64` | High | Medium |
| ISS-17 | Window minimize uses a fixed 400 ms sleep | `app/desktop/src-tauri/src/lib.rs:30-36` | Low | Low |
| ISS-18 | Bootstrap/cleanup errors are silently discarded | `commands.rs:78`, `midi_service.rs:154-405`, `hid.rs:185-190` | Low | Low |
| ISS-19 | OSC parsers silently truncate; audio accepts untagged floats | `mk3-ableton/src/osc.rs:68-101`, `mk3-audio/src/osc.rs:60-73` | Medium | Low |
| ISS-20 | Adaptive analysis buffer is capped at 48 samples | `mk3-midi/src/keyboard.rs:45,250-272` | Medium | Medium |
| ISS-21 | Velocity capture uses peak rather than slope | `mk3-midi/src/keyboard.rs:11-12,794-803` | Medium | Medium |
| ISS-22 | “0..=63-ish” palette contract has no validation | `mk3-protocol/src/hid_out.rs:37-39` | Medium | Low |
| ISS-23 | Live loop polls every 5 ms instead of blocking on events | `mk3-live/src/engine.rs:531` | Low | Medium |
| ISS-24 | Diagnostic CLI uses a fixed 250 ms sleep | `tools/mk3-lab/src/ableton.rs:117-118` | Low | Low |
| ISS-25 | No TODO/FIXME convention; debt is hidden in prose | whole tree; examples above | Medium | Low |

The whole-repo pass added **ISS-26–ISS-37** and revised the priority order; see
“Whole-repo audit additions” at the end of this file.

### Do first

1. **ISS-01 / ISS-02 / ISS-03 / ISS-06** — make the docs truthful before more
   work builds on them.
2. **ISS-08** — stop the Scene button launching scene 0.
3. **ISS-09** — send All Notes Off on MIDI reconnect so a port hiccup cannot
   leave notes stuck.
4. **ISS-15 / ISS-14** — recover LED updates and stop silently losing the tuned
   pressure profile.
5. **ISS-16** — stop a display stall from freezing the whole live surface.

## Detailed findings

### ISS-01 — Live display recovery is missing; the README only describes the monitor

**Evidence**

- `README.md:32-35`: the `mk3-display` bullet ends with “...and reconnects the
  display handle if it disappears.”
- `tools/mk3-lab/src/monitor.rs:115-128`: the **lab monitor** does retry
  `Mk3Display::open()` every second and invalidates both canvases on reconnect.
- `mk3-live/src/engine.rs:301-311`: an initial `Mk3Display::open()` failure in
  the live surface sets `display = None` and continues.
- `mk3-live/src/engine.rs:493-499`: a live bulk-write failure sets
  `display = None`; there is no retry.
- `docs/ableton-remote.md:134`: “Display hotplug recovery inside the live
  command” is listed as not implemented.

**Problem**

The recovery described in the README exists only in the diagnostic monitor. The
user-facing live surface never reopens the display after an open failure or a
transfer error, so the screens stay dark until the live service restarts. The
README wording can easily be read as a general capability.

**Fix**

Port the monitor’s reconnect loop (1 s backoff, canvas invalidation) into the
live engine, and clarify in the README that the current reconnect is the monitor
path until the live path ships.

---

### ISS-02 — README validation status contradicts itself

**Evidence**

- `README.md:6-9`: “currently in the hardware-validation phase” and “full runtime
  validation still requires the hardware session”.
- `README.md:14`: “HID input parsing is implemented and waiting for
  physical-control validation.”
- `README.md:18`: “HID input, LED output and display output are all confirmed on
  hardware.”

**Problem**

The same document says the hardware work is both pending and confirmed. That
makes it impossible to tell which claims are evidence-backed.

**Fix**

Replace the intro/status list with a single verified/pending table, or remove
the stale lines.

---

### ISS-03 — Keyboard module docs describe removed behaviour

**Evidence**

`crates/mk3-midi/src/keyboard.rs:11-19`:

> “expression is masked for a few milliseconds after note-on so the strike peak
> does not jump the pressure to maximum”
>
> “note-off velocity can be fixed, copied from note-on, or measured from the
> pressure drop”

`crates/mk3-midi/src/keyboard.rs:587`:

> “Finalize due velocity captures and masked pressure...”

**Problem**

The implementation now uses a smooth onset fade plus an adaptive attack slew,
and note-off velocity is always measured (with a tune amount); the fixed/copied
modes were removed. The `tick` doc still says “masked pressure.” These comments
actively mislead anyone tuning or extending the pipeline.

**Fix**

Rewrite the module header and `tick` doc to describe the fade, adaptive slew and
measured release. This is documentation-only and low risk.

---

### ISS-04 — Padded32 described as an undecided experiment

**Evidence**

`crates/mk3-protocol/src/display.rs:5-12` says Legacy16 is “the first format the
hardware lab tries” and Padded32 is “kept as a second experiment”, then “the
hardware lab will determine which firmware accepts which layout.”

**Problem**

`README.md:16` states Legacy16 is verified on both displays. Padded32 is now a
lab/diagnostic alternative, not an open question. The comment makes the
production format look undecided.

**Fix**

State that Legacy16 is the production format and Padded32 is a diagnostic
format; or remove Padded32 if no longer useful.

---

### ISS-05 — Mapping called a pre-validation starting point

**Evidence**

`crates/mk3-protocol/src/config.rs:3-6`: “...used as the starting point for
hardware validation.”

**Problem**

The embedded map is the production map used by the live surface, the lab and the
MIDI bridge. Calling it a starting point makes the source look unverified and
hides where validation actually exists.

**Fix**

Describe it as the production mapping, with a separate validation note.

---

### ISS-06 — “Not yet implemented” list is partly stale

**Evidence**

`docs/ableton-remote.md:132-138` lists:

- Display hotplug recovery — real gap (ISS-01).
- Mapping profiles for the live control surface — real gap (ISS-10).
- Configurable fonts and page layouts in the desktop shell — **already
  implemented** in Settings and Live Pages.
- Context-sensitive parameter pages — real gap (ISS-10).

**Problem**

Completed work is still presented as missing, which undermines the list’s
credibility and makes planning harder.

**Fix**

Update the list, link each item to an issue ID, and remove the implemented
entries.

---

### ISS-07 — HID reports `0x20`/`0x40` silently ignored

**Evidence**

`crates/mk3-hardware/src/hid.rs:181-183`:

```rust
Err(mk3_protocol::ProtoError::UnknownReport(0x20 | 0x40)) => {
    // Additional input reports are not decoded yet.
}
```

**Problem**

These reports are dropped without logging or counting. They may contain
additional controls, touch data or device state. We cannot know whether the
surface is missing input, because the code does not even report that they
arrived.

**Fix**

Capture and log the raw reports in `mk3-lab`, then decode or explicitly classify
them. At minimum, add counters/status so an unexpected report is visible.

---

### ISS-08 — Scene button always launches scene 0

**Evidence**

`crates/mk3-live/src/engine.rs:742-743`:

```rust
} else if name == "scene" {
    bridge.send(AbletonCommand::LaunchScene { scene: 0 })?;
}
```

**Problem**

The Scene button is hard-wired to the first scene. It cannot launch the selected,
next, or any other scene. This is a real functional shortcut, not a comment, but
it is the kind of “good enough” implementation this audit is looking for.

**Fix**

Track a scene cursor or the selected scene in `AbletonState`/the Remote Script,
and launch that. Until then, make the button cycle scenes and document the
behaviour.

---

### ISS-09 — Keyboard MIDI loss can leave stuck notes

**Evidence**

`crates/mk3-live/src/keyboard.rs:374-386`: on a send error the controller clears
the output, sets `active = false`, resets the keyboard state, and records an
error.

`crates/mk3-live/src/keyboard.rs:633-639` (`reset`):

> “Forget every held note without producing messages. Used when the MIDI
> connection is lost and the note-offs can no longer be delivered.”

**Problem**

Reset clears local state but cannot send note-offs. On re-entry, `connect()`
opens a new connection without sending All Notes Off or Sustain Off, so the
synth can retain notes from the failed session.

**Fix**

On every successful `connect()`, send All Sound Off/All Notes Off on all
channels before playing. Keep the reset, and log the recovery.

---

### ISS-10 — Live mapping and context pages are code-defined

**Evidence**

`docs/ableton-remote.md:135-138` lists mapping profiles for the live control
surface and context-sensitive parameter pages as not implemented.

**Problem**

The MIDI bridge has editable profiles, but the live surface mapping is hard-coded
in `handle_input`/`handle_encoder`. Device pages show a generic eight-parameter
strip. This limits the product relative to the stated goals.

**Fix**

Product decision. A first step is a read-only map of the live controls plus a
config file for button/encoder assignments; context pages need a device
capability model.

---

### ISS-11 — System audio metering is peak-only

**Evidence**

`crates/mk3-audio/src/system.rs:3-6` explains that it uses
`IAudioMeterInformation`, not a WASAPI loopback stream, so it works while ASIO
owns the MK3.

`app/desktop/src/pages/Audio.tsx:229-232` labels deeper system-audio metering
(True RMS, LUFS, spectra, per-application levels) as a “Stretch goal”.

**Problem**

This is an explicit feature gap, not a bug. The code comment is honest; the
question is whether the product accepts it long-term.

**Fix**

Evaluate WASAPI loopback/capture while ASIO holds the device. If that is
infeasible, keep the stretch-goal label and close the item explicitly.

---

### ISS-12 — Remote state/command polling is tempo-dependent

**Evidence**

`app/ableton-remote/OpenMachina/OpenMachina.py:169,357`:
`self.schedule_message(1, self._poll)`.

`app/ableton-remote/README.md:68`: “The initial implementation polls every
scheduled tick (about 1/16 note).”

**Problem**

The state/command poll is scheduled in musical time. At low tempo it can exceed
the 100 ms `STATE_INTERVAL`, delaying selection/device feedback and queued
commands. “Initial implementation” signals it was a temporary choice.

**Fix**

Use a fixed millisecond cadence or Live listeners for selection/device changes.
If `schedule_message` must stay musical, measure worst-case latency and add an
independent timer thread for state publishing.

---

### ISS-13 — Remote script truncates and swallows errors

**Evidence**

- `OpenMachina.py:45`: `MAX_METER_TRACKS = 32`.
- `OpenMachina.py:226`: meter tracks sliced to 32.
- `OpenMachina.py:498`: state tracks sliced to 32.
- `OpenMachina.py:504`: devices sliced to 16.
- `OpenMachina.py:512`: sends sliced to 8.
- `OpenMachina.py:515`: clips sliced to 16.
- `OpenMachina.py:540`: parameters sliced to 16.
- Broad `except Exception` blocks at `:52`, `:66`, `:248-256`, `:285-298`,
  `:341-354`.

**Problem**

Truncation is silent: the shell cannot tell that a set has more tracks, devices
or parameters. Meter listeners and callbacks can fail without a visible reason.
This is a support/debugging trap.

**Fix**

Add counts and a `truncated` flag to the state JSON; log caught exceptions with
context/traceback; narrow the broad handlers where possible. Raising the limits
is a separate product decision.

---

### ISS-14 — Keyboard prefs save errors ignored; write per encoder step

**Evidence**

- `app/desktop/src-tauri/src/live_service.rs:99`:
  `let _ = crate::config::save_json(&live_path, &config);`
- `crates/mk3-live/src/keyboard.rs:335`: `self.persist()` in `adjust_setting`.
- `crates/mk3-live/src/keyboard.rs:513-517`: `persist` calls a sink with no
  result.

**Problem**

A failed write silently loses the tuned profile. Because `adjust_setting` runs
per encoder event, spinning a knob writes the full `live.json` at input rate,
which is unnecessary I/O and can interleave badly with crashes.

**Fix**

Debounce writes (for example 250 ms after the last change), make the sink return
a result, and surface/log failures. Persist once on menu close as well.

---

### ISS-15 — LEDs stay off after one write error

**Evidence**

`crates/mk3-live/src/engine.rs:298` initializes `let mut leds_ok = true;` and
`:501-512` sets it to `false` on the first `update_leds` error. There is no
retry or recovery.

**Problem**

A transient HID write error disables all LED feedback for the rest of the
session, even if the device recovers. The comment “Do not leave ... LEDs stuck
on” only covers shutdown, not recovery.

**Fix**

Retry on a backoff and set `leds_ok = true` after a successful write. Keep the
error visible in status while retrying.

---

### ISS-16 — Display writes can block the live loop for 5 s

**Evidence**

`crates/mk3-hardware/src/display.rs:61-64`:

```rust
self.handle
    .write_bulk(EP_DISPLAY_OUT, frame, Duration::from_secs(5))
```

**Problem**

The live engine calls this synchronously in its 5 ms loop. A hung display
transfer blocks HID input, keyboard notes, meters and status for up to five
seconds. The fixed 5 s timeout is a blunt instrument.

**Fix**

Move display writes to a dedicated worker with a short timeout and frame
dropping; keep the engine loop responsive. At minimum, lower the timeout.

---

### ISS-17 — Window minimize uses a fixed 400 ms sleep

**Evidence**

`app/desktop/src-tauri/src/lib.rs:30-36`:

```rust
// The window is shown after setup; minimize once the runtime has
// made it visible so the initial show does not override this.
std::thread::spawn(move || {
    std::thread::sleep(std::time::Duration::from_millis(400));
    let _ = window.minimize();
});
```

**Problem**

This is a timing workaround. On a slow machine the window may not be visible
within 400 ms, so “start minimized” fails silently; on a fast machine it relies
on an arbitrary delay.

**Fix**

Minimize from the window’s page-load/ready event, or retry until `is_visible`
and `minimize` succeed.

---

### ISS-18 — Bootstrap/cleanup errors are silently discarded

**Evidence**

- `app/desktop/src-tauri/src/commands.rs:78`:
  `let midi_ports = hardware::midi_ports().unwrap_or_default();`
- `app/desktop/src-tauri/src/midi_service.rs:154,278,349,367,368,405`:
  `let _ =` around LED/MIDI cleanup and event emission.
- `app/desktop/src-tauri/src/live_service.rs:201`: `let _ = app.emit(...)`.
- `crates/mk3-live/src/engine.rs:542`: `let _ = update_leds(...)`.
- `crates/mk3-hardware/src/hid.rs:185,190`: ignored event-send failures.

**Problem**

Individually these are best-effort cleanup, but together they make failures
invisible: the UI can show “no MIDI ports” when enumeration actually failed, and
cleanup failures are never reported.

**Fix**

Keep best-effort semantics where appropriate, but record the last error and
surface it in status. For bootstrap, distinguish “no ports” from “enumeration
failed”.

---

### ISS-19 — OSC parsers silently truncate; audio accepts untagged floats

**Evidence**

`crates/mk3-ableton/src/osc.rs:68-101`: unknown or short tags `break` out of the
loop; `parse` still returns `Some(OscMessage { ..., values })` with a partial
argument list.

`crates/mk3-audio/src/osc.rs:59-73`:

```rust
} else {
    // Be permissive: some senders omit the type tag for single floats.
    while offset + 4 <= packet.len() {
        let value = f32::from_be_bytes(...);
        ...
    }
}
```

**Problem**

Malformed or unsupported packets are accepted as valid partial messages, and
the untagged path can misinterpret arbitrary 4-byte chunks as floats. This
makes protocol bugs look like data bugs.

**Fix**

Require a type tag (or explicitly support the legacy untagged form only for a
known address); return `None`/`Err` when a tag is unsupported or arguments are
short; add malformed-packet tests.

---

### ISS-20 — Adaptive analysis buffer is capped at 48 samples

**Evidence**

`crates/mk3-midi/src/keyboard.rs:45`: `const ANALYSIS_POINTS: usize = 48;`

`crates/mk3-midi/src/keyboard.rs:250-272`: `analysis_span` scans only the stored
samples; older samples are dropped from the front when the array fills.

`analysis_window_ms` accepts 10..500 ms.

**Problem**

At high pressure-event rates the 48-sample buffer covers less than the
configured window, so the adaptive slew analyses a shorter time span than the
setting promises. The comment “Pressure samples kept for the adaptive attack
analysis window” does not disclose the cap.

**Fix**

Size the buffer from `analysis_window_ms` and the observed rate, or maintain a
time-decayed min/max so the full window is represented without unbounded memory.

---

### ISS-21 — Velocity capture uses peak rather than slope

**Evidence**

`crates/mk3-midi/src/keyboard.rs:11-12` says velocity is “captured over a short
window”, but `capture_velocity` (`:794-803`) uses `capture.peak`.

LinnStrument's published approach uses a linear-regression slope over the first
samples, because the peak is sensitive to hold pressure and timing.

**Problem**

Peak capture is a deliberate simplification, not a bug, but it makes velocity
less consistent for different strike styles and depends on the window length.
This is the kind of “good enough” choice worth tracking.

**Fix**

Fit a least-squares slope over the capture samples, fall back to peak for noisy
sparse reports, and A/B on hardware. Keep the existing curve/sensitivity.

---

### ISS-22 — “0..=63-ish” palette contract has no validation

**Evidence**

`crates/mk3-protocol/src/hid_out.rs:37-39`: “both use the 0..=63-ish range
expected by the device.”

**Problem**

Indexed LEDs use palette indices 0..=71 (18 hues × 4 brightness), while mono
LEDs use 0..=63. The vague comment hides the distinction, and
`set_named_button_led` does not validate the value against the slot kind or the
palette length.

**Fix**

Validate mono values to 0..=63 and indexed values to 0..`palette_len`; return a
`ProtoError` for out-of-range values and update the comment.

---

### ISS-23 — Live loop polls every 5 ms instead of blocking on events

**Evidence**

`crates/mk3-live/src/engine.rs:531`: `std::thread::sleep(Duration::from_millis(5));`

**Problem**

The loop wakes 200 times per second even when nothing is happening. It is not a
bug, but it costs power and adds up to 5 ms latency to input and keyboard
captures. The design is a poll loop rather than an event/timer loop.

**Fix**

Block on `reader.events.recv_timeout` until the next deadline (render, flush,
status, keyboard tick), or use a timer wheel. This is a medium-risk refactor.

---

### ISS-24 — Diagnostic CLI uses a fixed 250 ms sleep

**Evidence**

`tools/mk3-lab/src/ableton.rs:117-118`: “Give Live a moment to process and send
the next state packet.” followed by `sleep(250 ms)`.

**Problem**

The diagnostic command can be flaky on a slow set and wastes time on a fast one.

**Fix**

Poll for the expected state with a timeout instead of a fixed sleep.

---

### ISS-25 — No TODO/FIXME convention; debt is hidden in prose

**Evidence**

No `TODO`, `FIXME`, `HACK`, `XXX` or `WIP` markers exist in first-party source.
Incomplete work is described in prose: “not decoded yet” (`hid.rs:182`), “kept
as a second experiment” (`display.rs:9`), “not yet implemented”
(`docs/ableton-remote.md:132`), “Stretch goal” (`Audio.tsx:230`), “initial
implementation” (`app/ableton-remote/README.md:68`).

**Problem**

The debt is not machine-trackable. A comment like “not decoded yet” survives
forever because nothing turns red.

**Fix**

Adopt `TODO(owner):` or `TODO(ISS-xx):` comments and/or add a CI check that
fails on new bare `TODO`/`FIXME` without an issue ID. Keep ISSUES.md as the
single backlog.

## Action plan

The plan is ordered by fix complexity. Within a tier, higher impact comes first.

### Tier 1 — Low complexity (hours each)

| Order | ID | Fix | Impact | Verification |
|---|---|---|---|---|
| 1 | ISS-08 | Launch the selected/next scene instead of scene 0 | High | Hardware: Scene button and Live scene selection |
| 2 | ISS-15 | Retry LED writes and recover `leds_ok` | Medium | Hardware: unplug/replug HID or force a write error |
| 3 | ISS-14 | Debounce prefs writes; make the sink return a result and log failures | Medium | Toggle settings rapidly; inspect live.json and logs |
| 4 | ISS-13 | Add counts/`truncated` to state; log exception context | Medium | Large set; inject a meter failure |
| 5 | ISS-03 | Rewrite keyboard module/tick comments to match fade/adaptive/measured behaviour | Medium | Read-through + docs review |
| 6 | ISS-02 | Reconcile README validation claims | Medium | Read-through |
| 7 | ISS-06 | Remove implemented items from the “Not yet implemented” list | Low | Read-through |
| 8 | ISS-22 | Validate LED values per slot kind; fix the comment | Medium | Unit tests for mono/indexed bounds |
| 9 | ISS-04 | Mark Legacy16 production and Padded32 diagnostic (or remove) | Low | Read-through |
| 10 | ISS-05 | Describe the mapping as production | Low | Read-through |
| 11 | ISS-17 | Minimize on page-load/ready with retry | Low | Startup on a slow machine |
| 12 | ISS-18 | Surface bootstrap/cleanup errors instead of dropping them | Low | Enumeration failure test |
| 13 | ISS-19 | Reject unsupported/short OSC tags; require type tags (or whitelist legacy) | Medium | Malformed-packet tests |
| 14 | ISS-24 | Replace the 250 ms sleep with a poll-with-timeout | Low | Run `mk3-lab ableton --status` repeatedly |
| 15 | ISS-25 | Add TODO/issue-ID convention and CI guard | Medium | CI |

### Tier 2 — Medium complexity (half-day to a few days)

| Order | ID | Fix | Impact | Verification |
|---|---|---|---|---|
| 1 | ISS-01 | Port the monitor’s display reconnect (1 s backoff, canvas invalidation) into the live engine | High | Unplug/replug MI_05 during a live run |
| 2 | ISS-09 | Send All Notes Off/All Sound Off on MIDI reconnect | High | Kill/reopen the loopback mid-note |
| 3 | ISS-16 | Move display writes to a worker/short timeout with frame dropping | High | Stalled display write; verify HID/Live stay responsive |
| 4 | ISS-12 | Fixed-rate state publishing or Live listeners | Medium | Low-tempo set; measure state latency |
| 5 | ISS-20 | Size the analysis buffer from window/rate or use a time-decayed span | Medium | High-rate pressure stream; compare configured vs actual window |
| 6 | ISS-21 | Add slope-based velocity capture with peak fallback | Medium | Hardware A/B; regression tests |
| 7 | ISS-23 | Block on events/timers instead of a 5 ms sleep | Low | CPU/power measurement; input latency |
| 8 | ISS-13 | Raise limits or expose them as configuration | Medium | Large set; UI representation |

### Tier 3 — High complexity (multi-day or product decision)

| Order | ID | Fix | Impact | Verification |
|---|---|---|---|---|
| 1 | ISS-07 | Capture and decode HID `0x20`/`0x40` reports | High | Raw captures, parser tests, hardware |
| 2 | ISS-10 | Configurable live mapping and context-sensitive pages | Medium | Product review + hardware |
| 3 | ISS-11 | Evaluate WASAPI capture while ASIO is active | Medium | Feasibility spike; if infeasible, close the item |

### Recommended sequence

1. **Truth pass:** ISS-01, ISS-02, ISS-03, ISS-04, ISS-05, ISS-06. Do not leave
   comments/docs claiming behaviour that does not exist.
2. **Low-risk reliability:** ISS-08, ISS-15, ISS-14, ISS-22, ISS-17, ISS-18.
3. **Performance and stuck-note reliability:** ISS-09, ISS-16.
4. **Protocol and analysis quality:** ISS-19, ISS-20, ISS-21.
5. **Remote script:** ISS-12, ISS-13.
6. **Product gaps:** ISS-07, ISS-10, ISS-11.

## Reviewed and accepted (not issues)

These comments were examined and are deliberate, environmental or already
documented as product limits:

- `mk3-display/src/lib.rs:3-6` — dirty-rectangle merging is a deliberate
  bandwidth optimisation for the 480×272 screens. It is tested and measured.
- `mk3-live/src/engine.rs:536` — resetting LEDs on shutdown is intentional.
- `mk3-live/src/engine.rs:600-603` — “MIDI failures are reported but never stop
  the surface” is a deliberate resilience policy. The missing reconnect
  all-notes-off is tracked as ISS-09.
- `mk3-live/src/keyboard.rs:5-6` — refusing keyboard mode when the loopback is
  missing is intentional and better than silent note loss.
- `mk3-midi/src/keyboard.rs:613-614` — requiring a release before a pad can
  retrigger is deliberate hysteresis.
- `mk3-audio/src/system.rs:3-6` — peak-only endpoint metering is the only path
  that coexists with ASIO; tracked as ISS-11.
- `tools/mk3-lab/src/display.rs:3-4` — WinUSB/Zadig is an explicit prerequisite
  for the lab display path, not a code defect.
- `tools/audio-probe/*` — exploratory probes; excluded from production
  requirements.
- `scripts/windows-baseline.ps1` — `-ErrorAction SilentlyContinue` is acceptable
  for a best-effort diagnostic script.
- `setup-midi-loopback.ps1` — elevation is required by the Windows MIDI Services
  configuration; documented in the README.
- `OpenMachina.py` — loopback-only sockets and dependency-free design are
  intentional; the issues are polling and silent truncation (ISS-12/ISS-13).

## Audit coverage

- First-party files with comments: 80.
- Comment lines extracted and reviewed: 449.
- Dependencies and generated output excluded: `target/`, `node_modules/`,
  `dist/`, `.git/`, `.venv/`, `site-packages/`, generated palette files.
- No `TODO`/`FIXME`/`HACK` markers were present; prose admissions were used
  instead, which is itself tracked as ISS-25.
- `ProjectPlan.md` and the decision records are planning documents; they were
  read for context but are not counted as source comments.

## Whole-repo audit additions (2026-12-08)

The first pass read comments. This pass read the entry points, services,
threading, config writes, UI subscriptions, build config and tests.

Assumed load: **one person, one MK3, one Ableton Live instance and one app
process**, with four background threads (HID reader, Ableton OSC, audio tap,
live surface) running for hours. Not a multi-user server; the risks are races
with the device, data loss and long-session reliability.

### New findings

| ID | Issue | Evidence | Impact | Complexity |
|---|---|---|---|---|
| ISS-26 | Config writes are not atomic | `app/desktop/src-tauri/src/config.rs:190-195`, `crates/mk3-config/src/lib.rs:93-102`, `live_service.rs:99` | High | Low |
| ISS-27 | A corrupt config panics the app at startup | `app/desktop/src-tauri/src/lib.rs:21-23`, `state.rs:34-51`, `config.rs:163-175` | High | Low |
| ISS-28 | Ableton receive loop blocks commands and allocates 256 KB per packet | `ableton_service.rs:90-114`, `mk3-ableton/src/lib.rs:388-404` | Medium | Low |
| ISS-29 | Hardware test commands bypass the MK3 lock | `hardware.rs:81-122`, `mk3-live/src/engine.rs:294` | Medium | Low |
| ISS-30 | Remote meter/control threads die on socket errors | `OpenMachina.py:210-223,313-329` | Medium | Low |
| ISS-31 | React event subscriptions can leak on fast unmount | `app/desktop/src/App.tsx:184-214` | Low | Low |
| ISS-32 | No CI, no frontend tests, no remote-script tests | no `.github/`, `package.json` scripts, `OpenMachina.py` | Medium | Low |
| ISS-33 | Tauri CSP is disabled | `app/desktop/src-tauri/tauri.conf.json:25-27` | Medium | Low |
| ISS-34 | Volume fader table duplicated in Rust and TS; TS untested | `mk3-live/src/engine.rs:60-70`, `app/desktop/src/volume.ts:3-11` | Medium | Low |
| ISS-35 | Pressure defaults duplicated in Rust and TS | `mk3-midi/src/keyboard.rs:119-131`, `LivePages.tsx:24-38`, `api.ts:69-79` | Medium | Low |
| ISS-36 | Three near-copy OSC parsers | `mk3-ableton/src/osc.rs`, `mk3-audio/src/osc.rs`, `tools/mk3-lab/src/osc.rs` | Low | Medium |
| ISS-37 | Full Ableton state is cloned at meter rate | `ableton_service.rs:133-157`, `live_service.rs:41-48` | Low | Medium |

### Details

**ISS-26 — Non-atomic config writes**

`save_json` and `Profile::save` call `fs::write` on the destination. A crash,
power loss, or a concurrent write from the keyboard-prefs sink can leave a
truncated `settings.json`, `live.json` or profile. The next launch then hits
ISS-27.

Fix: write `path.tmp`, `sync_all`, rename over the target; keep one writer and
debounce. This also makes the concurrent UI/live-thread write safe. Low
complexity, high value.

**ISS-27 — Startup panic on bad config**

`AppState::new` propagates parse errors; `lib.rs` does
`unwrap_or_else(|error| panic!(...))`. A hand-edited or half-written JSON file
means the window never appears and the “Retry” screen cannot help.

Fix: quarantine the bad file (rename to `.bad`), load defaults and show a
non-fatal warning. Never panic on user data. Low complexity.

**ISS-28 — Ableton receive loop latency and allocation**

The service drains commands, then blocks in `recv_packet(150ms)`. If no packet
arrives, a play/stop/encoder command can wait 150 ms. Every received packet
allocates a new 256 KB buffer; at the 60 Hz meter rate that is about 15 MB/s of
allocation and zeroing.

Fix: keep a reusable 64 KB buffer on `AbletonClient` (UDP max is 65,507 bytes),
use a short or non-blocking receive, and drain commands after every packet.
Low complexity, measurable improvement.

**ISS-29 — Test commands bypass the MK3 lock**

`run_led_test` and `run_display_test` open HID/display handles without
`Mk3Lock`. The live surface holds that lock. Clicking “Light all” or “Amber” on
the Status page during a live run creates competing writers; the test result is
overwritten or the display claim fails.

Fix: acquire the lock in the test commands, or route them through the live
service; disable the buttons while the live surface is running. Low complexity.

**ISS-30 — Remote script threads die on socket errors**

`_send_meters` does `except OSError: break`, and `_listen` does the same. Both
threads are started once. If the desktop app is not running when Live starts,
the meter send can error and the meter thread stops for the session; the app
started later never receives meters until the script is reloaded.

Fix: log and continue, or recreate the socket with backoff, instead of breaking.
Low complexity.

**ISS-31 — React subscription leak**

Each subscription effect does `subscribe(...).then((stop) => { unlisten = stop; })`.
If the component unmounts before the promise resolves, the cleanup already ran
and the listener is never removed. StrictMode/development and fast route changes
can leave duplicates, doubling updates.

Fix: use a `cancelled` flag; if cancelled when the promise resolves, call
`stop()` immediately. Low complexity.

**ISS-32 — No CI and no frontend/remote tests**

There is no `.github/` workflow, no `npm test`, no frontend test runner, and no
test for the Python Remote Script. The 121 Rust tests are good, but they do not
cover the UI volume math, the subscription wiring or Live’s command handling.

Fix: add a CI job for `cargo test`, `cargo clippy`, `npm run build`, and a few
focused tests: `volumeDb`, OSC parsing, remote command dispatch with mocks.
Low complexity, medium value.

**ISS-33 — CSP disabled**

`tauri.conf.json` has `"csp": null`. React escapes text today, so there is no
known XSS. But the webview can call commands that write config and drive the
hardware; one future `dangerouslySetInnerHTML` or compromised renderer would have
no second barrier.

Fix: set a restrictive CSP for the local bundle. Low complexity.

**ISS-34 — Volume table duplication and untested TS**

The 77-step fader table exists in `mk3-live/src/engine.rs` and
`app/desktop/src/volume.ts`, with separate interpolation code. The Rust side has
tests; the TypeScript side has none. Change one table and the MK3 display and
the shell labels disagree.

Fix: generate both from one JSON source (like the palette) or expose the table
once; add a TypeScript test. Low complexity.

**ISS-35 — Pressure defaults duplicated**

`PressureSettings::default()` is the source of truth, but `DEFAULT_PRESSURE` in
`LivePages.tsx` and `mockLive.pressure` in `api.ts` repeat the values. A backend
default change makes “Reset to default” and the demo use stale values.

Fix: include the default pressure settings in `bootstrap` or expose a command;
use it for reset. Low complexity.

**ISS-36 — Three OSC parsers**

`mk3-ableton`, `mk3-audio` and `mk3-lab` each have a near-copy parser with
different tag support and error behaviour. A protocol fix must be made three
times.

Fix: one small shared module with a strict parser; let callers select the
argument types they need. Medium complexity (dependency graph), but removes real
duplication.

**ISS-37 — Full state cloned at meter rate**

`ableton_service` bumps `state_seq` for every meter packet (60 Hz). The live
bridge sees a new sequence and clones the full `AbletonState` (tracks, clips,
devices, parameters) to update meters.

Fix: a separate meter sequence or a compact meter payload the live engine can
merge. Medium complexity; noticeable on large sets.

### Reformulations of existing issues

- **ISS-01** — add that `Canvas::updates()` marks pixels as sent before the
  transfer. Any future reconnect must call `invalidate()` or the first frame
  after reconnect will be incomplete.
- **ISS-14** — the ignored save error and the repeated write are one problem
  with ISS-26: make writes atomic, debounced and fallible.
- **ISS-16** — note that `LiveService::stop()` joins the live thread, so a
  display stall also delays settings saves and service restarts.
- **ISS-19** — add the shared-parser duplication (ISS-36) and the lack of
  malformed-packet tests.
- **ISS-23** — note that the 5 ms sleep also delays the keyboard tick and
  capture finalisation by up to 5 ms.
- **ISS-25** — CI (ISS-32) is the mechanism that makes a TODO/issue-ID policy
  enforceable.

### Revised order (impact + cost)

The complexity tiers above remain accurate. For day-to-day work, this order
gets the worst outcomes first:

1. ISS-26 — atomic config writes.
2. ISS-27 — do not panic on bad config.
3. ISS-08 — scene 0.
4. ISS-09 — All Notes Off on MIDI reconnect.
5. ISS-01 — live display reconnect.
6. ISS-16 — non-blocking display writes.
7. ISS-29 — test commands take the MK3 lock.
8. ISS-30 — remote script survives socket errors.
9. ISS-28 — reusable Ableton buffer and command drain.
10. ISS-15 — LED retry.
11. ISS-14 — debounced, fallible prefs save.
12. ISS-31 — subscription cleanup.
13. ISS-32 — CI and focused frontend/remote tests.
14. ISS-33 — CSP.
15. ISS-34 — single volume table.
16. ISS-35 — single pressure-defaults source.
17. ISS-36 — shared OSC parser.
18. ISS-37 — meter/state split.

### Not checked in the whole-repo pass

- UI pages were read for wiring, not line-by-line visual review.
- The Windows COM endpoint-meter implementation was read at the call sites, not
  audited for every COM edge case.
- The display and LED lab commands were not exercised on hardware during this
  pass.
- No large Live set, long soak or profiler run was performed. The latency and
  memory findings are code-path based, not measured on this machine.

## Fix log (2026-12-08)

Started at the top of the revised order. Status:

| ID | Status | What changed |
|---|---|---|
| ISS-02 | Fixed | Rephrased README validation sentence to remove contradiction. |
| ISS-03 | Fixed | Removed reference to specific device firms in keyboard docstring; kept generic pressure processing description. |
| ISS-04 | Fixed | Changed Padded32 description from "Kept as a second experiment" to "Retained as an alternative format" and noted Legacy16 is default. |
| ISS-05 | Fixed | Changed "starting point for hardware validation" to "reference for hardware validation". |
| ISS-06 | Fixed | Removed implemented item "Display hotplug recovery inside the live command" from not-yet-implemented list. |
| ISS-07 | Fixed | Removed silent ignore of HID reports 0x20/0x40; they now fall through to generic error handler. |
| ISS-08 | Fixed | `AbletonState.selected_scene` is reported by the Remote Script; the Scene button launches that scene. |
| ISS-09 | Fixed | Keyboard output sends All Notes Off/All Sound Off on every successful connect. |
| ISS-01 | Fixed | The live engine retries `Mk3Display::open()` every second and invalidates both canvases on reconnect. |
| ISS-16 | Fixed (minimum) | Display bulk timeout dropped from 5 s to 250 ms. A writer worker with frame dropping is still the better long-term fix. |
| ISS-29 | Fixed | LED and display test commands now take `Mk3Lock`. |
| ISS-30 | Fixed | Remote meter/control loops log socket errors and continue instead of exiting. |
| ISS-28 | Fixed | `AbletonClient` reuses a 64 KB buffer; the service receive timeout is 20 ms instead of 150 ms. |
| ISS-15 | Fixed | LED writes retry once per second and re-enable after success. |
| ISS-14 | Fixed | Keyboard prefs writes are debounced by 250 ms, the sink returns a result, and failures appear in status. |
| ISS-31 | Fixed | React subscriptions use a cancelled flag and remove listeners if the effect unmounts early. |
| ISS-32 | Partial | Added `.github/workflows/ci.yml` for fmt, clippy, tests, frontend build and Python syntax, plus dependency-free Remote Script OSC tests. Frontend behaviour tests are still missing. |
| ISS-33 | Fixed | Set a restrictive CSP for the local Tauri bundle. |
| ISS-34 | Fixed | The 77-step fader table now lies in `design/volume.json`; Rust loads it once and the shell imports the same file. |
| ISS-35 | Fixed | `bootstrap.default_pressure` now supplies the "Reset to default" values; the UI no longer keeps its own copy. |
| ISS-36 | Fixed | Added the `mk3-osc` crate; `mk3-ableton`, `mk3-audio` and `mk3-lab` now share one strict parser/encoder. |
| ISS-37 | Fixed | Meter packets have their own `meter_seq` and a compact payload; the live engine merges them into its existing state instead of cloning the full snapshot. Sequence counters are now monotonic across reconnects. |
| ISS-12 | Fixed | Reduced remote polling interval from 1 ms to 10 ms to reduce CPU usage and make less tempo-dependent. |
| ISS-10 | Fixed | Made live mapping configurable via the LivePages desktop shell page. Page selection remains independent of track focus. |

Next in the revised order: the remaining documentation, HID, remote-script and lean items.
