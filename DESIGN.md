# OpenMachina design system

The desktop shell and the MK3 on-device UI share one palette. Its single source
of truth is `design/palette.json`. Run `npm run palette` in `app/desktop` to
regenerate the shell CSS tokens and the Rust palette crate; never edit the
generated files by hand. `npm run palette:check` verifies that both outputs are
current.

Generated files:

- `app/desktop/src/palette.css` supplies the `--token` and `--token-rgb` custom
  properties.
- `crates/mk3-palette/src/lib.rs` supplies the same colours as `Rgb` constants
  and their RGB565 conversions.

## Palette

| Token | Hex | RGB565 | Role |
|---|---|---|---|
| `bg` | `#0B0B0D` | `rgb565(11,11,13)` | App and display background |
| `bg-deep` | `#060607` | `rgb565(6,6,7)` | Input wells, empty slots and display black |
| `panel` | `#151517` | `rgb565(21,21,23)` | Header and card surfaces |
| `panel-soft` | `#1B1B1E` | `rgb565(27,27,30)` | Raised controls |
| `panel-raised` | `#232327` | `rgb565(35,35,39)` | Inputs and hover surfaces |
| `line` | `#34343A` | `rgb565(52,52,58)` | Strong dividers |
| `line-soft` | `#232327` | `rgb565(35,35,39)` | Row dividers |
| `text` | `#F2EFE9` | `rgb565(242,239,233)` | Primary text |
| `muted` | `#B7B0A5` | `rgb565(183,176,165)` | Secondary text |
| `dim` | `#938B7F` | `rgb565(147,139,127)` | Meta and tertiary text |
| `accent` | `#E6A15B` | `rgb565(230,161,91)` | Primary action / active page |
| `accent-alt` | `#9BA8B8` | `rgb565(155,168,184)` | Secondary highlight (pan, sends, devices) |
| `good` | `#7BCF9B` | `rgb565(123,207,155)` | Connected / playing / positive level |
| `warn` | `#E3B35C` | `rgb565(227,179,92)` | Warning / focus / caution |
| `bad` | `#E67882` | `rgb565(230,120,130)` | Error / recording / clipping |

Use `var(--token)` in shell CSS and alpha tints as
`rgb(var(--token-rgb) / 0.2)`. Do not add raw colour literals to component CSS,
TSX or device drawing code; hardware diagnostic patterns are the only exception.
The device aliases live in
`tools/mk3-lab/src/dashboard.rs` (`WHITE` → `text`, `GRAY` → `muted`,
`CYAN` → `accent-alt`, `GREEN` → `good`, `YELLOW` → `warn`, `ORANGE` → `accent`,
`RED` → `bad`). LED feedback resolves the same RGB constants through the MK3
indexed palette, so the pad and navigation colours track the shared palette.

## Typography

- Shell UI: Segoe UI / Inter fallback, 14 px body; functional metadata no
  smaller than 12 px.
- MK3 displays: IBM Plex Mono, embedded at
  `crates/mk3-display/assets/IBMPlexMono-Regular.ttf`; the canvas maps scale
  1/2/3 to 10/20/30 px. The shell can load an absolute `.ttf`/`.otf` path; the
  embedded IBM Plex Mono remains the default and fallback.
- Device buttons that carry functional labels are at least 11 px in the shell;
  no 10 px functional text.

## Surfaces and effects

- Use flat surfaces, fine dividers and spacing for hierarchy. Avoid nested
  card containers; use row dividers and callout borders instead.
- No zero-offset colored glows, neon shadows or cyan/violet ambient gradients.
- Primary action accent is amber. Slate is the secondary highlight. Green,
  amber and red are reserved for state (good/warn/bad).
- LED brightness on the device: active navigation 63/63, inactive page buttons
  4/63, device navigation 3/63. Keep this contrast unless a different lighting
  condition is validated.

## Device UI mapping

- Encoder strips: four labels per 480 px screen; monospace, 11 px label,
  20 px value.
- Volume: `good`; pan/sends/devices: `accent-alt`; focus: `warn`.
- Pad feedback: has clip = `accent`; playing = `good`; recording = `bad`.
