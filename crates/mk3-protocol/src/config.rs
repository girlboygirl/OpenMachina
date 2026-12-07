//! Device mapping tables for the Maschine MK3.
//!
//! The embedded JSON is copied from `asutherland/ni-controllers-lib`
//! (`lib/maschine_mk3_config.json`, ISC licence). It is the most complete
//! public map of the MK3's HID inputs and LED slots and is used as the starting
//! point for hardware validation.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::ProtoError;

/// The mapping file embedded at compile time.
pub const EMBEDDED_CONFIG: &str = include_str!("../assets/maschine_mk3_config.json");

#[derive(Debug, Clone, Deserialize)]
pub struct ControllerConfig {
    #[serde(rename = "vendorId")]
    pub vendor_id: u16,
    #[serde(rename = "productId")]
    pub product_id: u16,
    pub name: String,
    #[serde(rename = "ledBrightestValue")]
    pub led_brightest_value: u8,
    #[serde(rename = "indexed_led_mapping", default)]
    pub indexed_led_mapping: Vec<ColorRgb>,
    pub input: InputBlock,
    #[serde(default)]
    pub input2: Option<InputBlock>,
    pub output: OutputBlock,
    #[serde(default)]
    pub output2: Option<OutputBlock>,
    #[serde(default)]
    pub displays: Option<DisplayBlock>,
}

impl ControllerConfig {
    /// Load the embedded MK3 mapping.
    pub fn load_embedded() -> Result<Self, serde_json::Error> {
        serde_json::from_str(EMBEDDED_CONFIG)
    }

    /// All named mono and indexed LED slots in report `0x80`, sorted by address.
    pub fn button_led_slots(&self) -> Vec<NamedLedSlot> {
        let mut slots = Vec::new();
        for (name, spec) in &self.output.leds {
            slots.push(NamedLedSlot {
                name: name.clone(),
                addr: spec.addr,
                kind: LedKind::Mono,
            });
        }
        for (name, spec) in &self.output.indexed_leds {
            slots.push(NamedLedSlot {
                name: name.clone(),
                addr: spec.addr,
                kind: LedKind::Indexed,
            });
        }
        slots.sort_by_key(|slot| slot.addr);
        slots
    }

    /// Number of entries in the indexed palette.
    pub fn palette_len(&self) -> usize {
        self.indexed_led_mapping.len()
    }

    /// Find the closest palette entry for an RGB colour.
    ///
    /// The indexed LEDs expose 18 hues at four brightness levels. Match in HSV
    /// with hue weighted most strongly so pale greens do not snap to the warm
    /// yellow entries of the palette.
    pub fn nearest_palette_index(&self, color: ColorRgb) -> u8 {
        let target = rgb_to_hsv(color);
        let target_gray = target.1 < 0.12 || target.2 < 0.06;
        let mut best = 0usize;
        let mut best_error = f32::MAX;
        for (idx, entry) in self.indexed_led_mapping.iter().enumerate() {
            let candidate = rgb_to_hsv(*entry);
            let candidate_gray = candidate.1 < 0.12;
            let error = if target_gray {
                if !candidate_gray {
                    continue;
                }
                (candidate.2 - target.2).abs()
            } else {
                if candidate_gray {
                    continue;
                }
                let hue = hue_distance(target.0, candidate.0) / 180.0;
                let saturation = (target.1 - candidate.1).abs();
                let value = (target.2 - candidate.2).abs();
                hue * 4.0 + saturation + value
            };
            if error < best_error {
                best = idx;
                best_error = error;
            }
        }
        best as u8
    }
}

fn rgb_to_hsv(color: ColorRgb) -> (f32, f32, f32) {
    let red = f32::from(color.red) / 255.0;
    let green = f32::from(color.green) / 255.0;
    let blue = f32::from(color.blue) / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let hue = if delta <= 1.0e-6 {
        0.0
    } else if max == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if max == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    let saturation = if max <= 1.0e-6 { 0.0 } else { delta / max };
    (hue.rem_euclid(360.0), saturation, max)
}

fn hue_distance(left: f32, right: f32) -> f32 {
    let difference = (left - right).abs() % 360.0;
    difference.min(360.0 - difference)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ColorRgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl ColorRgb {
    pub const BLACK: Self = Self {
        red: 0,
        green: 0,
        blue: 0,
    };
    pub const WHITE: Self = Self {
        red: 255,
        green: 255,
        blue: 255,
    };

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedKind {
    /// One byte of brightness `0..=63` in report `0x80`.
    Mono,
    /// One palette index in report `0x80`.
    Indexed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedLedSlot {
    pub name: String,
    pub addr: usize,
    pub kind: LedKind,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InputBlock {
    pub interface: u8,
    pub endpoint: String,
    #[serde(rename = "firstByte")]
    pub first_byte: String,
    #[serde(default)]
    pub buttons: BTreeMap<String, ButtonSpec>,
    #[serde(default)]
    pub steppers: BTreeMap<String, AddrSpec>,
    #[serde(default)]
    pub knobs: BTreeMap<String, KnobSpec>,
    #[serde(rename = "touchStrips", default)]
    pub touch_strips: BTreeMap<String, TouchStripSpec>,
    #[serde(rename = "packetized_pads", default)]
    pub packetized_pads: Option<PacketizedPadsSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ButtonSpec {
    pub addr: usize,
    pub bitmask: String,
}

impl ButtonSpec {
    pub fn bitmask_value(&self) -> Result<u64, ProtoError> {
        parse_hex_u64(&self.bitmask)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddrSpec {
    pub addr: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KnobSpec {
    pub msb: usize,
    pub lsb: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TouchStripSpec {
    #[serde(rename = "timeLsb")]
    pub time_lsb: usize,
    #[serde(rename = "timeMsb")]
    pub time_msb: usize,
    #[serde(rename = "dataLsb")]
    pub data_lsb: usize,
    #[serde(rename = "dataMsb")]
    pub data_msb: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PacketizedPadsSpec {
    pub start: String,
    pub repeated: usize,
    pub length: usize,
    #[serde(rename = "padCount")]
    pub pad_count: usize,
    pub prefix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OutputBlock {
    pub length: usize,
    #[serde(rename = "firstByte", default)]
    pub first_byte: Option<String>,
    #[serde(default)]
    pub leds: BTreeMap<String, AddrSpec>,
    #[serde(rename = "indexed_leds", default)]
    pub indexed_leds: BTreeMap<String, AddrSpec>,
}

impl OutputBlock {
    pub fn first_byte_value(&self) -> Result<Option<u8>, ProtoError> {
        self.first_byte
            .as_deref()
            .map(|value| {
                let parsed = parse_hex_u64(value)?;
                u8::try_from(parsed)
                    .map_err(|_| ProtoError::Config(format!("firstByte out of range: {value}")))
            })
            .transpose()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DisplayBlock {
    pub interface: u8,
    pub endpoint: u8,
    #[serde(rename = "numDisplays")]
    pub num_displays: u8,
    #[serde(rename = "eachWidth")]
    pub each_width: u16,
    #[serde(rename = "eachHeight")]
    pub each_height: u16,
}

/// Parse a decimal or `0x`-prefixed hex integer.
pub fn parse_hex_u64(value: &str) -> Result<u64, ProtoError> {
    let trimmed = value.trim();
    let (radix, digits) = if let Some(rest) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        (16, rest)
    } else {
        (16, trimmed)
    };
    u64::from_str_radix(digits, radix)
        .map_err(|_| ProtoError::Config(format!("invalid hexadecimal value: {value}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_config_loads() {
        let config = ControllerConfig::load_embedded().expect("embedded config must parse");
        assert_eq!(config.vendor_id, 0x17cc);
        assert_eq!(config.product_id, 0x1600);
        assert_eq!(config.led_brightest_value, 63);
        assert_eq!(config.input.interface, 4);
        assert_eq!(config.input.first_byte, "0x01");
        assert_eq!(config.input2.as_ref().unwrap().first_byte, "0x02");
        assert_eq!(config.output.length, 63);
        assert_eq!(config.output.first_byte.as_deref(), Some("0x80"));
        assert_eq!(config.output2.as_ref().unwrap().length, 42);
        assert_eq!(
            config.output2.as_ref().unwrap().first_byte.as_deref(),
            Some("0x81")
        );
        assert_eq!(config.displays.as_ref().unwrap().interface, 5);
        assert_eq!(config.displays.as_ref().unwrap().endpoint, 4);
        assert_eq!(config.indexed_led_mapping.len(), 72);
    }

    #[test]
    fn button_map_is_complete() {
        let config = ControllerConfig::load_embedded().unwrap();
        assert!(config.input.buttons.len() >= 70);
        assert!(config.input.buttons.contains_key("play"));
        assert!(config.input.buttons.contains_key("navTouch"));
        assert!(config.input.buttons.contains_key("knobTouch8"));
        assert_eq!(config.input.buttons["d8"].addr, 1);
        assert_eq!(config.input.buttons["d1"].addr, 9);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex_u64("0x80").unwrap(), 0x80);
        assert_eq!(parse_hex_u64("80").unwrap(), 0x80);
        assert!(parse_hex_u64("nope").is_err());
    }

    #[test]
    fn nearest_palette_color() {
        let config = ControllerConfig::load_embedded().unwrap();
        let red = config.nearest_palette_index(ColorRgb::new(255, 0, 0));
        let white = config.nearest_palette_index(ColorRgb::WHITE);
        assert!(red > 0);
        assert!(white > red);
    }

    #[test]
    fn palette_entries_round_trip_exactly() {
        let config = ControllerConfig::load_embedded().unwrap();
        for (index, entry) in config.indexed_led_mapping.iter().enumerate().skip(4) {
            assert_eq!(
                config.nearest_palette_index(*entry),
                index as u8,
                "palette entry {index} did not round-trip"
            );
        }
    }

    #[test]
    fn palette_matching_keeps_greens_green() {
        let config = ControllerConfig::load_embedded().unwrap();
        assert_eq!(config.nearest_palette_index(ColorRgb::new(0, 255, 0)), 30);
        assert_eq!(config.nearest_palette_index(ColorRgb::new(0, 40, 0)), 28);
        assert_eq!(config.nearest_palette_index(ColorRgb::WHITE), 70);
        for color in [
            ColorRgb::new(123, 207, 155),
            ColorRgb::new(128, 255, 128),
            ColorRgb::new(180, 255, 180),
        ] {
            let index = config.nearest_palette_index(color);
            assert!(
                (24..=35).contains(&index) || index == 70,
                "pale green mapped to palette index {index}"
            );
        }
    }
}
