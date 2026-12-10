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
| `bg-deep` | `#060607` | `rgb565(6,6,7)` | Sidebar, input wells, empty slots and display black |
| `panel` | `#151517` | `rgb565(21,21,23)` | Grouped panels and page cards |
| `panel-soft` | `#1B1B1E` | `rgb565(27,27,30)` | Secondary buttons and selected rows |
| `panel-raised` | `#232327` | `rgb565(35,35,39)` | Hover, active and selected surfaces |
| `line` | `#34343A` | `rgb565(52,52,58)` | Strong dividers |
| `line-soft` | `#232327` | `rgb565(35,35,39)` | Row dividers |
| `text` | `#F2EFE9` | `rgb565(242,239,233)` | Primary text |
| `muted` | `#B7B0A5` | `rgb565(183,176,165)` | Secondary text |
| `dim` | `#938B7F` | `rgb565(147,139,127)` | Meta and tertiary text |
| `accent` | `#D99A55` | `rgb565(217,154,85)` | Primary action / active page |
| `accent-alt` | `#93A6BC` | `rgb565(147,166,188)` | Data highlight (charts, pan, sends, devices) |
| `good` | `#79C79B` | `rgb565(121,199,155)` | Connected / playing / positive state |
| `warn` | `#E5C163` | `rgb565(229,193,99)` | Warning, caution and device focus |
| `bad` | `#E07A85` | `rgb565(224,122,133)` | Error / recording / clipping |

Use `var(--token)` in shell CSS and alpha tints as
`rgb(var(--token-rgb) / 0.2)`. Do not add raw colour literals to component CSS,
TSX or device drawing code; hardware diagnostic patterns are the only exception.
The device aliases live in
`tools/mk3-lab/src/dashboard.rs` (`WHITE` → `text`, `GRAY` → `muted`,
`CYAN` → `accent-alt`, `GREEN` → `good`, `YELLOW` → `warn`, `ORANGE` → `accent`,
`RED` → `bad`). LED feedback resolves the same RGB constants through the MK3
indexed palette, so the pad and navigation colours track the shared palette.

## Typography

- Shell UI: Segoe UI / Inter fallback, 14 px body; functional metadata is
  12 px. Chart axes, badges and compact test buttons may use 11 px.
- MK3 displays: IBM Plex Mono, embedded at
  `crates/mk3-display/assets/IBMPlexMono-Regular.ttf`; the canvas maps scale
  1/2/3 to 10/20/30 px. The shell can load an absolute `.ttf`/`.otf` path; the
  embedded IBM Plex Mono remains the default and fallback.
- Device buttons that carry functional labels are at least 11 px in the shell;
  no 10 px functional text.

## Surfaces and effects

- Use surface steps and spacing for hierarchy. Grouped regions sit on `panel`;
  the page sits on `bg`; the shell sits on `bg-deep`. Do not outline boxes.
- Dividers are hairlines at 6 to 8% text opacity, used only between rows in
  lists, tables and status groups. No card borders, button borders, input
  borders or dashed empty-state borders.
- Card containers are limited to the dashboard panels and page cards. Forms and
  measurement pages read as flat sheets with section headings, not nested cards.
  Never nest a card inside a card.
- No gradients, glows, neon shadows, colored shadows or ambient washes. The
  brand mark is a flat surface with the wordmark tile, not a gradient tile.
- Accent is amber and appears on the primary action, the active navigation icon,
  active data and the pressure curve. Steel is the data highlight for charts and
  secondary measurements. Green, amber and red are state colours only.
- State is carried by a small icon plus the label in a text role colour, never by
  colouring the whole value word. Do not use glowing dots or checkmarks. The
  shell vocabulary is link (good), unlink (bad), triangle-alert (warning) and
  minus (neutral); transport uses play and record.
- LED brightness on the device: active navigation 63/63, inactive page buttons
  4/63, device navigation 3/63. Keep this contrast unless a different lighting
  condition is validated.

## Iconography

- Shell icons are drawn inline at 16 px with a 1.5 stroke, one family, and take
  the colour of the text role beside them. Icons never get their own decorative
  colour.
- Need a new icon? Take an SVG from https://icon-sets.iconify.design/ and paste
  the path into the component rather than adding an icon dependency. Iconify
  hosts many sets; each set carries its own licence, so check the set page and
  record the licence in `THIRD_PARTY_NOTICES.md` when an icon is copied.
- Established conventions win: link/unlink for connection state, triangle-alert
  for warning, play/record for transport, arrows for page order. Do not invent
  a symbol when a conventional one exists.

## Device UI mapping

- Encoder strips: four labels per 480 px screen; monospace, 11 px label,
  20 px value.
- Volume: `good`; pan/sends/devices: `accent-alt`; focus: `warn`.
- Pad feedback: has clip = `accent`; playing = `good`; recording = `bad`.
