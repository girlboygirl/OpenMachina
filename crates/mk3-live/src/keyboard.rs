//! Pad keyboard and MPE mode for the live surface.
//!
//! The controller intercepts keyboard controls before the page handler, so pads
//! never reach `LaunchClip` while keyboard mode is active. Note output is owned
//! here: the connection is opened on demand so a missing loopback refuses the
//! mode instead of silently swallowing notes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use midir::{MidiOutput, MidiOutputConnection};
use mk3_ableton::AbletonState;
use mk3_midi::keyboard::{
    Keyboard, KeyboardLayout, MASTER_CHANNEL, PressureProbe, ScaleDefinition,
};
use mk3_midi::{InputEvent, MidiMessage};

use crate::config::KeyboardConfig;
use crate::status::KeyboardSnapshot;

pub type KeyboardPrefsSink = Arc<dyn Fn(KeyboardConfig) -> Result<()> + Send + Sync>;

/// How long a failed keyboard action stays on the MK3 display and in status.
const ERROR_TIMEOUT: Duration = Duration::from_secs(6);
/// How long an adjusted setting stays highlighted on the encoder strip.
const SETTING_FOCUS: Duration = Duration::from_millis(1200);

/// Labels for the k1..k8 pressure and attack settings, left to right.
pub const SETTING_LABELS: [&str; 8] = [
    "REL", "SMOOTH", "HYST", "S-CURVE", "WINDOW", "SENS", "TIME", "SLEW",
];

#[derive(Debug, Clone)]
pub struct KeyboardSettingView {
    pub label: &'static str,
    pub value: String,
    pub fraction: f32,
    pub active: bool,
    pub focused: bool,
}

pub struct KeyboardController {
    keyboard: Keyboard,
    prefs: KeyboardConfig,
    prefs_sink: Option<KeyboardPrefsSink>,
    port_fragment: Option<String>,
    output: Option<MidiOutputConnection>,
    output_name: Option<String>,
    shift: bool,
    active: bool,
    settings_open: bool,
    error: Option<String>,
    error_until: Option<Instant>,
    scale_reason: Option<String>,
    setting_focus: Option<(usize, Instant)>,
    prefs_dirty: bool,
    last_prefs_change: Instant,
    #[cfg(test)]
    allow_without_output: bool,
}

impl KeyboardController {
    pub fn new(
        port_fragment: Option<String>,
        prefs: KeyboardConfig,
        prefs_sink: Option<KeyboardPrefsSink>,
    ) -> Self {
        let mut prefs = prefs;
        prefs.pressure = prefs.pressure.clamped();
        let mut keyboard = Keyboard::new();
        keyboard.set_pressure_settings(prefs.pressure);
        Self {
            keyboard,
            prefs,
            prefs_sink,
            port_fragment,
            output: None,
            output_name: None,
            shift: false,
            active: false,
            settings_open: false,
            error: None,
            error_until: None,
            scale_reason: Some("Live scale mode is off".to_string()),
            setting_focus: None,
            prefs_dirty: false,
            last_prefs_change: Instant::now(),
            #[cfg(test)]
            allow_without_output: false,
        }
    }

    #[cfg(test)]
    pub fn for_test(prefs: KeyboardConfig) -> Self {
        let mut controller = Self::new(None, prefs, None);
        controller.allow_without_output = true;
        controller
    }

    #[cfg(test)]
    pub fn for_test_with_sink(prefs: KeyboardConfig, sink: KeyboardPrefsSink) -> Self {
        let mut controller = Self::new(None, prefs, Some(sink));
        controller.allow_without_output = true;
        controller
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn settings_open(&self) -> bool {
        self.settings_open
    }

    pub fn pressure_settings(&self) -> mk3_midi::keyboard::PressureSettings {
        self.prefs.pressure
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn mpe(&self) -> bool {
        self.keyboard.mpe()
    }

    pub fn layout(&self) -> KeyboardLayout {
        self.keyboard.layout()
    }

    pub fn touch_cc(&self) -> u8 {
        self.prefs.touch_cc
    }

    pub fn root_label(&self) -> String {
        self.keyboard.root_label()
    }

    pub fn root_note(&self) -> u8 {
        self.keyboard.root_note().clamp(0, 127) as u8
    }

    pub fn scale_label(&self) -> Option<String> {
        self.keyboard.scale_label()
    }

    pub fn note_for_pad(&self, pad: u8) -> u8 {
        self.keyboard.note_for_pad(pad)
    }

    pub fn pad_level(&self, pad: u8) -> Option<u8> {
        self.keyboard.pad_level(pad)
    }

    pub fn voice_count(&self) -> usize {
        self.keyboard.voice_count()
    }

    pub fn output_name(&self) -> Option<&str> {
        self.output_name.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        if let Some(until) = self.error_until
            && Instant::now() >= until
        {
            return None;
        }
        self.error.as_deref()
    }

    pub fn pressure_probe(&self) -> Option<PressureProbe> {
        self.keyboard.pressure_probe()
    }

    pub fn snapshot(&self) -> KeyboardSnapshot {
        KeyboardSnapshot {
            active: self.active,
            settings_open: self.settings_open,
            mpe: self.keyboard.mpe(),
            layout: self.keyboard.layout().as_str().to_string(),
            root: self.keyboard.root_label(),
            scale: self.keyboard.scale_label(),
            octave: self.keyboard.octave(),
            output_port: self.output_name.clone(),
            voices: self.keyboard.voice_count(),
            scale_reason: self.scale_reason.clone(),
            pressure: self.pressure_probe(),
            pressure_settings: self.prefs.pressure,
            error: self.error().map(str::to_string),
        }
    }

    /// Consume keyboard-mode input. `None` means the page handler should run.
    pub fn handle(&mut self, input: &InputEvent) -> Option<Vec<MidiMessage>> {
        match input {
            InputEvent::Button { name, pressed } => {
                if name == "shift" {
                    self.shift = *pressed;
                    return Some(Vec::new());
                }
                if !*pressed {
                    return None;
                }
                match name.as_str() {
                    "keyboard" => Some(self.toggle_keyboard()),
                    "padMode" if self.active => Some(self.exit()),
                    "settings" if self.active => {
                        self.settings_open = !self.settings_open;
                        Some(Vec::new())
                    }
                    "navUp" if self.active && self.shift => Some(self.keyboard.shift_octave(1)),
                    "navDown" if self.active && self.shift => Some(self.keyboard.shift_octave(-1)),
                    _ => None,
                }
            }
            InputEvent::Encoder { name, delta, .. }
                if name == "master" && self.active && self.shift =>
            {
                Some(self.keyboard.shift_root(*delta))
            }
            InputEvent::Encoder { name, delta, .. }
                if self.active
                    && self.settings_open
                    && *delta != 0
                    && setting_index(name).is_some() =>
            {
                self.adjust_setting(name, *delta);
                Some(Vec::new())
            }
            InputEvent::Pad {
                pad,
                pressure,
                pressed,
            } if self.active => Some(if *pressed {
                Vec::new()
            } else {
                self.keyboard.release(*pad, *pressure, Instant::now())
            }),
            InputEvent::PadSample { pad, pressure } if self.active => {
                Some(self.keyboard.sample(*pad, *pressure, Instant::now()))
            }
            InputEvent::TouchStrip { value, .. } if self.active => {
                let scaled = (u32::from(*value) * 127 / 1023).min(127) as u8;
                Some(vec![MidiMessage::control_change(
                    MASTER_CHANNEL,
                    self.touch_cc(),
                    scaled,
                )])
            }
            _ => None,
        }
    }

    /// Labels and values for the k1..k8 encoder strip while the settings menu is
    /// open.
    pub fn setting_views(&self, now: Instant) -> [KeyboardSettingView; 8] {
        let pressure = self.prefs.pressure;
        let focus = self.setting_focus;
        let focused = |index: usize| {
            focus.is_some_and(|(slot, at)| slot == index && now.duration_since(at) < SETTING_FOCUS)
        };
        [
            KeyboardSettingView {
                label: SETTING_LABELS[0],
                value: format!("{:+.0}", pressure.release_tune),
                fraction: (f32::from(pressure.release_tune) + 100.0) / 200.0,
                active: true,
                focused: focused(0),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[1],
                value: format!("{}%", pressure.smoothing),
                fraction: f32::from(pressure.smoothing.saturating_sub(50)) / 150.0,
                active: true,
                focused: focused(1),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[2],
                value: format!("{}%", pressure.hysteresis),
                fraction: f32::from(pressure.hysteresis) / 80.0,
                active: true,
                focused: focused(2),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[3],
                value: format!("{:+.0}", pressure.s_curve),
                fraction: (f32::from(pressure.s_curve) + 100.0) / 200.0,
                active: true,
                focused: focused(3),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[4],
                value: format!("{}ms", pressure.analysis_window_ms),
                fraction: f32::from(pressure.analysis_window_ms.saturating_sub(10)) / 490.0,
                active: true,
                focused: focused(4),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[5],
                value: format!("{}", pressure.pressure_sensitivity),
                fraction: f32::from(pressure.pressure_sensitivity) / 100.0,
                active: true,
                focused: focused(5),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[6],
                value: format!("{}ms", pressure.adaptation_time_ms),
                fraction: f32::from(pressure.adaptation_time_ms) / 1000.0,
                active: true,
                focused: focused(6),
            },
            KeyboardSettingView {
                label: SETTING_LABELS[7],
                value: format!("{}", pressure.slew_amount),
                fraction: f32::from(pressure.slew_amount) / 100.0,
                active: true,
                focused: focused(7),
            },
        ]
    }

    fn adjust_setting(&mut self, name: &str, delta: i16) {
        let Some(index) = setting_index(name) else {
            return;
        };
        let step = i32::from(delta);
        let mut pressure = self.prefs.pressure;
        match index {
            0 => pressure.release_tune = adjust_i8(pressure.release_tune, step * 2, -100, 100),
            1 => pressure.smoothing = adjust_u8(pressure.smoothing, step * 2, 50, 200),
            2 => pressure.hysteresis = adjust_u8(pressure.hysteresis, step * 2, 0, 80),
            3 => pressure.s_curve = adjust_i8(pressure.s_curve, step * 2, -100, 100),
            4 => {
                pressure.analysis_window_ms =
                    adjust_u16(pressure.analysis_window_ms, step * 5, 10, 500)
            }
            5 => {
                pressure.pressure_sensitivity =
                    adjust_u8(pressure.pressure_sensitivity, step * 2, 0, 100)
            }
            6 => {
                pressure.adaptation_time_ms =
                    adjust_u16(pressure.adaptation_time_ms, step * 10, 0, 1000)
            }
            7 => pressure.slew_amount = adjust_u8(pressure.slew_amount, step * 2, 0, 100),
            _ => return,
        }
        let pressure = pressure.clamped();
        self.prefs.pressure = pressure;
        self.keyboard.set_pressure_settings(pressure);
        self.setting_focus = Some((index, Instant::now()));
        self.persist();
    }

    /// Update the cached Ableton scale and release notes if the layout changed.
    pub fn sync_state(&mut self, state: &AbletonState) -> Vec<MidiMessage> {
        let mut messages = self.keyboard.set_project_root(state.root_note);
        let has_drum_rack = state.devices.iter().any(|device| device.can_have_drum_pads);
        let has_instrument = state.devices.iter().any(|device| device.device_type == 1);
        let scale = ScaleDefinition::from_parts(
            state.scale_mode,
            state.root_note,
            &state.scale_name,
            &state.scale_intervals,
            has_drum_rack,
            has_instrument,
        );
        match scale {
            Ok(scale) => {
                self.scale_reason = None;
                messages.extend(self.keyboard.set_scale(Some(scale)));
            }
            Err(reason) => {
                self.scale_reason = Some(reason.to_string());
                messages.extend(self.keyboard.set_scale(None));
                if self.keyboard.layout() == KeyboardLayout::Scale {
                    messages.extend(self.keyboard.set_layout(KeyboardLayout::Chromatic));
                    self.prefs.layout = KeyboardLayout::Chromatic;
                    self.persist();
                }
            }
        }
        messages
    }

    /// Flush coalesced pressure values that arrived inside the rate limit.
    pub fn tick(&mut self, now: Instant) -> Vec<MidiMessage> {
        if self.prefs_dirty
            && now.duration_since(self.last_prefs_change) >= Duration::from_millis(250)
        {
            self.flush_prefs();
        }
        self.keyboard.tick(now)
    }

    pub fn send(&mut self, message: MidiMessage) -> Result<()> {
        let Some(connection) = self.output.as_mut() else {
            return Ok(());
        };
        if let Err(error) = connection.send(message.as_slice()) {
            self.output = None;
            self.output_name = None;
            self.active = false;
            self.settings_open = false;
            self.keyboard.reset();
            self.set_error(format!("Keyboard MIDI send failed: {error}"));
            return Err(anyhow!("keyboard MIDI send failed: {error}"));
        }
        Ok(())
    }

    pub fn shutdown(&mut self) -> Vec<MidiMessage> {
        self.active = false;
        self.settings_open = false;
        self.flush_prefs();
        let mut messages = self.keyboard.set_mpe(false);
        messages.extend(self.keyboard.all_notes_off());
        messages
    }

    fn toggle_keyboard(&mut self) -> Vec<MidiMessage> {
        if !self.active {
            let can_skip = {
                #[cfg(test)]
                {
                    self.allow_without_output
                }
                #[cfg(not(test))]
                {
                    false
                }
            };
            if self.output.is_none()
                && !can_skip
                && let Err(error) = self.connect()
            {
                self.set_error(format!("{error:#}"));
                return Vec::new();
            }
            self.active = true;
            self.settings_open = false;
            self.clear_error();
            let mut messages = self.keyboard.set_mpe(self.shift || self.prefs.mpe);
            let mut layout = self.prefs.layout;
            if layout == KeyboardLayout::Scale && self.scale_reason.is_some() {
                layout = KeyboardLayout::Chromatic;
                if let Some(reason) = self.scale_reason.clone() {
                    self.set_error(format!("Scale-fit unavailable: {reason}"));
                }
            }
            messages.extend(self.keyboard.set_layout(layout));
            messages
        } else if self.shift {
            let mpe = !self.keyboard.mpe();
            self.keyboard.set_mpe(mpe)
        } else {
            let layout = match self.keyboard.layout() {
                KeyboardLayout::Chromatic => KeyboardLayout::Scale,
                KeyboardLayout::Scale => KeyboardLayout::Chromatic,
            };
            if layout == KeyboardLayout::Scale && self.scale_reason.is_some() {
                if let Some(reason) = self.scale_reason.clone() {
                    self.set_error(format!("Scale-fit unavailable: {reason}"));
                }
                return Vec::new();
            }
            let messages = self.keyboard.set_layout(layout);
            self.prefs.layout = layout;
            self.persist();
            messages
        }
    }

    fn exit(&mut self) -> Vec<MidiMessage> {
        self.active = false;
        self.settings_open = false;
        self.clear_error();
        let messages = self.keyboard.all_notes_off();
        self.keyboard.set_mpe(false);
        self.flush_prefs();
        messages
    }

    fn set_error(&mut self, message: String) {
        self.error = Some(message);
        self.error_until = Some(Instant::now() + ERROR_TIMEOUT);
    }

    fn clear_error(&mut self) {
        self.error = None;
        self.error_until = None;
    }

    fn connect(&mut self) -> Result<()> {
        let Some(fragment) = self
            .port_fragment
            .as_deref()
            .map(str::trim)
            .filter(|fragment| !fragment.is_empty())
        else {
            return Err(anyhow!("no keyboard MIDI output configured"));
        };
        let output =
            MidiOutput::new("OpenMachina keyboard").context("failed to initialise MIDI output")?;
        let ports = output.ports();
        let selected = ports
            .iter()
            .find(|port| {
                output
                    .port_name(port)
                    .map(|name| name.eq_ignore_ascii_case(fragment))
                    .unwrap_or(false)
            })
            .or_else(|| {
                let fragment = fragment.to_lowercase();
                ports.iter().find(|port| {
                    output
                        .port_name(port)
                        .map(|name| name.to_lowercase().contains(&fragment))
                        .unwrap_or(false)
                })
            });
        let Some(port) = selected else {
            return Err(anyhow!(
                "MIDI output '{fragment}' not found; create the OpenMachina loopback"
            ));
        };
        let name = output.port_name(port)?;
        let mut connection = output
            .connect(port, "OpenMachina keyboard")
            .map_err(|error| anyhow!("failed to connect to {name}: {error}"))?;
        // A previous session may have left notes sounding on the same synth.
        for message in self.keyboard.all_notes_off() {
            connection
                .send(message.as_slice())
                .map_err(|error| anyhow!("failed to reset {name}: {error}"))?;
        }
        self.output = Some(connection);
        self.output_name = Some(name);
        Ok(())
    }

    fn persist(&mut self) {
        self.prefs_dirty = true;
        self.last_prefs_change = Instant::now();
    }

    fn flush_prefs(&mut self) {
        if !self.prefs_dirty {
            return;
        }
        let Some(sink) = &self.prefs_sink else {
            self.prefs_dirty = false;
            return;
        };
        match sink(self.prefs.clone()) {
            Ok(()) => self.prefs_dirty = false,
            Err(error) => {
                self.set_error(format!("Could not save keyboard settings: {error:#}"));
                self.last_prefs_change = Instant::now();
            }
        }
    }
}

fn setting_index(name: &str) -> Option<usize> {
    let index = name
        .strip_prefix('k')?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)?;
    (index < 8).then_some(index)
}

fn adjust_u16(value: u16, delta: i32, min: u16, max: u16) -> u16 {
    (i32::from(value) + delta).clamp(i32::from(min), i32::from(max)) as u16
}

fn adjust_u8(value: u8, delta: i32, min: u8, max: u8) -> u8 {
    (i32::from(value) + delta).clamp(i32::from(min), i32::from(max)) as u8
}

fn adjust_i8(value: i8, delta: i32, min: i8, max: i8) -> i8 {
    (i32::from(value) + delta).clamp(i32::from(min), i32::from(max)) as i8
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk3_ableton::DeviceState;

    fn button(name: &str, pressed: bool) -> InputEvent {
        InputEvent::Button {
            name: name.to_string(),
            pressed,
        }
    }

    fn pad(pad: u8, pressure: u16, pressed: bool) -> InputEvent {
        InputEvent::Pad {
            pad,
            pressure,
            pressed,
        }
    }

    fn sample(pad: u8, pressure: u16) -> InputEvent {
        InputEvent::PadSample { pad, pressure }
    }

    fn encoder(name: &str, delta: i16) -> InputEvent {
        InputEvent::Encoder {
            name: name.to_string(),
            delta,
            absolute: 0,
        }
    }

    fn mpe_keyboard() -> KeyboardController {
        KeyboardController::for_test(KeyboardConfig {
            mpe: true,
            ..KeyboardConfig::default()
        })
    }

    fn keyboard(prefs: KeyboardConfig) -> KeyboardController {
        KeyboardController::for_test(prefs)
    }

    #[test]
    fn pads_are_consumed_only_in_keyboard_mode() {
        let mut keyboard = keyboard(KeyboardConfig::default());
        assert!(keyboard.handle(&pad(12, 0x0800, true)).is_none());
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.active());
        assert!(keyboard.handle(&pad(12, 0x0800, true)).is_some());
        assert!(keyboard.handle(&button("padMode", true)).is_some());
        assert!(!keyboard.active());
        assert!(keyboard.handle(&pad(12, 0x0800, true)).is_none());
    }

    #[test]
    fn shift_keyboard_enters_with_mpe_and_toggles_it() {
        let mut keyboard = keyboard(KeyboardConfig::default());
        assert!(keyboard.handle(&button("shift", true)).is_some());
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.active());
        assert!(keyboard.mpe());
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(!keyboard.mpe());
    }

    #[test]
    fn shift_wheel_shifts_the_root_only_in_keyboard_mode() {
        let mut keyboard = keyboard(KeyboardConfig::default());
        assert!(keyboard.handle(&button("shift", true)).is_some());
        assert!(
            keyboard
                .handle(&InputEvent::Encoder {
                    name: "master".to_string(),
                    delta: 1,
                    absolute: 0,
                })
                .is_none()
        );
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(
            keyboard
                .handle(&InputEvent::Encoder {
                    name: "master".to_string(),
                    delta: 1,
                    absolute: 0,
                })
                .is_some()
        );
        assert_eq!(keyboard.root_label(), "C#4");
    }

    #[test]
    fn scale_layout_falls_back_to_chromatic_without_live_scale() {
        let mut keyboard = keyboard(KeyboardConfig {
            layout: KeyboardLayout::Scale,
            ..KeyboardConfig::default()
        });
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.active());
        assert_eq!(keyboard.layout(), KeyboardLayout::Chromatic);
        assert!(keyboard.error().is_some());
    }

    #[test]
    fn synced_scale_enables_scale_layout() {
        let mut keyboard = keyboard(KeyboardConfig::default());
        let state = AbletonState {
            scale_mode: true,
            scale_name: "Major".to_string(),
            root_note: 0,
            scale_intervals: vec![0, 2, 4, 5, 7, 9, 11],
            devices: vec![DeviceState {
                device_type: 1,
                ..DeviceState::default()
            }],
            ..AbletonState::default()
        };
        keyboard.sync_state(&state);
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert_eq!(keyboard.layout(), KeyboardLayout::Scale);
        assert_eq!(keyboard.note_for_pad(12), 60);
    }

    #[test]
    fn pad_samples_produce_a_latched_note() {
        let mut keyboard = keyboard(KeyboardConfig::default());
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&sample(12, 1200)).is_some());
        let start = Instant::now();
        let messages = keyboard.tick(start + Duration::from_millis(20));
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x90)
        );
        // The old edge event must not produce a second note.
        assert!(keyboard.handle(&pad(12, 1200, true)).is_some());
        let more = keyboard.tick(start + Duration::from_millis(40));
        assert!(more.iter().all(|message| message.bytes[0] & 0xf0 != 0x90));
    }

    #[test]
    fn mpe_encoders_adjust_settings_from_k8_down() {
        let mut keyboard = mpe_keyboard();
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        assert!(keyboard.settings_open());
        for (name, index) in [("k8", 7), ("k7", 6), ("k6", 5), ("k5", 4)] {
            let before = keyboard.setting_views(Instant::now())[index].value.clone();
            assert!(keyboard.handle(&encoder(name, 1)).is_some());
            let after = keyboard.setting_views(Instant::now())[index].value.clone();
            assert_ne!(before, after, "{name} did not change");
        }
        let before = keyboard.setting_views(Instant::now())[0].value.clone();
        assert!(keyboard.handle(&encoder("k1", -1)).is_some());
        let after = keyboard.setting_views(Instant::now())[0].value.clone();
        assert_ne!(before, after);
    }

    #[test]
    fn encoders_are_reserved_only_in_the_settings_menu() {
        let mut keyboard = mpe_keyboard();
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&encoder("k8", 1)).is_none());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        assert!(keyboard.handle(&encoder("k8", 1)).is_some());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        assert!(!keyboard.settings_open());
        assert!(keyboard.handle(&encoder("k8", 1)).is_none());
    }

    #[test]
    fn pad_mode_closes_the_settings_menu() {
        let mut keyboard = mpe_keyboard();
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        assert!(keyboard.settings_open());
        assert!(keyboard.handle(&button("padMode", true)).is_some());
        assert!(!keyboard.active());
        assert!(!keyboard.settings_open());
    }

    #[test]
    fn settings_are_clamped_to_their_ranges() {
        let mut keyboard = mpe_keyboard();
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        for _ in 0..200 {
            let _ = keyboard.handle(&encoder("k2", 1));
        }
        let views = keyboard.setting_views(Instant::now());
        assert_eq!(views[1].value, "200%");
    }

    #[test]
    fn settings_writes_are_debounced() {
        let writes = Arc::new(std::sync::Mutex::new(0u32));
        let sink = Arc::new({
            let writes = writes.clone();
            move |_| {
                *writes.lock().unwrap() += 1;
                Ok(())
            }
        });
        let mut keyboard = KeyboardController::for_test_with_sink(
            KeyboardConfig {
                mpe: true,
                ..KeyboardConfig::default()
            },
            sink,
        );
        assert!(keyboard.handle(&button("keyboard", true)).is_some());
        assert!(keyboard.handle(&button("settings", true)).is_some());
        assert!(keyboard.handle(&encoder("k8", 1)).is_some());
        assert!(keyboard.handle(&encoder("k8", 1)).is_some());
        assert_eq!(*writes.lock().unwrap(), 0);
        let _ = keyboard.tick(Instant::now() + Duration::from_millis(100));
        assert_eq!(*writes.lock().unwrap(), 0);
        let _ = keyboard.tick(Instant::now() + Duration::from_millis(300));
        assert_eq!(*writes.lock().unwrap(), 1);
    }
}
