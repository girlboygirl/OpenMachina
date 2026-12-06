//! Parsers for HID input reports from interface 4.
//!
//! Report `0x01` carries button bits, the master wheel, eight macro encoders,
//! two touch-strip axes and three analog knobs. Report `0x02` carries delta
//! packets for pad pressure. Byte offsets come from the `ni-controllers-lib`
//! MK3 configuration and are validated by the hardware lab.

use std::collections::BTreeMap;

use crate::ProtoError;
use crate::config::ControllerConfig;

pub const REPORT_IN_CONTROLS: u8 = 0x01;
pub const REPORT_IN_PADS: u8 = 0x02;

/// Threshold used by the node reference implementation to distinguish a
/// press from noise. Pressure values above this are considered pressed.
pub const PAD_PRESS_THRESHOLD: u16 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchReading {
    pub value: u16,
    pub timestamp: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlsFrame {
    pub report_id: u8,
    /// Complete raw report, including the report id.
    pub raw: Vec<u8>,
    pub buttons: BTreeMap<String, bool>,
    /// Master wheel is a 4-bit cyclic value (0..=15), not an absolute 10-bit value.
    pub master_step: u8,
    /// Macro knobs k1..k8 and analog knobs, keyed by their config names.
    pub knobs: BTreeMap<String, u16>,
    pub touch_strips: BTreeMap<String, TouchReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadSample {
    /// Zero-based pad index, 0 = top-left.
    pub pad: u8,
    pub pressure: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadsReport {
    pub report_id: u8,
    pub raw: Vec<u8>,
    pub samples: Vec<PadSample>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InReport {
    Controls(ControlsFrame),
    Pads(PadsReport),
}

impl InReport {
    pub fn report_id(&self) -> u8 {
        match self {
            Self::Controls(frame) => frame.report_id,
            Self::Pads(frame) => frame.report_id,
        }
    }
}

/// Decode a normalised HID input report. The first byte must be the report id.
pub fn parse_report(data: &[u8], config: &ControllerConfig) -> Result<InReport, ProtoError> {
    let report_id = *data.first().ok_or(ProtoError::Short { need: 1, have: 0 })?;
    match report_id {
        REPORT_IN_CONTROLS => parse_controls(data, config).map(InReport::Controls),
        REPORT_IN_PADS => {
            let input2 = config.input2.as_ref().ok_or_else(|| {
                ProtoError::Config("input2/pad configuration is missing".to_string())
            })?;
            let pads = input2.packetized_pads.as_ref().ok_or_else(|| {
                ProtoError::Config("packetized_pads configuration is missing".to_string())
            })?;
            parse_pads(data, pads).map(InReport::Pads)
        }
        other => Err(ProtoError::UnknownReport(other)),
    }
}

/// Decode a controls report (`0x01`).
pub fn parse_controls(data: &[u8], config: &ControllerConfig) -> Result<ControlsFrame, ProtoError> {
    if data.first().copied() != Some(REPORT_IN_CONTROLS) {
        return Err(ProtoError::UnknownReport(
            data.first().copied().unwrap_or(0),
        ));
    }

    let input = &config.input;
    let required = required_len(data, input, config)?;

    let mut buttons = BTreeMap::new();
    for (name, spec) in &input.buttons {
        let mask = spec.bitmask_value()?;
        let mask = u8::try_from(mask).map_err(|_| {
            ProtoError::Config(format!("button {name} bitmask does not fit in one byte"))
        })?;
        let value = data[spec.addr];
        buttons.insert(name.clone(), value & mask != 0);
    }

    let master_step = match input.steppers.values().next() {
        Some(spec) => data[spec.addr] & 0x0f,
        None => 0,
    };

    let mut knobs = BTreeMap::new();
    for (name, spec) in &input.knobs {
        let value = u16::from(data[spec.lsb]) | (u16::from(data[spec.msb]) << 8);
        knobs.insert(name.clone(), value & 0x0fff);
    }

    let mut touch_strips = BTreeMap::new();
    for (name, spec) in &input.touch_strips {
        let value = u16::from(data[spec.data_lsb]) | (u16::from(data[spec.data_msb]) << 8);
        let timestamp = u16::from(data[spec.time_lsb]) | (u16::from(data[spec.time_msb]) << 8);
        touch_strips.insert(name.clone(), TouchReading { value, timestamp });
    }

    Ok(ControlsFrame {
        report_id: REPORT_IN_CONTROLS,
        raw: data[..required].to_vec(),
        buttons,
        master_step,
        knobs,
        touch_strips,
    })
}

fn required_len(
    data: &[u8],
    input: &crate::config::InputBlock,
    _config: &ControllerConfig,
) -> Result<usize, ProtoError> {
    let mut required = 1usize;
    for spec in input.buttons.values() {
        required = required.max(spec.addr + 1);
    }
    for spec in input.steppers.values() {
        required = required.max(spec.addr + 1);
    }
    for spec in input.knobs.values() {
        required = required.max(spec.lsb + 1).max(spec.msb + 1);
    }
    for spec in input.touch_strips.values() {
        required = required
            .max(spec.time_lsb + 1)
            .max(spec.time_msb + 1)
            .max(spec.data_lsb + 1)
            .max(spec.data_msb + 1);
    }
    if data.len() < required {
        return Err(ProtoError::Short {
            need: required,
            have: data.len(),
        });
    }
    Ok(required)
}

/// Decode a pad-pressure report (`0x02`).
pub fn parse_pads(
    data: &[u8],
    spec: &crate::config::PacketizedPadsSpec,
) -> Result<PadsReport, ProtoError> {
    if data.first().copied() != Some(REPORT_IN_PADS) {
        return Err(ProtoError::UnknownReport(
            data.first().copied().unwrap_or(0),
        ));
    }
    if spec.length != 3 {
        return Err(ProtoError::Config(format!(
            "unsupported pad packet length {} (expected 3)",
            spec.length
        )));
    }

    let mut samples = Vec::new();
    let mut seen = [false; 16];
    for slot in 0..spec.repeated {
        let offset = 1 + slot * spec.length;
        if offset + 2 >= data.len() {
            break;
        }
        let pad = data[offset];
        let high = data[offset + 1];
        let low = data[offset + 2];

        // A zero pad index after the first slot is the end-of-packet sentinel.
        if pad == 0 && slot != 0 {
            break;
        }

        let valid = high & 0xf0 != 0;
        if !valid && pad == 0 && slot == 0 {
            continue;
        }
        if pad as usize >= spec.pad_count {
            return Err(ProtoError::BadPad(pad));
        }
        if seen[pad as usize] {
            continue;
        }
        seen[pad as usize] = true;

        let pressure = (u16::from(high & 0x0f) << 8) | u16::from(low);
        samples.push(PadSample { pad, pressure });
    }

    Ok(PadsReport {
        report_id: REPORT_IN_PADS,
        raw: data.to_vec(),
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ControllerConfig, PacketizedPadsSpec};

    fn config() -> ControllerConfig {
        ControllerConfig::load_embedded().unwrap()
    }

    #[test]
    fn parses_controls_frame() {
        let config = config();
        let mut data = vec![0u8; 64];
        data[0] = REPORT_IN_CONTROLS;

        // Press Play and Shift, using the addresses from the embedded map.
        let play = &config.input.buttons["play"];
        data[play.addr] |= u8::try_from(play.bitmask_value().unwrap()).unwrap();
        let shift = &config.input.buttons["shift"];
        data[shift.addr] |= u8::try_from(shift.bitmask_value().unwrap()).unwrap();

        // Master wheel at byte 11, macro k1 at 12/13, touch strip and analog knob.
        data[11] = 9;
        let k1 = &config.input.knobs["k1"];
        data[k1.lsb] = 0x34;
        data[k1.msb] = 0x02;
        let strip = &config.input.touch_strips["touchStrip1"];
        data[strip.time_lsb] = 0x11;
        data[strip.time_msb] = 0x22;
        data[strip.data_lsb] = 0x55;
        data[strip.data_msb] = 0x01;
        let master_vol = &config.input.knobs["masterVolume"];
        data[master_vol.lsb] = 0xaa;
        data[master_vol.msb] = 0x0f;

        let frame = parse_controls(&data, &config).unwrap();
        assert!(frame.buttons["play"]);
        assert!(frame.buttons["shift"]);
        assert_eq!(frame.master_step, 9);
        assert_eq!(frame.knobs["k1"], 0x234);
        assert_eq!(frame.knobs["masterVolume"], 0xfaa);
        assert_eq!(
            frame.touch_strips["touchStrip1"],
            TouchReading {
                value: 0x0155,
                timestamp: 0x2211
            }
        );
    }

    #[test]
    fn rejects_short_controls_frame() {
        let config = config();
        let data = [REPORT_IN_CONTROLS, 0, 0];
        assert!(matches!(
            parse_controls(&data, &config),
            Err(ProtoError::Short { .. })
        ));
    }

    #[test]
    fn parses_pad_delta_packets() {
        let spec = PacketizedPadsSpec {
            start: "0x01".to_string(),
            repeated: 21,
            length: 3,
            pad_count: 16,
            prefix: "p".to_string(),
        };
        let mut data = vec![0u8; 1 + 21 * 3];
        data[0] = REPORT_IN_PADS;
        data[1] = 5;
        data[2] = 0x44;
        data[3] = 0x34;
        data[4] = 15;
        data[5] = 0x44;
        data[6] = 0x00;
        data[7] = 0;
        data[8] = 0;
        data[9] = 0;

        let report = parse_pads(&data, &spec).unwrap();
        assert_eq!(report.samples.len(), 2);
        assert_eq!(
            report.samples[0],
            PadSample {
                pad: 5,
                pressure: 0x0434
            }
        );
        assert_eq!(
            report.samples[1],
            PadSample {
                pad: 15,
                pressure: 0x0400
            }
        );
    }

    #[test]
    fn pad_zero_is_valid_in_first_slot() {
        let spec = PacketizedPadsSpec {
            start: "0x01".to_string(),
            repeated: 21,
            length: 3,
            pad_count: 16,
            prefix: "p".to_string(),
        };
        let mut data = vec![0u8; 1 + 21 * 3];
        data[0] = REPORT_IN_PADS;
        data[1] = 0;
        data[2] = 0x44;
        data[3] = 0x10;
        data[4] = 0;
        data[5] = 0;
        data[6] = 0;

        let report = parse_pads(&data, &spec).unwrap();
        assert_eq!(report.samples.len(), 1);
        assert_eq!(report.samples[0].pad, 0);
        assert_eq!(report.samples[0].pressure, 0x0410);
    }

    #[test]
    fn rejects_bad_pad_index() {
        let spec = PacketizedPadsSpec {
            start: "0x01".to_string(),
            repeated: 21,
            length: 3,
            pad_count: 16,
            prefix: "p".to_string(),
        };
        let data = [REPORT_IN_PADS, 16, 0x04, 0x00];
        assert!(matches!(
            parse_pads(&data, &spec),
            Err(ProtoError::BadPad(16))
        ));
    }
}
