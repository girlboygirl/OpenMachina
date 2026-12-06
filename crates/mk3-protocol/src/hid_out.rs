//! Encoders for HID output reports on interface 4.
//!
//! Report `0x80` is a 63-byte packet containing 62 monochrome or indexed LED
//! bytes. Report `0x81` is a 42-byte packet containing 25 touch-strip palette
//! indices followed by 16 pad palette indices. Both values include the report
//! id as byte zero.

use crate::config::{ControllerConfig, LedKind};
use crate::{
    BUTTON_LED_SLOTS, PAD_COUNT, ProtoError, REPORT_OUT_BUTTON_LEDS, REPORT_OUT_PAD_LEDS,
    TOUCHSTRIP_LED_COUNT,
};

/// Zeroed LED payload (addresses 1..=62), ready for named writes.
pub const fn blank_button_leds() -> [u8; BUTTON_LED_SLOTS] {
    [0u8; BUTTON_LED_SLOTS]
}

/// Build report `0x80` from the 62 payload bytes.
pub fn encode_button_leds(values: &[u8; BUTTON_LED_SLOTS]) -> Vec<u8> {
    let mut out = vec![0u8; 1 + BUTTON_LED_SLOTS];
    out[0] = REPORT_OUT_BUTTON_LEDS;
    out[1..].copy_from_slice(values);
    out
}

/// Build report `0x81` from 25 touch-strip and 16 pad palette indices.
pub fn encode_pad_leds(strip: &[u8; TOUCHSTRIP_LED_COUNT], pads: &[u8; PAD_COUNT]) -> Vec<u8> {
    let mut out = vec![0u8; 1 + TOUCHSTRIP_LED_COUNT + PAD_COUNT];
    out[0] = REPORT_OUT_PAD_LEDS;
    out[1..1 + TOUCHSTRIP_LED_COUNT].copy_from_slice(strip);
    out[1 + TOUCHSTRIP_LED_COUNT..].copy_from_slice(pads);
    out
}

/// Set a named LED slot in a `0x80` payload.
///
/// `value` is a brightness for monochrome slots and a palette index for
/// indexed slots; both use the 0..=63-ish range expected by the device.
pub fn set_named_button_led(
    values: &mut [u8; BUTTON_LED_SLOTS],
    config: &ControllerConfig,
    name: &str,
    value: u8,
) -> Result<(), ProtoError> {
    let slot = config
        .button_led_slots()
        .into_iter()
        .find(|slot| slot.name == name)
        .ok_or_else(|| ProtoError::Config(format!("unknown LED slot: {name}")))?;
    if slot.addr == 0 || slot.addr > BUTTON_LED_SLOTS {
        return Err(ProtoError::Config(format!(
            "LED slot {name} address {} is outside report 0x80",
            slot.addr
        )));
    }
    values[slot.addr - 1] = value;
    Ok(())
}

/// Set every named LED of one kind to a value.
pub fn set_all_named_button_leds(
    values: &mut [u8; BUTTON_LED_SLOTS],
    config: &ControllerConfig,
    kind: LedKind,
    value: u8,
) {
    for slot in config.button_led_slots() {
        if slot.kind == kind && slot.addr > 0 && slot.addr <= BUTTON_LED_SLOTS {
            values[slot.addr - 1] = value;
        }
    }
}

/// Fill every slot in report `0x80`, including unnamed gaps.
pub fn fill_button_leds(value: u8) -> [u8; BUTTON_LED_SLOTS] {
    [value; BUTTON_LED_SLOTS]
}

/// Build a simple all-pads colour using palette indices.
pub fn solid_pad_leds(index: u8) -> Vec<u8> {
    let strip = [0u8; TOUCHSTRIP_LED_COUNT];
    let pads = [index; PAD_COUNT];
    encode_pad_leds(&strip, &pads)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ControllerConfig;

    #[test]
    fn button_report_layout() {
        let mut values = blank_button_leds();
        values[0] = 63;
        values[61] = 7;
        let report = encode_button_leds(&values);
        assert_eq!(report.len(), 63);
        assert_eq!(report[0], 0x80);
        assert_eq!(report[1], 63);
        assert_eq!(report[62], 7);
    }

    #[test]
    fn pad_report_layout() {
        let mut strip = [0u8; TOUCHSTRIP_LED_COUNT];
        let mut pads = [0u8; PAD_COUNT];
        strip[0] = 1;
        strip[24] = 2;
        pads[0] = 3;
        pads[15] = 4;
        let report = encode_pad_leds(&strip, &pads);
        assert_eq!(report.len(), 42);
        assert_eq!(report[0], 0x81);
        assert_eq!(report[1], 1);
        assert_eq!(report[25], 2);
        assert_eq!(report[26], 3);
        assert_eq!(report[41], 4);
    }

    #[test]
    fn named_slots_use_config_addresses() {
        let config = ControllerConfig::load_embedded().unwrap();
        let mut values = blank_button_leds();
        set_named_button_led(&mut values, &config, "play", 63).unwrap();
        let slot = config.button_led_slots();
        let play = slot.iter().find(|slot| slot.name == "play").unwrap();
        assert_eq!(values[play.addr - 1], 63);
    }

    #[test]
    fn unknown_slot_is_an_error() {
        let config = ControllerConfig::load_embedded().unwrap();
        let mut values = blank_button_leds();
        assert!(set_named_button_led(&mut values, &config, "not-a-button", 1).is_err());
    }
}
