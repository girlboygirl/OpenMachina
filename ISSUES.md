# OpenMachina debt ledger

Updated: 2026-12-09

CI is green: Rust formatting, Clippy, workspace tests, the desktop build,
Python syntax checks and Remote Script OSC tests all pass.

The first audit pass (ISS-01 through ISS-37) is closed except for the items
below. The fixed set covers the stuck-note, config-write, display-recovery,
socket-error, meter/state and shared-parser work. This file is now the working
ledger for remaining debt and known limitations, not an audit archive.

## Open issues

| ID | Area | Issue | Next step | Impact |
|---|---|---|---|---|
| ISS-11 | Audio | Windows system-audio metering is peak-only. `IAudioMeterInformation` needs no sample stream, so deeper metrics are unavailable. | Time-box a WASAPI-loopback feasibility spike while ASIO is active. If it fails, close as an accepted platform limit. | Medium |
| ISS-13 | Ableton Remote Script | State and command limits silently truncate: 32 tracks, 16 clips, 16 device parameters, 8 sends. Parse errors are logged but not reported to the client. | Add explicit truncation flags/counts to `/live/state` and surface malformed commands. Extend OSC tests. | Medium |
| ISS-17 | Desktop startup | Start-minimised uses a fixed 400 ms sleep before `window.minimize()`. | Minimise on page-load/ready with a short retry. | Low |
| ISS-18 | Desktop startup | Some bootstrap and cleanup diagnostics are discarded, including MIDI port enumeration and hardware error paths. | Collect warnings into `bootstrap.startup_warnings` and show them in the shell. | Medium |
| ISS-19 | OSC | Rust parsers are now strict via `mk3-osc`, but the Python Remote Script parser still accepts partial messages and silently drops unsupported tags. | Share the same strictness in the remote parser or fold into ISS-13. | Low |
| ISS-20 | Pressure | Adaptive analysis history is capped at 48 samples regardless of `analysis_window_ms`. | Size the history from window and sample rate, or use a time-decayed span. | Medium |
| ISS-21 | Pressure | Velocity capture uses the peak sample in the window, not the slope of the initial pressure rise. | Add slope-based capture with peak fallback, then compare on hardware. | Medium |
| ISS-22 | Palette | The palette contract says `0..=63-ish` with no validation of mono or indexed bounds. | Validate generated indices against the MK3 palette contract. | Low |
| ISS-23 | Live engine | The live loop polls every 5 ms instead of blocking on events or timers. | Wait on input/status deadlines, or use a short timer queue. | Low |
| ISS-24 | Diagnostic CLI | `mk3-lab ableton` uses fixed 250 ms sleeps. | Poll with a timeout instead. | Low |
| ISS-25 | Maintainability | No enforced TODO/FIXME convention; deferred work lives in prose. | Adopt `TODO(ISS-xx)` / `shortcut:` comments and add a CI grep guard. | Low |
| ISS-32 | Tests | CI runs, but the shell has no behaviour tests and the Remote Script tests cover OSC only. | Add focused frontend tests for mode switching and Live Pages, plus script state tests. | Medium |

## Accepted limitations and stretch work

- **System-audio depth.** Peak metering is available while Live owns ASIO.
  True RMS, LUFS, spectra and per-application levels need a sample capture path.
- **Context-sensitive Live pages.** Page order, names, encoder slots and device
  skips are configurable. Automatic page changes are intentionally disabled so
  track focus and page selection stay independent.
- **Smart slides.** Per-note pitch slides are a later MPE stretch goal.
- **Shell visual pass.** The current low-chrome shell is functional; a follow-up
  visual review is deferred.
- **Display writer hardening.** The display timeout is 250 ms. A writer worker
  with frame dropping remains the long-term option if stalls reappear.

## Verification baseline

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test --workspace
cd app\desktop
npm ci
npm run build
python -m py_compile app\ableton-remote\OpenMachina\OpenMachina.py
```
