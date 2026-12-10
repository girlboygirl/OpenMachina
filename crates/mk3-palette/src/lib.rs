//! Canonical OpenMachina palette shared by the desktop shell and the MK3 UI.
//!
//! Generated from `design/palette.json` by
//! `tools/design/generate-palette.mjs`. Do not edit by hand; run
//! `npm run palette` in `app/desktop`.

/// An sRGB colour. The MK3 display uses the `rgb565` conversion below; the
/// LED palette lookup uses the individual channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Convert this colour to the MK3's RGB565 display word.
    pub const fn rgb565(self) -> u16 {
        mk3_protocol::rgb565(self.0, self.1, self.2)
    }
}

pub const BG: Rgb = Rgb(11, 11, 13);
pub const BG_DEEP: Rgb = Rgb(6, 6, 7);
pub const PANEL: Rgb = Rgb(21, 21, 23);
pub const PANEL_SOFT: Rgb = Rgb(27, 27, 30);
pub const PANEL_RAISED: Rgb = Rgb(35, 35, 39);
pub const LINE: Rgb = Rgb(52, 52, 58);
pub const LINE_SOFT: Rgb = Rgb(35, 35, 39);
pub const TEXT: Rgb = Rgb(242, 239, 233);
pub const MUTED: Rgb = Rgb(183, 176, 165);
pub const DIM: Rgb = Rgb(147, 139, 127);
pub const ACCENT: Rgb = Rgb(217, 154, 85);
pub const ACCENT_ALT: Rgb = Rgb(147, 166, 188);
pub const GOOD: Rgb = Rgb(121, 199, 155);
pub const WARN: Rgb = Rgb(229, 193, 99);
pub const BAD: Rgb = Rgb(224, 122, 133);
