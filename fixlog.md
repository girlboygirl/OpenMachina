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


