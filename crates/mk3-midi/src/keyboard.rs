//! Keyboard pad layouts, scale mapping, MPE voice allocation and the pressure
//! response pipeline.
//!
//! The 4x4 pad grid ascends from the bottom-left: pads 12..15 (the bottom row)
//! play the lowest four notes and pads 0..3 (the top row) the highest. This is
//! independent of clip-slot numbering, which still starts at the top-left.
//!
//! Pressure processing includes the following stages:
//! 
//! - note-on velocity is captured over a short window and latched, instead of
//!   using the first sample above the press threshold;
//! - onset and release use separate thresholds (hysteresis);
//! - expression is masked for a few milliseconds after note-on so the strike
//!   peak does not jump the pressure to maximum;
//! - a slow idle baseline removes sensor drift;
//! - expression is smoothed with a time constant and a small dead zone;
//! - note-off velocity can be fixed, copied from note-on, or measured from the
//!   pressure drop.
//! 
//! Channel pressure is sent as zero immediately before note-on and note-off,
//! as required by the MPE specification.

use std::time::{Duration, Instant};

use mk3_protocol::PAD_COUNT;

use crate::MidiMessage;

/// Global controls (touch strip) use the MPE master channel.
pub const MASTER_CHANNEL: u8 = 1;
/// Per-note MPE channels are members of the lower zone.
pub const FIRST_MEMBER_CHANNEL: u8 = 2;
/// 16 pads share 15 member channels; the 16th held pad steals the oldest voice.
pub const MPE_VOICES: usize = 15;
/// Minimum time between two channel-pressure messages for one note.
pub const PRESSURE_INTERVAL: Duration = Duration::from_millis(10);
/// Pad 12 (bottom-left) plays this note before any root shift.
pub const BASE_NOTE: i32 = 60;
/// Raw pressure required to start a pad note.
pub const ONSET_THRESHOLD: u16 = 256;
/// Largest pressure value produced by the pad parser.
pub const MAX_PRESSURE: u16 = 0x0fff;
/// Pressure samples kept for the adaptive attack analysis window.
const ANALYSIS_POINTS: usize = 48;
/// Largest extra smoothing time constant contributed by the adaptive slew.
const MAX_ADAPTIVE_TAU_MS: f32 = 250.0;

/// Which notes the 16 pads play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyboardLayout {
    #[default]
    Chromatic,
    Scale,
}

impl KeyboardLayout {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chromatic => "chromatic",
            Self::Scale => "scale",
        }
    }
}

/// Live pressure tuning, adjusted from the shell or the k1..k8 encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PressureSettings {
    /// -100..100; positive boosts light pressure, negative increases dynamics.
    pub curve: i8,
    /// -100..100; S-shaped contrast composed on top of `curve`.
    pub s_curve: i8,
    /// Fade-in time for expression after note-on. 0 disables the fade.
    #[serde(alias = "onset_mask_ms")]
    pub onset_fade_ms: u16,
    /// Window used to capture and latch note-on velocity.
    pub velocity_window_ms: u16,
    /// 0..80 percent; release happens this far below the onset threshold.
    pub hysteresis: u8,
    /// 50..200; larger values smooth pressure changes more.
    pub smoothing: u8,
    /// 0..100 percent; how quickly the idle pressure baseline adapts.
    pub baseline_rate: u8,
    /// Raw pressure changes smaller than this are ignored.
    pub dead_zone: u16,
    /// -100..100; scales measured note-off velocity up or down.
    pub release_tune: i8,
    /// 0..100; maximum extra attack smoothing.
    pub slew_amount: u8,
    /// 0..1000 ms; how long adaptive attack smoothing fades out.
    pub adaptation_time_ms: u16,
    /// 0..100; how strongly pressure magnitude and deltas drive the slew.
    pub pressure_sensitivity: u8,
    /// 10..500 ms; sliding analysis window for pressure deltas.
    pub analysis_window_ms: u16,
}

impl Default for PressureSettings {
    fn default() -> Self {
        Self {
            curve: 34,
            s_curve: -100,
            onset_fade_ms: 10,
            velocity_window_ms: 5,
            hysteresis: 80,
            smoothing: 150,
            baseline_rate: 20,
            dead_zone: 15,
            release_tune: 100,
            slew_amount: 60,
            adaptation_time_ms: 250,
            pressure_sensitivity: 60,
            analysis_window_ms: 80,
        }
    }
}

impl PressureSettings {
    pub fn clamped(self) -> Self {
        Self {
            curve: self.curve.clamp(-100, 100),
            s_curve: self.s_curve.clamp(-100, 100),
            onset_fade_ms: self.onset_fade_ms.min(120),
            velocity_window_ms: self.velocity_window_ms.clamp(5, 40),
            hysteresis: self.hysteresis.min(80),
            smoothing: self.smoothing.clamp(50, 200),
            baseline_rate: self.baseline_rate.min(100),
            dead_zone: self.dead_zone.min(200),
            release_tune: self.release_tune.clamp(-100, 100),
            slew_amount: self.slew_amount.min(100),
            adaptation_time_ms: self.adaptation_time_ms.min(1000),
            pressure_sensitivity: self.pressure_sensitivity.min(100),
            analysis_window_ms: self.analysis_window_ms.clamp(10, 500),
        }
    }
}

/// Latest raw pad pressure and the expression value it produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PressureProbe {
    pub pad: u8,
    pub raw: u16,
    pub result: u8,
}

/// The part of Live's scale state the keyboard needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleDefinition {
    pub root: i32,
    pub name: String,
    pub intervals: Vec<i32>,
}

impl ScaleDefinition {
    /// Build a scale definition, or explain why scale-fit is unavailable.
    ///
    /// The rejection messages are shared with the standalone MIDI bridge so the
    /// shell shows the same text in both modes.
    pub fn from_parts(
        scale_mode: bool,
        root: i32,
        name: &str,
        intervals: &[i32],
        has_drum_rack: bool,
        has_instrument: bool,
    ) -> Result<Self, &'static str> {
        if !scale_mode {
            return Err("Live scale mode is off");
        }
        if intervals.is_empty() {
            return Err("Live scale has no intervals");
        }
        if has_drum_rack {
            return Err("Drum Rack selected");
        }
        if !has_instrument {
            return Err("No MIDI instrument selected");
        }
        Ok(Self {
            root,
            name: name.to_string(),
            intervals: intervals.to_vec(),
        })
    }

    pub fn label(&self) -> String {
        format!("{} {}", note_name(self.root), self.name)
    }

    /// Note for a scale degree counted from the root, wrapping by octaves.
    pub fn note_for_degree(&self, degree: i32) -> i32 {
        BASE_NOTE + self.root + scale_span(degree, &self.intervals)
    }
}

pub fn note_name(note: i32) -> &'static str {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    NAMES[note.rem_euclid(12) as usize]
}

pub fn note_label(note: i32) -> String {
    format!("{}{}", note_name(note), note.div_euclid(12) - 1)
}

/// Position of a physical pad in the ascending 4x4 keyboard grid.
pub fn visual_index(pad: u8) -> i32 {
    let row = i32::from((pad / 4).min(3));
    let column = i32::from(pad % 4);
    (3 - row) * 4 + column
}

fn scale_span(degree: i32, intervals: &[i32]) -> i32 {
    let len = intervals.len() as i32;
    let octave = degree.div_euclid(len);
    let index = degree.rem_euclid(len) as usize;
    octave * 12 + intervals[index]
}

/// Response curve shared by velocity and pressure. `curve` is a gamma in
/// -100..100; `s_curve` blends between an inverse and a regular S-shape.
fn apply_curve(normalized: f32, curve: i8, s_curve: i8) -> f32 {
    let normalized = normalized.clamp(0.0, 1.0);
    if normalized <= 0.0 {
        return 0.0;
    }
    // +100 => gamma 2 (more resolution at light pressure), -100 => gamma 0.5.
    let gamma = 2.0_f32.powf(f32::from(curve) / 100.0);
    let shaped = normalized.powf(1.0 / gamma);
    let smooth = shaped * shaped * (3.0 - 2.0 * shaped);
    let amount = f32::from(s_curve) / 100.0;
    (shaped + amount * (smooth - shaped)).clamp(0.0, 1.0)
}

/// Ease-in gain used to fade expression in after note-on.
fn fade_gain(fade_ms: u16, start: Instant, now: Instant) -> f32 {
    if fade_ms == 0 {
        return 1.0;
    }
    let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
    let t = (elapsed / f32::from(fade_ms)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn analysis_push(held: &mut HeldNote, now: Instant, pressure: u16) {
    let elapsed = now.saturating_duration_since(held.attack_start).as_millis() as u32;
    if held.analysis_len >= ANALYSIS_POINTS {
        held.analysis.as_mut_slice().copy_within(1.., 0);
        held.analysis_len = ANALYSIS_POINTS - 1;
    }
    held.analysis[held.analysis_len] = (elapsed, pressure);
    held.analysis_len += 1;
}

fn analysis_span(held: &HeldNote, now: Instant, window_ms: u16) -> u16 {
    if held.analysis_len == 0 {
        return 0;
    }
    let now_ms = now.saturating_duration_since(held.attack_start).as_millis() as u32;
    let mut lowest = u16::MAX;
    let mut highest = 0u16;
    let mut count = 0;
    for index in (0..held.analysis_len).rev() {
        let (time, pressure) = held.analysis[index];
        if now_ms.saturating_sub(time) > u32::from(window_ms) {
            break;
        }
        lowest = lowest.min(pressure);
        highest = highest.max(pressure);
        count += 1;
    }
    if count == 0 { 0 } else { highest - lowest }
}

/// Extra smoothing inserted during the adaptive attack period. It is largest
/// right after note-on, scales with pressure magnitude and recent deltas, and
/// fades to zero before the adaptation time expires.
fn adaptive_tau(settings: &PressureSettings, held: &HeldNote, now: Instant) -> f32 {
    if settings.slew_amount == 0 || settings.adaptation_time_ms == 0 {
        return 0.0;
    }
    let adaptation = f32::from(settings.adaptation_time_ms);
    let elapsed = now
        .saturating_duration_since(held.attack_start)
        .as_secs_f32()
        * 1000.0;
    if elapsed >= adaptation {
        return 0.0;
    }
    let t = (elapsed / adaptation).clamp(0.0, 1.0);
    let fade = 1.0 - t * t * (3.0 - 2.0 * t);
    let span = MAX_PRESSURE.saturating_sub(held.floor).max(1) as f32;
    let magnitude = f32::from(held.last_pressure.saturating_sub(held.floor)) / span;
    let delta = f32::from(analysis_span(held, now, settings.analysis_window_ms)) / span;
    let sensitivity = f32::from(settings.pressure_sensitivity) / 100.0;
    let energy = (sensitivity * (0.3 * magnitude + 0.7 * delta)).clamp(0.0, 1.0);
    let max_tau = f32::from(settings.slew_amount) / 100.0 * MAX_ADAPTIVE_TAU_MS;
    max_tau * energy * fade
}

#[derive(Debug, Clone, Copy)]
struct HeldNote {
    channel: u8,
    note: u8,
    velocity: u8,
    voice: Option<usize>,
    /// Raw pressure treated as zero expression (onset threshold plus baseline).
    floor: u16,
    /// Start of the post-note-on expression fade.
    fade_start: Instant,
    /// Start of the adaptive attack period.
    attack_start: Instant,
    /// Sliding pressure history (milliseconds since attack start, pressure).
    analysis: [(u32, u16); ANALYSIS_POINTS],
    analysis_len: usize,
    /// Latest raw pressure, used for the fade and release velocity.
    last_pressure: u16,
    /// Two pressures before the current one, newest last.
    history: [u16; 2],
    /// Last effective pressure compared against the dead zone.
    last_effective: u16,
    /// Last fade gain used to build the target.
    last_fade: f32,
    /// Target 0..=1 after the curve and fade.
    target: f32,
    /// Smoothed 0..=1 expression.
    smoothed: f32,
    /// Last time the smoother advanced.
    last_step: Instant,
    /// Last channel-pressure value handed to the output.
    pressure_sent: u8,
    last_sent: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
struct Capture {
    started: Instant,
    peak: u16,
    last: u16,
}

#[derive(Debug, Clone, Copy)]
struct Voice {
    pad: u8,
    channel: u8,
    note: u8,
    started: u64,
}

#[derive(Debug, Clone)]
pub struct Keyboard {
    layout: KeyboardLayout,
    mpe: bool,
    project_root: i32,
    scale: Option<ScaleDefinition>,
    semitones: i32,
    degrees: i32,
    octave: i32,
    pressure: PressureSettings,
    baseline: u16,
    /// A pad must cross the onset threshold from below before it can start a new
    /// note. Prevents retriggers while a finger stays on the pad.
    armed: [bool; PAD_COUNT],
    held: [Option<HeldNote>; PAD_COUNT],
    captures: [Option<Capture>; PAD_COUNT],
    voices: [Option<Voice>; MPE_VOICES],
    sequence: u64,
    probe: Option<PressureProbe>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            layout: KeyboardLayout::Chromatic,
            mpe: false,
            project_root: 0,
            scale: None,
            semitones: 0,
            degrees: 0,
            octave: 0,
            pressure: PressureSettings::default(),
            baseline: 0,
            armed: [true; PAD_COUNT],
            held: [None; PAD_COUNT],
            captures: [None; PAD_COUNT],
            voices: [None; MPE_VOICES],
            sequence: 0,
            probe: None,
        }
    }
}

impl Keyboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn layout(&self) -> KeyboardLayout {
        self.layout
    }

    pub fn mpe(&self) -> bool {
        self.mpe
    }

    pub fn octave(&self) -> i32 {
        self.octave
    }

    pub fn scale_label(&self) -> Option<String> {
        self.scale.as_ref().map(ScaleDefinition::label)
    }

    pub fn voice_count(&self) -> usize {
        self.voices.iter().filter(|voice| voice.is_some()).count()
    }

    /// Velocity or current pressure of a held pad, for LED feedback.
    pub fn pad_level(&self, pad: u8) -> Option<u8> {
        let held = self.held.get(pad as usize)?.as_ref()?;
        Some(held.velocity.max(held.pressure_sent))
    }

    pub fn note_for_pad(&self, pad: u8) -> u8 {
        self.raw_note(pad).clamp(0, 127) as u8
    }

    pub fn root_note(&self) -> i32 {
        match (self.layout, &self.scale) {
            (KeyboardLayout::Scale, Some(scale)) => {
                BASE_NOTE
                    + scale.root
                    + self.octave * 12
                    + scale_span(self.degrees, &scale.intervals)
            }
            _ => self.chromatic_note(0),
        }
    }

    pub fn root_label(&self) -> String {
        note_label(self.root_note())
    }

    pub fn pressure_settings(&self) -> PressureSettings {
        self.pressure
    }

    pub fn pressure_probe(&self) -> Option<PressureProbe> {
        self.probe
    }

    pub fn set_pressure_settings(&mut self, settings: PressureSettings) {
        self.pressure = settings.clamped();
    }

    /// Replace Live's project root. Only the chromatic layout follows it
    /// directly; scale mode uses the scale definition's own root.
    pub fn set_project_root(&mut self, root: i32) -> Vec<MidiMessage> {
        if self.project_root == root {
            return Vec::new();
        }
        let messages = self.release_all();
        self.project_root = root;
        self.normalize();
        messages
    }

    pub fn set_scale(&mut self, scale: Option<ScaleDefinition>) -> Vec<MidiMessage> {
        if self.scale == scale {
            return Vec::new();
        }
        let messages = self.release_all();
        self.scale = scale;
        self.normalize();
        messages
    }

    pub fn set_layout(&mut self, layout: KeyboardLayout) -> Vec<MidiMessage> {
        if self.layout == layout {
            return Vec::new();
        }
        let messages = self.release_all();
        self.layout = layout;
        self.normalize();
        messages
    }

    pub fn set_mpe(&mut self, mpe: bool) -> Vec<MidiMessage> {
        if self.mpe == mpe {
            return Vec::new();
        }
        let messages = self.release_all();
        self.mpe = mpe;
        messages
    }

    /// Shift the local root by one semitone, or one scale degree in scale mode.
    pub fn shift_root(&mut self, delta: i16) -> Vec<MidiMessage> {
        let delta = i32::from(delta);
        if delta == 0 {
            return Vec::new();
        }
        let scale_active = self.layout == KeyboardLayout::Scale && self.scale.is_some();
        let (semitones, degrees) = if scale_active {
            (self.semitones, self.degrees + delta)
        } else {
            (self.semitones + delta, self.degrees)
        };
        if !self.fits(semitones, degrees, self.octave) {
            return Vec::new();
        }
        let messages = self.release_all();
        self.semitones = semitones;
        self.degrees = degrees;
        messages
    }

    pub fn shift_octave(&mut self, delta: i16) -> Vec<MidiMessage> {
        let octave = (self.octave + i32::from(delta)).clamp(-4, 4);
        if octave == self.octave || !self.fits(self.semitones, self.degrees, octave) {
            return Vec::new();
        }
        let messages = self.release_all();
        self.octave = octave;
        messages
    }

    /// Feed one raw pad pressure sample. Returns any MIDI that became due.
    pub fn sample(&mut self, pad: u8, pressure: u16, now: Instant) -> Vec<MidiMessage> {
        let index = pad as usize;
        if index >= PAD_COUNT {
            return Vec::new();
        }
        let pressure = pressure.min(MAX_PRESSURE);
        self.probe = Some(PressureProbe {
            pad,
            raw: pressure,
            result: 0,
        });
        if pressure <= self.onset_threshold()
            && self.held[index].is_none()
            && self.captures[index].is_none()
        {
            self.armed[index] = true;
            self.update_baseline(pressure);
            return Vec::new();
        }
        if self.held[index].is_some() {
            return self.held_sample(index, pressure, now);
        }
        let release_threshold = self.release_threshold();
        if let Some(capture) = self.captures[index].as_mut() {
            capture.peak = capture.peak.max(pressure);
            capture.last = pressure;
            if pressure < release_threshold {
                let mut messages = self.finalize_capture(index, now);
                messages.extend(self.release_held(index, pressure));
                return messages;
            }
            return Vec::new();
        }
        if pressure > self.onset_threshold() && self.armed[index] {
            self.armed[index] = false;
            self.captures[index] = Some(Capture {
                started: now,
                peak: pressure,
                last: pressure,
            });
            if self.pressure.velocity_window_ms == 0 {
                return self.finalize_capture(index, now);
            }
            return Vec::new();
        }
        Vec::new()
    }

    /// Evaluate a pad release edge. The actual note-off happens when the
    /// pressure crosses the hysteresis threshold.
    pub fn release(&mut self, pad: u8, pressure: u16, now: Instant) -> Vec<MidiMessage> {
        let index = pad as usize;
        if index >= PAD_COUNT {
            return Vec::new();
        }
        let pressure = pressure.min(MAX_PRESSURE);
        self.probe = Some(PressureProbe {
            pad,
            raw: pressure,
            result: 0,
        });
        let release_threshold = self.release_threshold();
        if self.held[index].is_some() {
            if pressure < release_threshold {
                return self.release_held(index, pressure);
            }
            return Vec::new();
        }
        if self.captures[index].is_some() && pressure < release_threshold {
            let mut messages = self.finalize_capture(index, now);
            messages.extend(self.release_held(index, pressure));
            return messages;
        }
        if self.captures[index].is_none() && pressure <= self.onset_threshold() {
            self.armed[index] = true;
        }
        Vec::new()
    }

    /// Finalize due velocity captures and masked pressure, and flush rate-limited
    /// pressure values. The host calls this every few milliseconds.
    pub fn tick(&mut self, now: Instant) -> Vec<MidiMessage> {
        let mut messages = Vec::new();
        let window = Duration::from_millis(u64::from(self.pressure.velocity_window_ms.max(1)));
        let due: Vec<usize> = (0..PAD_COUNT)
            .filter(|index| {
                self.captures[*index]
                    .as_ref()
                    .is_some_and(|capture| now.duration_since(capture.started) >= window)
            })
            .collect();
        for index in due {
            messages.extend(self.finalize_capture(index, now));
        }

        for index in 0..PAD_COUNT {
            messages.extend(self.expression_message(index, now, false));
        }
        messages
    }

    /// Release every held note without sending channel-mode resets.
    pub fn release_all(&mut self) -> Vec<MidiMessage> {
        for (index, capture) in self.captures.iter_mut().enumerate() {
            if capture.take().is_some() {
                // The pad may still be physically down; require a release
                // before it can start another note.
                self.armed[index] = false;
            }
        }
        let mpe = self.mpe;
        let mut messages = Vec::new();
        for (index, slot) in self.held.iter_mut().enumerate() {
            if let Some(held) = slot.take() {
                self.armed[index] = false;
                if mpe {
                    messages.push(MidiMessage::channel_pressure(held.channel, 0));
                }
                messages.push(MidiMessage::note_off(held.channel, held.note));
            }
        }
        self.voices = [None; MPE_VOICES];
        if let Some(probe) = &mut self.probe {
            probe.result = 0;
        }
        messages
    }

    /// Forget every held note without producing messages. Used when the MIDI
    /// connection is lost and the note-offs can no longer be delivered.
    pub fn reset(&mut self) {
        self.held = [None; PAD_COUNT];
        self.captures = [None; PAD_COUNT];
        self.armed = [true; PAD_COUNT];
        self.voices = [None; MPE_VOICES];
        self.probe = None;
    }

    /// Silence every channel, including any note left over from a previous run.
    pub fn all_notes_off(&mut self) -> Vec<MidiMessage> {
        let mut messages = self.release_all();
        for channel in 1..=16u8 {
            messages.push(MidiMessage::control_change(channel, 123, 0));
            messages.push(MidiMessage::control_change(channel, 120, 0));
        }
        messages
    }

    fn held_sample(&mut self, index: usize, pressure: u16, now: Instant) -> Vec<MidiMessage> {
        let release_threshold = self.release_threshold();
        let Some(held) = self.held[index].as_mut() else {
            return Vec::new();
        };
        held.history[0] = held.history[1];
        held.history[1] = held.last_pressure;
        held.last_pressure = pressure;
        analysis_push(held, now, pressure);
        if pressure < release_threshold {
            return self.release_held(index, pressure);
        }
        self.expression_message(index, now, false)
    }

    fn expression_message(&mut self, index: usize, now: Instant, force: bool) -> Vec<MidiMessage> {
        let settings = self.pressure;
        let Some(held) = self.held[index].as_mut() else {
            return Vec::new();
        };
        let effective = held.last_pressure.saturating_sub(held.floor);
        let fade = fade_gain(settings.onset_fade_ms, held.fade_start, now);
        let effective_changed = u16::abs_diff(effective, held.last_effective) >= settings.dead_zone;
        let fade_changed = (fade - held.last_fade).abs() > 0.001;
        if force || effective_changed || fade_changed {
            held.last_effective = effective;
            held.last_fade = fade;
            let span = MAX_PRESSURE.saturating_sub(held.floor).max(1) as f32;
            held.target = apply_curve(
                f32::from(effective) / span,
                settings.curve,
                settings.s_curve,
            ) * fade;
            if force {
                held.smoothed = held.target;
            }
        }
        let dt = now.saturating_duration_since(held.last_step).as_secs_f32() * 1000.0;
        if dt > 0.0 {
            let fixed_tau = 2.0 + f32::from(settings.smoothing) * 1.2;
            let tau = fixed_tau + adaptive_tau(&settings, held, now);
            let alpha = 1.0 - (-dt / tau).exp();
            held.smoothed += (held.target - held.smoothed) * alpha;
            if (held.target - held.smoothed).abs() < 0.001 {
                held.smoothed = held.target;
            }
            held.last_step = now;
        }
        let value = (held.smoothed * 127.0).round().clamp(0.0, 127.0) as u8;
        self.probe = Some(PressureProbe {
            pad: index as u8,
            raw: held.last_pressure,
            result: value,
        });
        if !self.mpe {
            return Vec::new();
        }
        if value == held.pressure_sent {
            return Vec::new();
        }
        if !force
            && let Some(last) = held.last_sent
            && now.duration_since(last) < PRESSURE_INTERVAL
        {
            return Vec::new();
        }
        held.pressure_sent = value;
        held.last_sent = Some(now);
        vec![MidiMessage::channel_pressure(held.channel, value)]
    }

    fn release_held(&mut self, index: usize, pressure: u16) -> Vec<MidiMessage> {
        let Some(held) = self.held[index].take() else {
            return Vec::new();
        };
        self.armed[index] = true;
        if let Some(slot) = held.voice {
            self.voices[slot] = None;
        }
        let release_velocity = self.release_velocity(&held, pressure);
        let mut messages = Vec::with_capacity(2);
        if self.mpe {
            messages.push(MidiMessage::channel_pressure(held.channel, 0));
        }
        messages.push(MidiMessage::note_off_with_velocity(
            held.channel,
            held.note,
            release_velocity,
        ));
        messages
    }

    fn finalize_capture(&mut self, index: usize, now: Instant) -> Vec<MidiMessage> {
        let Some(capture) = self.captures[index].take() else {
            return Vec::new();
        };
        self.armed[index] = false;
        let pad = index as u8;
        let note = self.note_for_pad(pad);
        let velocity = self.capture_velocity(&capture);
        let mut messages = Vec::with_capacity(5);
        let (channel, voice) = if self.mpe {
            let voice = self.allocate_voice(&mut messages);
            let channel = FIRST_MEMBER_CHANNEL + voice as u8;
            self.voices[voice] = Some(Voice {
                pad,
                channel,
                note,
                started: self.sequence,
            });
            self.sequence = self.sequence.wrapping_add(1);
            messages.push(MidiMessage::pitch_bend_centre(channel));
            messages.push(MidiMessage::channel_pressure(channel, 0));
            (channel, Some(voice))
        } else {
            (MASTER_CHANNEL, None)
        };
        messages.push(MidiMessage::note_on(channel, note, velocity));
        self.held[index] = Some(HeldNote {
            channel,
            note,
            velocity,
            voice,
            floor: self.onset_threshold(),
            fade_start: now,
            attack_start: now,
            analysis: {
                let mut analysis = [(0u32, 0u16); ANALYSIS_POINTS];
                analysis[0] = (0, self.onset_threshold());
                analysis[1] = (0, capture.peak);
                analysis
            },
            analysis_len: 2,
            last_pressure: capture.last,
            history: [capture.peak, capture.last],
            last_effective: 0,
            last_fade: 0.0,
            target: 0.0,
            smoothed: 0.0,
            last_step: now,
            pressure_sent: 0,
            last_sent: None,
        });
        messages.extend(self.expression_message(index, now, true));
        messages
    }

    fn capture_velocity(&self, capture: &Capture) -> u8 {
        let onset = self.onset_threshold();
        let span = MAX_PRESSURE.saturating_sub(onset).max(1) as f32;
        let normalized = f32::from(capture.peak.saturating_sub(onset)) / span;
        let shaped = apply_curve(normalized, self.pressure.curve, self.pressure.s_curve);
        (1.0 + shaped * 126.0).round().clamp(1.0, 127.0) as u8
    }

    fn release_velocity(&self, held: &HeldNote, pressure: u16) -> u8 {
        let p0 = held.history[0].max(pressure);
        let p1 = held.history[1].max(pressure);
        let drop = (f32::from(p0 - pressure) + f32::from(p1 - pressure)) / 2.0;
        let span = f32::from(MAX_PRESSURE.saturating_sub(self.baseline).max(1));
        let gain = 2.0_f32.powf(f32::from(self.pressure.release_tune) / 100.0);
        let normalized = (drop / span * gain).clamp(0.0, 1.0);
        (1.0 + normalized * 126.0).round().clamp(1.0, 127.0) as u8
    }

    fn onset_threshold(&self) -> u16 {
        ONSET_THRESHOLD
            .saturating_add(self.baseline)
            .min(MAX_PRESSURE)
    }

    fn release_threshold(&self) -> u16 {
        let onset = u32::from(self.onset_threshold());
        let keep = 100 - u32::from(self.pressure.hysteresis.min(80));
        ((onset * keep) / 100) as u16
    }

    fn update_baseline(&mut self, pressure: u16) {
        if self.pressure.baseline_rate == 0 || pressure > self.onset_threshold() {
            return;
        }
        let alpha = f32::from(self.pressure.baseline_rate) / 100.0 * 0.02;
        let baseline = f32::from(self.baseline);
        self.baseline = (baseline + (f32::from(pressure) - baseline) * alpha).round() as u16;
    }

    fn chromatic_note(&self, index: i32) -> i32 {
        BASE_NOTE + self.project_root + self.octave * 12 + self.semitones + index
    }

    fn raw_note(&self, pad: u8) -> i32 {
        let index = visual_index(pad);
        match (self.layout, &self.scale) {
            (KeyboardLayout::Scale, Some(scale)) => {
                BASE_NOTE
                    + scale.root
                    + self.octave * 12
                    + scale_span(self.degrees + index, &scale.intervals)
            }
            _ => self.chromatic_note(index),
        }
    }

    fn fits(&self, semitones: i32, degrees: i32, octave: i32) -> bool {
        let mut lowest = i32::MAX;
        let mut highest = i32::MIN;
        for pad in 0..PAD_COUNT as u8 {
            let index = visual_index(pad);
            let note = match (self.layout, &self.scale) {
                (KeyboardLayout::Scale, Some(scale)) => {
                    BASE_NOTE
                        + scale.root
                        + octave * 12
                        + scale_span(degrees + index, &scale.intervals)
                }
                _ => BASE_NOTE + self.project_root + octave * 12 + semitones + index,
            };
            lowest = lowest.min(note);
            highest = highest.max(note);
        }
        lowest >= 0 && highest <= 127
    }

    fn normalize(&mut self) {
        while self.octave > -4 && !self.fits(self.semitones, self.degrees, self.octave) {
            self.octave -= 1;
        }
    }

    fn allocate_voice(&mut self, messages: &mut Vec<MidiMessage>) -> usize {
        if let Some(slot) = self.voices.iter().position(Option::is_none) {
            return slot;
        }
        let slot = self
            .voices
            .iter()
            .enumerate()
            .min_by_key(|(_, voice)| voice.map(|voice| voice.started).unwrap_or(u64::MAX))
            .map(|(slot, _)| slot)
            .unwrap_or(0);
        if let Some(stolen) = self.voices[slot].take() {
            messages.push(MidiMessage::channel_pressure(stolen.channel, 0));
            messages.push(MidiMessage::note_off_with_velocity(
                stolen.channel,
                stolen.note,
                64,
            ));
            if let Some(entry) = self.held.get_mut(stolen.pad as usize)
                && entry.as_ref().map(|held| held.voice) == Some(Some(slot))
            {
                *entry = None;
            }
        }
        slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale() -> ScaleDefinition {
        ScaleDefinition::from_parts(true, 0, "Major", &[0, 2, 4, 5, 7, 9, 11], false, true).unwrap()
    }

    fn at(offset_ms: u64) -> Instant {
        Instant::now() + Duration::from_millis(offset_ms)
    }

    fn press(keyboard: &mut Keyboard, pad: u8, pressure: u16, now: Instant) -> Vec<MidiMessage> {
        let mut messages = keyboard.sample(pad, pressure, now);
        messages.extend(keyboard.tick(now + Duration::from_millis(20)));
        messages
    }

    #[test]
    fn chromatic_grid_starts_at_the_bottom_left() {
        let keyboard = Keyboard::new();
        assert_eq!(keyboard.note_for_pad(12), 60);
        assert_eq!(keyboard.note_for_pad(13), 61);
        assert_eq!(keyboard.note_for_pad(15), 63);
        assert_eq!(keyboard.note_for_pad(8), 64);
        assert_eq!(keyboard.note_for_pad(0), 72);
        assert_eq!(keyboard.note_for_pad(3), 75);
    }

    #[test]
    fn chromatic_layout_follows_the_project_root() {
        let mut keyboard = Keyboard::new();
        keyboard.set_project_root(2);
        assert_eq!(keyboard.note_for_pad(12), 62);
        assert_eq!(keyboard.root_label(), "D4");
    }

    #[test]
    fn scale_grid_uses_scale_degrees() {
        let mut keyboard = Keyboard::new();
        keyboard.set_scale(Some(scale()));
        keyboard.set_layout(KeyboardLayout::Scale);
        assert_eq!(keyboard.note_for_pad(12), 60);
        assert_eq!(keyboard.note_for_pad(13), 62);
        assert_eq!(keyboard.note_for_pad(14), 64);
        assert_eq!(keyboard.note_for_pad(15), 65);
        assert_eq!(keyboard.note_for_pad(8), 67);
        assert_eq!(keyboard.note_for_pad(0), 81);
    }

    #[test]
    fn root_shift_moves_one_semitone_or_one_degree() {
        let mut keyboard = Keyboard::new();
        keyboard.shift_root(1);
        assert_eq!(keyboard.note_for_pad(12), 61);

        keyboard.set_scale(Some(scale()));
        keyboard.set_layout(KeyboardLayout::Scale);
        keyboard.shift_root(1);
        assert_eq!(keyboard.note_for_pad(12), 62);
        assert_eq!(keyboard.root_label(), "D4");
    }

    #[test]
    fn octave_shift_moves_twelve_semitones() {
        let mut keyboard = Keyboard::new();
        keyboard.shift_octave(1);
        assert_eq!(keyboard.note_for_pad(12), 72);
        assert_eq!(keyboard.octave(), 1);
        keyboard.shift_octave(-1);
        assert_eq!(keyboard.note_for_pad(12), 60);
    }

    #[test]
    fn shifts_that_leave_the_midi_range_are_rejected() {
        let mut keyboard = Keyboard::new();
        for _ in 0..8 {
            keyboard.shift_octave(1);
        }
        assert!(keyboard.octave() <= 4);
        assert!(keyboard.note_for_pad(0) <= 127);
    }

    #[test]
    fn velocity_is_captured_over_the_window_and_latched() {
        let mut keyboard = Keyboard::new();
        let start = at(0);
        // Below the onset threshold: no note yet.
        assert!(keyboard.sample(12, 200, start).is_empty());
        // Cross the threshold and keep rising; the peak wins.
        assert!(keyboard.sample(12, 400, start).is_empty());
        assert!(
            keyboard
                .sample(12, 3200, start + Duration::from_millis(4))
                .is_empty()
        );
        let messages = keyboard.tick(start + Duration::from_millis(13));
        let note = messages
            .iter()
            .find(|message| message.bytes[0] & 0xf0 == 0x90)
            .unwrap();
        assert!(note.bytes[2] > 90);
        // Later pressure does not change the latched velocity.
        keyboard.sample(12, 1500, start + Duration::from_millis(40));
        assert_eq!(keyboard.pad_level(12), Some(note.bytes[2]));
    }

    #[test]
    fn onset_fade_ramps_pressure_in() {
        let mut keyboard = Keyboard::new();
        keyboard.set_pressure_settings(PressureSettings {
            onset_fade_ms: 40,
            velocity_window_ms: 5,
            smoothing: 50,
            ..PressureSettings::default()
        });
        keyboard.set_mpe(true);
        let start = at(0);
        // The press helper finalizes at +20 ms, which is when the fade starts.
        let _ = press(&mut keyboard, 12, 3000, start);
        let early = keyboard.tick(start + Duration::from_millis(25));
        let later = keyboard.tick(start + Duration::from_millis(50));
        let value = |messages: &[MidiMessage]| {
            messages
                .iter()
                .rev()
                .find(|message| message.bytes[0] & 0xf0 == 0xd0)
                .map(|message| message.bytes[1])
                .unwrap_or(0)
        };
        let early_value = value(&early);
        let later_value = value(&later);
        assert!(early_value < 20);
        assert!(later_value > early_value);
    }

    #[test]
    fn hysteresis_keeps_the_note_until_the_release_threshold() {
        let mut keyboard = Keyboard::new();
        keyboard.set_pressure_settings(PressureSettings {
            hysteresis: 50,
            onset_fade_ms: 0,
            velocity_window_ms: 5,
            ..PressureSettings::default()
        });
        let start = at(0);
        let _ = press(&mut keyboard, 12, 3000, start);
        // Between release (128) and onset (256): still held.
        let messages = keyboard.sample(12, 180, start + Duration::from_millis(40));
        assert!(
            messages
                .iter()
                .all(|message| message.bytes[0] & 0xf0 != 0x80)
        );
        // Below the release threshold: note off.
        let messages = keyboard.sample(12, 100, start + Duration::from_millis(50));
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x80)
        );
    }

    #[test]
    fn releasing_notes_clears_voice_state() {
        let mut keyboard = Keyboard::new();
        keyboard.set_mpe(true);
        let _ = press(&mut keyboard, 12, 0x0800, at(0));
        assert_eq!(keyboard.voice_count(), 1);
        let messages = keyboard.release(12, 0, at(40));
        assert_eq!(keyboard.voice_count(), 0);
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x80)
        );
    }

    #[test]
    fn sixteenth_voice_steals_the_oldest() {
        let mut keyboard = Keyboard::new();
        keyboard.set_mpe(true);
        keyboard.set_pressure_settings(PressureSettings {
            velocity_window_ms: 5,
            onset_fade_ms: 0,
            ..PressureSettings::default()
        });
        let start = at(0);
        for pad in 0..15u8 {
            let messages = press(&mut keyboard, pad, 0x0800, start);
            assert!(
                messages
                    .iter()
                    .any(|message| message.bytes[0] & 0xf0 == 0x90)
            );
        }
        assert_eq!(keyboard.voice_count(), MPE_VOICES);
        let messages = press(&mut keyboard, 15, 0x0800, start);
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x80)
        );
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x90)
        );
        assert_eq!(keyboard.voice_count(), MPE_VOICES);
        // The stolen pad is physically held but no longer owns a voice.
        assert!(keyboard.release(0, 0, start).is_empty());
    }

    #[test]
    fn mpe_notes_use_member_channels() {
        let mut keyboard = Keyboard::new();
        keyboard.set_mpe(true);
        let messages = press(&mut keyboard, 12, 0x0800, at(0));
        let note = messages
            .iter()
            .find(|message| message.bytes[0] & 0xf0 == 0x90)
            .unwrap();
        assert!((2..=16).contains(&((note.bytes[0] & 0x0f) + 1)));
    }

    #[test]
    fn pressure_is_zero_immediately_before_note_off() {
        let mut keyboard = Keyboard::new();
        keyboard.set_mpe(true);
        let _ = press(&mut keyboard, 12, 0x0800, at(0));
        let messages = keyboard.release(12, 0, at(40));
        let pressure = messages
            .iter()
            .position(|message| message.bytes[0] & 0xf0 == 0xd0)
            .unwrap();
        let note_off = messages
            .iter()
            .position(|message| message.bytes[0] & 0xf0 == 0x80)
            .unwrap();
        assert!(pressure < note_off);
    }

    #[test]
    fn release_velocity_is_measured_and_tunable() {
        let note_off_velocity = |tune: i8| {
            let mut keyboard = Keyboard::new();
            keyboard.set_pressure_settings(PressureSettings {
                velocity_window_ms: 5,
                onset_fade_ms: 0,
                release_tune: tune,
                ..PressureSettings::default()
            });
            let start = at(0);
            let _ = press(&mut keyboard, 12, 0x0c00, start);
            let messages = keyboard.release(12, 0, start + Duration::from_millis(40));
            messages
                .iter()
                .find(|message| message.bytes[0] & 0xf0 == 0x80)
                .unwrap()
                .bytes[2]
        };
        let neutral = note_off_velocity(0);
        assert!(neutral > 1);
        assert!(note_off_velocity(100) > neutral);
        assert!(note_off_velocity(-100) < neutral);
    }

    #[test]
    fn adaptive_attack_slew_smooths_fast_changes_and_expires() {
        let pressure_value = |slew: u8, at_ms: u64| {
            let mut keyboard = Keyboard::new();
            keyboard.set_mpe(true);
            keyboard.set_pressure_settings(PressureSettings {
                curve: 0,
                s_curve: 0,
                onset_fade_ms: 0,
                velocity_window_ms: 5,
                smoothing: 50,
                slew_amount: slew,
                adaptation_time_ms: 200,
                pressure_sensitivity: 100,
                analysis_window_ms: 80,
                ..PressureSettings::default()
            });
            let start = at(0);
            let _ = press(&mut keyboard, 12, 3000, start);
            let mut messages = keyboard.sample(12, 4095, start + Duration::from_millis(30));
            messages.extend(keyboard.tick(start + Duration::from_millis(at_ms)));
            messages
                .iter()
                .rev()
                .find(|message| message.bytes[0] & 0xf0 == 0xd0)
                .map(|message| message.bytes[1])
                .unwrap_or(0)
        };
        let adaptive = pressure_value(100, 40);
        let plain = pressure_value(0, 40);
        assert!(adaptive < plain);
        // After the adaptation period both paths have converged.
        let late_adaptive = pressure_value(100, 400);
        let late_plain = pressure_value(0, 400);
        assert!((i32::from(late_adaptive) - i32::from(late_plain)).abs() <= 1);
    }

    #[test]
    fn adaptive_attack_slew_leaves_release_velocity_unchanged() {
        let release_velocity = |slew: u8| {
            let mut keyboard = Keyboard::new();
            keyboard.set_pressure_settings(PressureSettings {
                velocity_window_ms: 5,
                onset_fade_ms: 0,
                slew_amount: slew,
                ..PressureSettings::default()
            });
            let start = at(0);
            let _ = press(&mut keyboard, 12, 0x0c00, start);
            keyboard
                .release(12, 0, start + Duration::from_millis(40))
                .into_iter()
                .find(|message| message.bytes[0] & 0xf0 == 0x80)
                .unwrap()
                .bytes[2]
        };
        assert_eq!(release_velocity(0), release_velocity(100));
    }

    #[test]
    fn all_notes_off_covers_every_channel() {
        let mut keyboard = Keyboard::new();
        let messages = keyboard.all_notes_off();
        let count = |controller: u8| {
            messages
                .iter()
                .filter(|message| message.bytes[0] & 0xf0 == 0xb0 && message.bytes[1] == controller)
                .count()
        };
        assert_eq!(count(123), 16);
        assert_eq!(count(120), 16);
    }

    #[test]
    fn default_pressure_profile_matches_the_tuned_values() {
        let pressure = PressureSettings::default();
        assert_eq!(pressure.curve, 34);
        assert_eq!(pressure.s_curve, -100);
        assert_eq!(pressure.onset_fade_ms, 10);
        assert_eq!(pressure.velocity_window_ms, 5);
        assert_eq!(pressure.hysteresis, 80);
        assert_eq!(pressure.smoothing, 150);
        assert_eq!(pressure.baseline_rate, 20);
        assert_eq!(pressure.dead_zone, 15);
        assert_eq!(pressure.release_tune, 100);
        assert_eq!(pressure.slew_amount, 60);
        assert_eq!(pressure.adaptation_time_ms, 250);
        assert_eq!(pressure.pressure_sensitivity, 60);
        assert_eq!(pressure.analysis_window_ms, 80);
    }

    #[test]
    fn curve_and_s_curve_shape_the_response() {
        assert!(apply_curve(0.25, 100, 0) > 0.25);
        assert!(apply_curve(0.25, -100, 0) < 0.25);
        assert!((apply_curve(0.0, 100, 0) - 0.0).abs() < f32::EPSILON);
        assert!((apply_curve(1.0, -100, 0) - 1.0).abs() < f32::EPSILON);
        // A positive S-curve darkens the lower half and lifts the upper half.
        assert!(apply_curve(0.25, 0, 100) < 0.25);
        assert!(apply_curve(0.75, 0, 100) > 0.75);
        assert!(apply_curve(0.25, 0, -100) > 0.25);
        assert!(apply_curve(0.75, 0, -100) < 0.75);
    }

    #[test]
    fn baseline_tracks_idle_pressure() {
        let mut keyboard = Keyboard::new();
        keyboard.set_pressure_settings(PressureSettings {
            baseline_rate: 100,
            ..PressureSettings::default()
        });
        let start = at(0);
        for step in 1..=20 {
            let _ = keyboard.sample(0, 40, start + Duration::from_millis(step));
        }
        assert!(keyboard.baseline > 0);
    }

    #[test]
    fn a_held_pad_must_be_released_before_it_can_retrigger() {
        let mut keyboard = Keyboard::new();
        let start = at(0);
        let _ = press(&mut keyboard, 12, 1200, start);
        // Layout/root changes release the note but the pad may still be down.
        let _ = keyboard.release_all();
        let messages = keyboard.sample(12, 2000, start + Duration::from_millis(40));
        assert!(
            messages
                .iter()
                .all(|message| message.bytes[0] & 0xf0 != 0x90)
        );
        // Dropping below onset re-arms it.
        let _ = keyboard.sample(12, 0, start + Duration::from_millis(50));
        let mut messages = keyboard.sample(12, 1200, start + Duration::from_millis(60));
        messages.extend(keyboard.tick(start + Duration::from_millis(80)));
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x90)
        );
    }

    #[test]
    fn fast_taps_still_produce_a_short_note() {
        let mut keyboard = Keyboard::new();
        keyboard.set_pressure_settings(PressureSettings {
            velocity_window_ms: 20,
            onset_fade_ms: 0,
            ..PressureSettings::default()
        });
        let start = at(0);
        let mut messages = keyboard.sample(12, 1200, start);
        // Released before the velocity window completes.
        messages.extend(keyboard.sample(12, 0, start + Duration::from_millis(6)));
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x90)
        );
        assert!(
            messages
                .iter()
                .any(|message| message.bytes[0] & 0xf0 == 0x80)
        );
    }
}
