//! MIDI mapping for Maschine MK3 control profiles.
//!
//! `ControlTracker` converts full MK3 frames into edge events. `MappingEngine`
//! turns those events into MIDI bytes according to a `mk3-config` profile. Both
//! pieces are independent of the actual MIDI backend so they can be tested on
//! any machine.

use std::collections::{BTreeMap, HashMap};

use mk3_config::{ButtonMode, EncoderMode, Mapping, Profile};
use mk3_protocol::{ControlsFrame, PAD_COUNT, PAD_PRESS_THRESHOLD, PadsReport};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    Button {
        name: String,
        pressed: bool,
    },
    Pad {
        pad: u8,
        pressure: u16,
        pressed: bool,
    },
    Encoder {
        name: String,
        delta: i16,
        absolute: u16,
    },
    Analog {
        name: String,
        value: u16,
    },
    TouchStrip {
        name: String,
        value: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiMessage {
    pub bytes: [u8; 3],
}

impl MidiMessage {
    pub fn note_on(channel: u8, note: u8, velocity: u8) -> Self {
        Self {
            bytes: [
                0x90 | channel.saturating_sub(1) & 0x0f,
                note & 0x7f,
                velocity & 0x7f,
            ],
        }
    }

    pub fn note_off(channel: u8, note: u8) -> Self {
        Self {
            bytes: [0x80 | channel.saturating_sub(1) & 0x0f, note & 0x7f, 0],
        }
    }

    pub fn control_change(channel: u8, controller: u8, value: u8) -> Self {
        Self {
            bytes: [
                0xb0 | channel.saturating_sub(1) & 0x0f,
                controller & 0x7f,
                value & 0x7f,
            ],
        }
    }
}

const ENCODER_DEADBAND: i32 = 4;
const ANALOG_DEADBAND: u16 = 8;
const TOUCH_DEADBAND: u16 = 8;
/// Macro encoders report 0..=999 (the HID logical maximum is 0x3e7).
const MACRO_ENCODER_RANGE: i32 = 1000;
const MASTER_WHEEL_RANGE: i32 = 16;

#[derive(Default)]
pub struct ControlTracker {
    previous: Option<ControlsFrame>,
    pad_pressed: [bool; PAD_COUNT],
    encoder_positions: BTreeMap<String, u16>,
    analog_positions: BTreeMap<String, u16>,
    touch_positions: BTreeMap<String, u16>,
}

impl ControlTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update_controls(&mut self, frame: &ControlsFrame) -> Vec<InputEvent> {
        let mut events = Vec::new();
        let previous = self.previous.take();

        for (name, pressed) in &frame.buttons {
            let was = previous
                .as_ref()
                .and_then(|prev| prev.buttons.get(name))
                .copied()
                .unwrap_or(false);
            if *pressed != was && (previous.is_some() || *pressed) {
                events.push(InputEvent::Button {
                    name: name.clone(),
                    pressed: *pressed,
                });
            }
        }

        let master_last = self
            .encoder_positions
            .entry("master".to_string())
            .or_insert(frame.master_step as u16);
        let master_delta = wrapped_delta(
            i32::from(*master_last),
            i32::from(frame.master_step),
            MASTER_WHEEL_RANGE,
        ) as i16;
        if previous.is_none() || master_delta != 0 {
            events.push(InputEvent::Encoder {
                name: "master".to_string(),
                delta: master_delta,
                absolute: u16::from(frame.master_step),
            });
            *master_last = frame.master_step as u16;
        }

        for (name, raw_value) in &frame.knobs {
            if name.starts_with('k') {
                let value = *raw_value % MACRO_ENCODER_RANGE as u16;
                let last = self.encoder_positions.entry(name.clone()).or_insert(value);
                let delta =
                    wrapped_delta(i32::from(*last), i32::from(value), MACRO_ENCODER_RANGE) as i16;
                if previous.is_none() || i32::from(delta).abs() >= ENCODER_DEADBAND {
                    events.push(InputEvent::Encoder {
                        name: name.clone(),
                        delta,
                        absolute: value,
                    });
                    *last = value;
                }
            } else {
                let last = self
                    .analog_positions
                    .entry(name.clone())
                    .or_insert(*raw_value);
                let changed = u16::abs_diff(*last, *raw_value) >= ANALOG_DEADBAND;
                if previous.is_none() || changed {
                    events.push(InputEvent::Analog {
                        name: name.clone(),
                        value: *raw_value,
                    });
                    *last = *raw_value;
                }
            }
        }

        for (name, reading) in &frame.touch_strips {
            let last = self
                .touch_positions
                .entry(name.clone())
                .or_insert(reading.value);
            let changed = u16::abs_diff(*last, reading.value) >= TOUCH_DEADBAND;
            if previous.is_none() || changed {
                events.push(InputEvent::TouchStrip {
                    name: name.clone(),
                    value: reading.value,
                });
                *last = reading.value;
            }
        }

        self.previous = Some(frame.clone());
        events
    }

    pub fn update_pads(&mut self, report: &PadsReport) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for sample in &report.samples {
            let index = sample.pad as usize;
            if index >= PAD_COUNT {
                continue;
            }
            let pressed = sample.pressure > PAD_PRESS_THRESHOLD;
            if pressed != self.pad_pressed[index] {
                self.pad_pressed[index] = pressed;
                events.push(InputEvent::Pad {
                    pad: sample.pad,
                    pressure: sample.pressure,
                    pressed,
                });
            }
        }
        events
    }
}

fn wrapped_delta(previous: i32, current: i32, range: i32) -> i32 {
    let raw = (current - previous).rem_euclid(range);
    if raw > range / 2 { raw - range } else { raw }
}

pub struct MappingEngine {
    profile: Profile,
    toggles: HashMap<String, bool>,
    encoder_remainders: HashMap<String, i32>,
}

impl MappingEngine {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            toggles: HashMap::new(),
            encoder_remainders: HashMap::new(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn handle(&mut self, event: &InputEvent) -> Vec<MidiMessage> {
        match event {
            InputEvent::Button { name, pressed } => self.handle_button(name, *pressed),
            InputEvent::Pad {
                pad,
                pressure,
                pressed,
            } => self.handle_pad(*pad, *pressure, *pressed),
            InputEvent::Encoder {
                name,
                delta,
                absolute,
            } => self.handle_encoder(name, *delta, *absolute),
            InputEvent::Analog { name, value } => self.handle_analog(name, *value),
            InputEvent::TouchStrip { name, value } => self.handle_touch(name, *value),
        }
    }

    fn handle_button(&mut self, name: &str, pressed: bool) -> Vec<MidiMessage> {
        let Some(mapping) = self.profile.controls.get(name).cloned() else {
            return Vec::new();
        };
        match mapping {
            Mapping::Note {
                channel,
                note,
                mode,
            } => {
                if mode == ButtonMode::Toggle {
                    if !pressed {
                        return Vec::new();
                    }
                    let active = self.toggles.entry(name.to_string()).or_insert(false);
                    *active = !*active;
                    if *active {
                        vec![MidiMessage::note_on(channel, note, 127)]
                    } else {
                        vec![MidiMessage::note_off(channel, note)]
                    }
                } else if pressed {
                    vec![MidiMessage::note_on(channel, note, 127)]
                } else {
                    vec![MidiMessage::note_off(channel, note)]
                }
            }
            Mapping::Cc { channel, cc, mode } => {
                if mode == ButtonMode::Toggle {
                    if !pressed {
                        return Vec::new();
                    }
                    let active = self.toggles.entry(name.to_string()).or_insert(false);
                    *active = !*active;
                    vec![MidiMessage::control_change(
                        channel,
                        cc,
                        if *active { 127 } else { 0 },
                    )]
                } else {
                    vec![MidiMessage::control_change(
                        channel,
                        cc,
                        if pressed { 127 } else { 0 },
                    )]
                }
            }
            _ => Vec::new(),
        }
    }

    fn handle_pad(&mut self, pad: u8, pressure: u16, pressed: bool) -> Vec<MidiMessage> {
        if pad as usize >= PAD_COUNT {
            return Vec::new();
        }
        let name = format!("pad{}", pad + 1);
        let Some(mapping) = self.profile.controls.get(&name).cloned() else {
            return Vec::new();
        };
        match mapping {
            Mapping::Note {
                channel,
                note,
                mode: _,
            } => {
                if pressed {
                    let velocity = pressure_to_velocity(pressure);
                    vec![MidiMessage::note_on(channel, note, velocity)]
                } else {
                    vec![MidiMessage::note_off(channel, note)]
                }
            }
            Mapping::Cc {
                channel,
                cc,
                mode: _,
            } => vec![MidiMessage::control_change(
                channel,
                cc,
                if pressed { 127 } else { 0 },
            )],
            _ => Vec::new(),
        }
    }

    fn handle_encoder(&mut self, name: &str, delta: i16, absolute: u16) -> Vec<MidiMessage> {
        let Some(mapping) = self.profile.controls.get(name).cloned() else {
            return Vec::new();
        };
        let Mapping::Encoder {
            channel,
            cc,
            mode,
            max,
            sensitivity,
        } = mapping
        else {
            return Vec::new();
        };
        match mode {
            EncoderMode::RelativeOffset | EncoderMode::RelativeSigned => {
                let sensitivity = i32::from(sensitivity.max(1));
                let remainder = self.encoder_remainders.entry(name.to_string()).or_insert(0);
                let total = *remainder + i32::from(delta);
                let steps = total / sensitivity;
                *remainder = total - steps * sensitivity;
                let value = match mode {
                    EncoderMode::RelativeOffset => {
                        if steps >= 0 {
                            65
                        } else {
                            63
                        }
                    }
                    EncoderMode::RelativeSigned => {
                        if steps >= 0 {
                            1
                        } else {
                            127
                        }
                    }
                    EncoderMode::Absolute => unreachable!(),
                };
                (0..steps.unsigned_abs())
                    .map(|_| MidiMessage::control_change(channel, cc, value))
                    .collect()
            }
            EncoderMode::Absolute => {
                self.encoder_remainders.remove(name);
                let max = u32::from(max.max(1));
                let scaled = (u32::from(absolute) * 127 / max).min(127) as u8;
                vec![MidiMessage::control_change(channel, cc, scaled)]
            }
        }
    }

    fn handle_analog(&mut self, name: &str, value: u16) -> Vec<MidiMessage> {
        let Some(Mapping::Cc { channel, cc, .. }) = self.profile.controls.get(name).cloned() else {
            return Vec::new();
        };
        let scaled = (u32::from(value) * 127 / 4095).min(127) as u8;
        vec![MidiMessage::control_change(channel, cc, scaled)]
    }

    fn handle_touch(&mut self, name: &str, value: u16) -> Vec<MidiMessage> {
        let Some(Mapping::Cc { channel, cc, .. }) = self.profile.controls.get(name).cloned() else {
            return Vec::new();
        };
        let scaled = (u32::from(value) * 127 / 1023).min(127) as u8;
        vec![MidiMessage::control_change(channel, cc, scaled)]
    }
}

pub fn pressure_to_velocity(pressure: u16) -> u8 {
    let base = 0x4000u32;
    let range = 0x0ffdu32;
    let clipped = u32::from(pressure).saturating_sub(base).min(range);
    ((clipped * 127) / range).max(1) as u8
}

/// Convenience for callers that want to validate a profile before running it.
pub fn validate_profile(
    profile: &Profile,
    device: &mk3_protocol::ControllerConfig,
) -> anyhow::Result<()> {
    profile.validate(device)
}

// Re-export the config type most consumers need alongside the engine.
pub use mk3_config::Profile as ControlProfile;

#[cfg(test)]
mod tests {
    use super::*;
    use mk3_config::{ButtonMode, EncoderMode, Mapping};
    use std::collections::BTreeMap;

    fn profile() -> Profile {
        Profile {
            name: "test".to_string(),
            controls: BTreeMap::from([
                (
                    "play".to_string(),
                    Mapping::Note {
                        channel: 1,
                        note: 36,
                        mode: ButtonMode::Momentary,
                    },
                ),
                (
                    "shift".to_string(),
                    Mapping::Cc {
                        channel: 1,
                        cc: 20,
                        mode: ButtonMode::Momentary,
                    },
                ),
                (
                    "k1".to_string(),
                    Mapping::Encoder {
                        channel: 1,
                        cc: 100,
                        mode: EncoderMode::RelativeOffset,
                        max: 4095,
                        sensitivity: 12,
                    },
                ),
                (
                    "pad1".to_string(),
                    Mapping::Note {
                        channel: 1,
                        note: 40,
                        mode: ButtonMode::Momentary,
                    },
                ),
                (
                    "masterVolume".to_string(),
                    Mapping::Cc {
                        channel: 1,
                        cc: 7,
                        mode: ButtonMode::Momentary,
                    },
                ),
            ]),
        }
    }

    #[test]
    fn button_note_and_cc() {
        let mut engine = MappingEngine::new(profile());
        assert_eq!(
            engine.handle(&InputEvent::Button {
                name: "play".to_string(),
                pressed: true
            }),
            vec![MidiMessage {
                bytes: [0x90, 36, 127]
            }]
        );
        assert_eq!(
            engine.handle(&InputEvent::Button {
                name: "play".to_string(),
                pressed: false
            }),
            vec![MidiMessage {
                bytes: [0x80, 36, 0]
            }]
        );
        assert_eq!(
            engine.handle(&InputEvent::Button {
                name: "shift".to_string(),
                pressed: true
            }),
            vec![MidiMessage {
                bytes: [0xb0, 20, 127]
            }]
        );
    }

    #[test]
    fn relative_encoder_uses_sensitivity_and_remainder() {
        let mut engine = MappingEngine::new(profile());
        assert!(
            engine
                .handle(&InputEvent::Encoder {
                    name: "k1".to_string(),
                    delta: 6,
                    absolute: 0
                })
                .is_empty()
        );
        assert_eq!(
            engine.handle(&InputEvent::Encoder {
                name: "k1".to_string(),
                delta: 6,
                absolute: 0
            }),
            vec![MidiMessage {
                bytes: [0xb0, 100, 65]
            }]
        );
        assert_eq!(
            engine.handle(&InputEvent::Encoder {
                name: "k1".to_string(),
                delta: 12,
                absolute: 0
            }),
            vec![MidiMessage {
                bytes: [0xb0, 100, 65]
            }]
        );
    }

    #[test]
    fn pad_velocity() {
        let mut engine = MappingEngine::new(profile());
        let messages = engine.handle(&InputEvent::Pad {
            pad: 0,
            pressure: 0x4800,
            pressed: true,
        });
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].bytes[0], 0x90);
        assert_eq!(messages[0].bytes[1], 40);
        assert!(messages[0].bytes[2] > 0);
    }

    #[test]
    fn analog_scaling() {
        let mut engine = MappingEngine::new(profile());
        assert_eq!(
            engine.handle(&InputEvent::Analog {
                name: "masterVolume".to_string(),
                value: 4095
            }),
            vec![MidiMessage {
                bytes: [0xb0, 7, 127]
            }]
        );
    }

    #[test]
    fn tracker_wraps_macro_encoders_at_1000() {
        use mk3_protocol::ControlsFrame;
        use std::collections::BTreeMap;

        let before = ControlsFrame {
            report_id: 1,
            raw: vec![],
            buttons: BTreeMap::new(),
            master_step: 0,
            knobs: BTreeMap::from([("k1".to_string(), 999)]),
            touch_strips: BTreeMap::new(),
        };
        let mut after = before.clone();
        let mut tracker = ControlTracker::new();
        let _ = tracker.update_controls(&before);
        let mut events = Vec::new();
        for value in [0, 1, 2, 3] {
            after.knobs.insert("k1".to_string(), value);
            events.extend(tracker.update_controls(&after));
        }
        assert!(events.iter().all(|event| !matches!(
            event,
            InputEvent::Encoder { name, delta, .. } if name == "k1" && delta.abs() > 100
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            InputEvent::Encoder { name, delta, .. } if name == "k1" && *delta == 4
        )));
    }

    #[test]
    fn tracker_filters_encoder_jitter() {
        use mk3_protocol::ControlsFrame;
        use std::collections::BTreeMap;

        let base = ControlsFrame {
            report_id: 1,
            raw: vec![],
            buttons: BTreeMap::new(),
            master_step: 0,
            knobs: BTreeMap::from([("k1".to_string(), 1000)]),
            touch_strips: BTreeMap::new(),
        };
        let mut tracker = ControlTracker::new();
        let _ = tracker.update_controls(&base);

        let mut quiet = base.clone();
        for value in [1001, 1002, 1003] {
            quiet.knobs.insert("k1".to_string(), value);
            let events = tracker.update_controls(&quiet);
            assert!(
                events.iter().all(
                    |event| !matches!(event, InputEvent::Encoder { name, .. } if name == "k1")
                ),
                "jitter emitted an encoder event at {value}"
            );
        }

        let mut moved = base;
        moved.knobs.insert("k1".to_string(), 1004);
        let events = tracker.update_controls(&moved);
        assert!(events.iter().any(|event| matches!(
            event,
            InputEvent::Encoder { name, delta, .. } if name == "k1" && *delta == 4
        )));
    }

    #[test]
    fn tracker_emits_initially_pressed_buttons() {
        use mk3_protocol::ControlsFrame;
        use std::collections::BTreeMap;

        let frame = ControlsFrame {
            report_id: 1,
            raw: vec![],
            buttons: BTreeMap::from([("play".to_string(), true)]),
            master_step: 0,
            knobs: BTreeMap::new(),
            touch_strips: BTreeMap::new(),
        };
        let mut tracker = ControlTracker::new();
        assert!(tracker.update_controls(&frame).iter().any(|event| matches!(
            event,
            InputEvent::Button { name, pressed: true } if name == "play"
        )));
    }

    #[test]
    fn tracker_emits_button_edges() {
        use mk3_protocol::{ControlsFrame, PadSample, PadsReport};
        use std::collections::BTreeMap;

        let mut tracker = ControlTracker::new();
        let mut frame = ControlsFrame {
            report_id: 1,
            raw: vec![],
            buttons: BTreeMap::from([("play".to_string(), false)]),
            master_step: 0,
            knobs: BTreeMap::new(),
            touch_strips: BTreeMap::new(),
        };
        let initial = tracker.update_controls(&frame);
        assert!(
            initial
                .iter()
                .all(|event| !matches!(event, InputEvent::Button { .. }))
        );
        frame.buttons.insert("play".to_string(), true);
        assert_eq!(
            tracker.update_controls(&frame),
            vec![InputEvent::Button {
                name: "play".to_string(),
                pressed: true
            }]
        );

        let report = PadsReport {
            report_id: 2,
            raw: vec![],
            samples: vec![PadSample {
                pad: 0,
                pressure: 0x4800,
            }],
        };
        assert_eq!(
            tracker.update_pads(&report),
            vec![InputEvent::Pad {
                pad: 0,
                pressure: 0x4800,
                pressed: true
            }]
        );
    }
}
