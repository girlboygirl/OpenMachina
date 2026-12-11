//! Reusable MK3 live-surface engine.
//!
//! Pages:
//! - Channel: configured selected-track volume, pan and send slots.
//! - Device: eight parameters of the selected device. `Device On` is excluded
//!   from the encoders and moved to the `d8` button.
//! - Mixer: a bank of track volumes. The master wheel moves focus by
//!   `wheel_step`; the left/right arrows move by `arrow_step`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use mk3_ableton::{AbletonCommand, AbletonState, DeviceState, ParameterState};
use mk3_audio::AudioState;
use mk3_display::Canvas;
use mk3_hardware::{DeviceEvent, Mk3Display, Mk3Hid, Mk3Lock};
use mk3_midi::keyboard::note_label;
use mk3_midi::{ControlTracker, InputEvent, MidiMessage};
use mk3_palette as palette;
use mk3_protocol::{
    ColorRgb, ControllerConfig, DISPLAY_WIDTH, DisplayFormat, DisplayId, blank_button_leds,
    set_named_button_led,
};

use crate::bridge::AbletonBridge;
use crate::config::{ChannelAction, LiveConfig, LivePageKind, MAX_SEND_INDEX};
use crate::keyboard::{KeyboardController, KeyboardPrefsSink};
use crate::status::{LiveSnapshot, LiveStatusSink};

const BG: u16 = palette::BG.rgb565();
const PANEL: u16 = palette::PANEL.rgb565();
const BORDER: u16 = palette::LINE.rgb565();
const WHITE: u16 = palette::TEXT.rgb565();
const GRAY: u16 = palette::MUTED.rgb565();
const DIM: u16 = palette::DIM.rgb565();
const GREEN: u16 = palette::GOOD.rgb565();
const CYAN: u16 = palette::ACCENT_ALT.rgb565();
const YELLOW: u16 = palette::WARN.rgb565();
const RED: u16 = palette::BAD.rgb565();

const VOLUME_STEP: f64 = 0.001;
const PAN_STEP: f64 = 0.002;
const SEND_STEP: f64 = 0.001;
const PARAMETER_STEP: f64 = 0.002;
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);
const STATUS_INTERVAL: Duration = Duration::from_millis(500);
const DISPLAY_RETRY: Duration = Duration::from_secs(1);
const LED_RETRY: Duration = Duration::from_secs(1);
// Metering screens render at 60 fps now that track meters arrive at ~60 Hz.
const METER_FPS: u32 = 60;
const ENCODER_CELLS: usize = 8;
const PAGE_LED_DIM: u8 = 4;
const NAV_LED_DIM: u8 = 4;
const SELECTION_HOLD: Duration = Duration::from_millis(500);
const DEVICE_TOGGLE_HOLD: Duration = Duration::from_millis(500);

/// Live mixer-volume fader positions for -70 dB through +6 dB in 1 dB steps.
/// Derived from Live's own `M4L.api.dB2Value` table, inverted into fader positions.
fn fader_steps() -> &'static [f32] {
    static STEPS: OnceLock<Vec<f32>> = OnceLock::new();
    STEPS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../design/volume.json")).unwrap_or_default()
    })
}

/// Colours used for the addressed group buttons and clip pads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedColors {
    pub group_active: ColorRgb,
    pub group_inactive: ColorRgb,
    pub pad_playing: ColorRgb,
    pub pad_recording: ColorRgb,
    pub pad_loaded: ColorRgb,
}

impl Default for LedColors {
    fn default() -> Self {
        Self {
            group_active: ColorRgb::new(0, 255, 0),
            group_inactive: ColorRgb::new(0, 40, 0),
            pad_playing: ColorRgb::new(0, 255, 48),
            pad_recording: ColorRgb::new(255, 48, 56),
            pad_loaded: ColorRgb::new(255, 128, 48),
        }
    }
}

/// Options for one live-surface run.
#[derive(Clone)]
pub struct RunOptions {
    pub fps: u32,
    pub no_display: bool,
    pub font: Option<Arc<DisplayFont>>,
    pub stop: Arc<std::sync::atomic::AtomicBool>,
    pub max_duration: Option<Duration>,
    pub audio_state: Option<Arc<Mutex<AudioState>>>,
    pub led_colors: Arc<Mutex<LedColors>>,
    pub on_status: Option<LiveStatusSink>,
    pub keyboard_output: Option<String>,
    pub keyboard_prefs: Option<KeyboardPrefsSink>,
}

/// Display font that can be swapped while the live surface runs.
pub struct DisplayFont {
    bytes: Mutex<Option<Vec<u8>>>,
    generation: AtomicU64,
}

impl DisplayFont {
    pub fn new(bytes: Option<Vec<u8>>) -> Arc<Self> {
        Arc::new(Self {
            bytes: Mutex::new(bytes),
            generation: AtomicU64::new(0),
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        self.bytes.lock().ok().and_then(|bytes| bytes.clone())
    }

    pub fn set(&self, bytes: Option<Vec<u8>>) {
        if let Ok(mut slot) = self.bytes.lock() {
            *slot = bytes;
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            fps: 30,
            no_display: false,
            font: None,
            stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            max_duration: None,
            audio_state: None,
            led_colors: Arc::new(Mutex::new(LedColors::default())),
            on_status: None,
            keyboard_output: None,
            keyboard_prefs: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixerScreen {
    Tracks,
    Levels,
    Spectrum,
}

impl MixerScreen {
    fn next(self) -> Self {
        match self {
            Self::Tracks => Self::Levels,
            Self::Levels => Self::Spectrum,
            Self::Spectrum => Self::Tracks,
        }
    }
}

#[derive(Clone, Copy)]
struct SelectionHold {
    track: i32,
    until: Instant,
}

#[derive(Clone, Copy)]
struct DeviceToggleHold {
    track: i32,
    device: usize,
    enabled: bool,
    until: Instant,
}

struct ViewState {
    page: LivePageKind,
    mixer_screen: MixerScreen,
    device: usize,
    bank_start: usize,
    focus: usize,
    selection_hold: Option<SelectionHold>,
    device_toggle_hold: Option<DeviceToggleHold>,
}

impl ViewState {
    fn new(live: &LiveConfig) -> Self {
        Self {
            page: live.default_kind(),
            mixer_screen: MixerScreen::Tracks,
            device: 0,
            bank_start: 0,
            focus: 0,
            selection_hold: None,
            device_toggle_hold: None,
        }
    }

    fn sync_to_track(&mut self, track: i32, bank_size: usize) {
        if track >= 0 {
            self.focus = track as usize;
            self.bank_start = (self.focus / bank_size) * bank_size;
        }
    }

    fn enter(&mut self, page: LivePageKind, live: &LiveConfig, state: &AbletonState) {
        if live.has_page(page) {
            self.page = page;
            if page == LivePageKind::Mixer {
                self.mixer_screen = MixerScreen::Tracks;
            }
            self.sync_to_track(state.selected_track, live.mixer_bank_size);
        }
    }
}

#[derive(Default)]
struct PendingMixer {
    track: Option<usize>,
    device: Option<usize>,
    volume: f64,
    pan: f64,
    sends: [f64; MAX_SEND_INDEX],
    parameters: [f64; ENCODER_CELLS],
    track_volumes: BTreeMap<usize, f64>,
}

impl PendingMixer {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn clear_selected(&mut self) {
        self.track = None;
        self.volume = 0.0;
        self.pan = 0.0;
        self.sends = [0.0; MAX_SEND_INDEX];
        self.clear_parameters();
    }

    fn clear_parameters(&mut self) {
        self.device = None;
        self.parameters = [0.0; ENCODER_CELLS];
    }
}

fn reconcile_selection(
    state: &AbletonState,
    next: &mut AbletonState,
    hold: &mut Option<SelectionHold>,
    now: Instant,
) {
    let Some(active) = *hold else {
        return;
    };
    if next.selected_track == active.track {
        *hold = None;
        return;
    }
    if now < active.until {
        next.selected_track = state.selected_track;
        next.devices = state.devices.clone();
    } else {
        *hold = None;
    }
}

fn reconcile_device_toggle(
    next: &mut AbletonState,
    hold: &mut Option<DeviceToggleHold>,
    now: Instant,
) {
    let Some(active) = *hold else {
        return;
    };
    if next.selected_track != active.track {
        *hold = None;
        return;
    }
    let Some(device) = next.devices.get(active.device) else {
        *hold = None;
        return;
    };
    let Some(parameter) = device
        .parameters
        .iter()
        .find(|parameter| parameter.name == "Device On")
    else {
        *hold = None;
        return;
    };
    let remote_enabled = parameter.value >= 0.5;
    if remote_enabled == active.enabled {
        *hold = None;
        return;
    }
    if now < active.until {
        if let Some(parameter) = next.devices.get_mut(active.device).and_then(|device| {
            device
                .parameters
                .iter_mut()
                .find(|parameter| parameter.name == "Device On")
        }) {
            parameter.value = if active.enabled { 1.0 } else { 0.0 };
        }
    } else {
        *hold = None;
    }
}

fn build_canvases(font: Option<&DisplayFont>) -> Result<(Canvas, Canvas)> {
    let Some(bytes) = font.and_then(DisplayFont::bytes) else {
        return Ok((Canvas::mk3(), Canvas::mk3()));
    };
    let left =
        Canvas::mk3_with_font(&bytes).map_err(|_| anyhow::anyhow!("invalid display font"))?;
    let right =
        Canvas::mk3_with_font(&bytes).map_err(|_| anyhow::anyhow!("invalid display font"))?;
    Ok((left, right))
}

pub fn run(bridge: Arc<dyn AbletonBridge>, live: LiveConfig, options: RunOptions) -> Result<()> {
    live.validate()?;
    let _lock = Mk3Lock::acquire()?;
    let config = ControllerConfig::load_embedded()?;
    let hid = Mk3Hid::open().context("Maschine MK3 HID collection not found")?;
    let reader = hid.spawn_reader(config.clone(), options.stop.clone())?;
    let mut leds_ok = true;
    let mut last_led_attempt = Instant::now() - LED_RETRY;
    let mut last_error: Option<String> = None;

    let mut display = if options.no_display {
        None
    } else {
        match Mk3Display::open() {
            Ok(display) => Some(display),
            Err(error) => {
                last_error = Some(format!("Display unavailable: {error:#}"));
                None
            }
        }
    };
    let mut last_display_attempt = Instant::now();
    let mut font_generation = options
        .font
        .as_ref()
        .map(|font| font.generation())
        .unwrap_or(0);
    let (mut left, mut right) = build_canvases(options.font.as_deref())?;

    let mut state = AbletonState::default();
    let mut have_state = false;
    let mut hardware_connected = true;
    let mut view = ViewState::new(&live);
    let mut keyboard = KeyboardController::new(
        options.keyboard_output.clone(),
        live.keyboard.clone(),
        options.keyboard_prefs.clone(),
    );
    let mut last_selected_track = i32::MIN;
    let mut last_encoder = Instant::now() - Duration::from_secs(1);
    let mut pending = PendingMixer::default();
    let mut last_flush = Instant::now();
    let mut tracker = ControlTracker::new();
    let mut last_render = Instant::now() - Duration::from_secs(1);
    let started = Instant::now();
    let mut last_status = Instant::now() - STATUS_INTERVAL;
    let mut fatal_error: Option<anyhow::Error> = None;

    publish_status(
        &options,
        &live,
        &view,
        &state,
        have_state,
        hardware_connected,
        &keyboard,
        last_error.as_deref(),
    );

    loop {
        if options.stop.load(Ordering::Relaxed) {
            break;
        }
        if let Some(max_duration) = options.max_duration
            && started.elapsed() >= max_duration
        {
            break;
        }

        if let Some(mut next) = bridge.take_state() {
            let now = Instant::now();
            reconcile_selection(&state, &mut next, &mut view.selection_hold, now);
            reconcile_device_toggle(&mut next, &mut view.device_toggle_hold, now);
            let preserve = last_encoder.elapsed() < Duration::from_millis(400)
                && next.selected_track == state.selected_track;
            let local_track = state.selected_track().cloned();
            let local_volumes: Vec<f64> = state.tracks.iter().map(|track| track.volume).collect();
            let local_devices = state.devices.clone();

            if preserve {
                for (index, volume) in local_volumes.iter().enumerate() {
                    if let Some(track) = next.tracks.get_mut(index) {
                        track.volume = *volume;
                    }
                }
                if let Some(local) = local_track
                    && let Some(track) = next.tracks.get_mut(state.selected_track as usize)
                {
                    track.pan = local.pan;
                    track.sends = local.sends;
                }
                if !local_devices.is_empty() {
                    next.devices = local_devices;
                }
            }

            state = next;
            if !have_state {
                have_state = true;
                view.sync_to_track(state.selected_track, live.mixer_bank_size);
            }
            if view.device >= state.devices.len() {
                view.device = state.devices.len().saturating_sub(1);
            }
            if last_selected_track != state.selected_track {
                last_selected_track = state.selected_track;
                view.sync_to_track(state.selected_track, live.mixer_bank_size);
            }
            let keyboard_messages = keyboard.sync_state(&state);
            send_keyboard(&mut keyboard, keyboard_messages, &mut last_error);
            if let Some(error) = keyboard.error().map(str::to_string) {
                last_error = Some(error);
            }
        }

        if have_state && let Some(values) = bridge.take_meters() {
            state.apply_meters(&values);
        }

        while let Ok(event) = reader.events.try_recv() {
            match event {
                DeviceEvent::Connected => {
                    hardware_connected = true;
                    last_error = None;
                }
                DeviceEvent::Controls(frame) => {
                    for input in tracker.update_controls(&frame) {
                        if handle_keyboard(&mut keyboard, &input, &mut last_error) {
                            continue;
                        }
                        if matches!(&input, InputEvent::Encoder { .. }) {
                            last_encoder = Instant::now();
                        }
                        handle_input(
                            bridge.as_ref(),
                            &live,
                            &mut state,
                            &mut pending,
                            &mut view,
                            input,
                        )?;
                    }
                }
                DeviceEvent::Pads(report) => {
                    for input in tracker.update_pads(&report) {
                        if handle_keyboard(&mut keyboard, &input, &mut last_error) {
                            continue;
                        }
                        handle_input(
                            bridge.as_ref(),
                            &live,
                            &mut state,
                            &mut pending,
                            &mut view,
                            input,
                        )?;
                    }
                }
                DeviceEvent::Disconnected(error) => {
                    hardware_connected = false;
                    last_error = Some(format!("MK3 disconnected: {error}"));
                    fatal_error = Some(anyhow::anyhow!("MK3 disconnected: {error}"));
                    break;
                }
                DeviceEvent::Error(error) => {
                    last_error = Some(format!("MK3 input error: {error}"));
                }
            }
        }
        if reader.finished() {
            fatal_error = Some(anyhow::anyhow!("MK3 input reader stopped"));
        }
        if fatal_error.is_some() {
            break;
        }

        let keyboard_messages = keyboard.tick(Instant::now());
        send_keyboard(&mut keyboard, keyboard_messages, &mut last_error);

        if last_flush.elapsed() >= FLUSH_INTERVAL {
            flush_mixer(bridge.as_ref(), &mut pending, &state, &live, &view)?;
            last_flush = Instant::now();
        }

        let render_fps = if view.page == LivePageKind::Mixer {
            METER_FPS
        } else {
            options.fps.max(1)
        };
        let render_period = Duration::from_secs_f32(1.0 / render_fps as f32);
        if last_render.elapsed() >= render_period {
            last_render = Instant::now();
            if let Some(font) = options.font.as_ref() {
                let generation = font.generation();
                if generation != font_generation {
                    let (mut next_left, mut next_right) = build_canvases(Some(font.as_ref()))?;
                    next_left.invalidate();
                    next_right.invalidate();
                    left = next_left;
                    right = next_right;
                    font_generation = generation;
                }
            }
            if display.is_none()
                && !options.no_display
                && last_display_attempt.elapsed() >= DISPLAY_RETRY
            {
                last_display_attempt = Instant::now();
                match Mk3Display::open() {
                    Ok(reconnected) => {
                        display = Some(reconnected);
                        left.invalidate();
                        right.invalidate();
                        last_error = None;
                    }
                    Err(error) => {
                        last_error = Some(format!("Display unavailable: {error:#}"));
                    }
                }
            }
            let audio = options
                .audio_state
                .as_ref()
                .and_then(|audio| audio.lock().ok().map(|guard| guard.clone()));
            draw_state(
                &mut left,
                &mut right,
                &state,
                &view,
                have_state,
                &live,
                audio.as_ref(),
                &keyboard,
            );
            if let Some(active) = display.as_ref() {
                let result = send_updates(active, DisplayId::Left, &mut left)
                    .and_then(|_| send_updates(active, DisplayId::Right, &mut right));
                if let Err(error) = result {
                    last_error = Some(format!("Display lost: {error:#}"));
                    display = None;
                    last_display_attempt = Instant::now();
                }
            }
            if leds_ok || last_led_attempt.elapsed() >= LED_RETRY {
                let led_colors = options
                    .led_colors
                    .lock()
                    .map(|colors| *colors)
                    .unwrap_or_default();
                let blink = (started.elapsed().as_millis() / 500) % 2 == 0;
                if let Err(error) = update_leds(
                    &hid, &config, &state, have_state, &view, &live, led_colors, &keyboard, blink,
                ) {
                    last_error = Some(format!("LED update failed: {error:#}"));
                    leds_ok = false;
                    last_led_attempt = Instant::now();
                } else {
                    leds_ok = true;
                }
            }
        }

        let status_interval = if keyboard.active() {
            Duration::from_millis(33)
        } else {
            STATUS_INTERVAL
        };
        if last_status.elapsed() >= status_interval {
            last_status = Instant::now();
            publish_status(
                &options,
                &live,
                &view,
                &state,
                have_state,
                hardware_connected,
                &keyboard,
                last_error.as_deref(),
            );
        }

        std::thread::sleep(Duration::from_millis(5));
    }
    flush_mixer(bridge.as_ref(), &mut pending, &state, &live, &view)?;
    let keyboard_messages = keyboard.shutdown();
    send_keyboard(&mut keyboard, keyboard_messages, &mut last_error);
    // Do not leave transport/group/pad LEDs stuck on after the process exits.
    let led_colors = options
        .led_colors
        .lock()
        .map(|colors| *colors)
        .unwrap_or_default();
    let _ = update_leds(
        &hid,
        &config,
        &AbletonState::default(),
        false,
        &ViewState::new(&live),
        &live,
        led_colors,
        &keyboard,
        false,
    );
    if let Some(sink) = &options.on_status {
        let mut snapshot = LiveSnapshot::stopped();
        snapshot.error = last_error.clone();
        sink(snapshot);
    }
    if let Some(error) = fatal_error {
        return Err(error);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn publish_status(
    options: &RunOptions,
    live: &LiveConfig,
    view: &ViewState,
    state: &AbletonState,
    have_state: bool,
    hardware_connected: bool,
    keyboard: &KeyboardController,
    error: Option<&str>,
) {
    let Some(sink) = &options.on_status else {
        return;
    };
    let track = state.selected_track();
    let device = state.devices.get(view.device);
    let (page_position, page_count) = live.page_position(view.page);
    sink(LiveSnapshot {
        running: true,
        hardware_connected,
        ableton_connected: have_state,
        page: view.page,
        page_name: live.page_name(view.page).to_string(),
        page_position,
        page_count,
        track_index: track.map(|_| state.selected_track.max(0) as usize),
        track_name: track.map(|track| track.name.clone()),
        bank_start: view.bank_start,
        focus: view.focus,
        device_index: view.device,
        device_name: device.map(|device| device.name.clone()),
        keyboard: Some(keyboard.snapshot()),
        error: error.map(str::to_string),
    });
}

/// Run the keyboard interceptor and forward any messages it produced.
///
/// Returns true when the event belonged to keyboard mode and the page handler
/// must not see it. MIDI failures are reported but never stop the surface.
fn handle_keyboard(
    keyboard: &mut KeyboardController,
    input: &InputEvent,
    last_error: &mut Option<String>,
) -> bool {
    let Some(messages) = keyboard.handle(input) else {
        return false;
    };
    send_keyboard(keyboard, messages, last_error);
    true
}

fn send_keyboard(
    keyboard: &mut KeyboardController,
    messages: Vec<MidiMessage>,
    last_error: &mut Option<String>,
) {
    for message in messages {
        if let Err(error) = keyboard.send(message) {
            *last_error = Some(format!("{error:#}"));
            break;
        }
    }
}

fn handle_input(
    bridge: &dyn AbletonBridge,
    live: &LiveConfig,
    state: &mut AbletonState,
    pending: &mut PendingMixer,
    view: &mut ViewState,
    input: InputEvent,
) -> Result<()> {
    match input {
        InputEvent::Button { name, pressed } if pressed => {
            if name == "mixer" {
                pending.clear();
                if view.page == LivePageKind::Mixer {
                    view.mixer_screen = view.mixer_screen.next();
                } else {
                    view.enter(LivePageKind::Mixer, live, state);
                }
            } else if name == "plugin" {
                pending.clear();
                view.enter(LivePageKind::Device, live, state);
            } else if name == "channelMidi" {
                pending.clear();
                view.enter(LivePageKind::Channel, live, state);
            } else if name == "play" {
                bridge.send(AbletonCommand::Play)?;
            } else if name == "stop" {
                bridge.send(AbletonCommand::Stop)?;
            } else if name == "recCountIn" {
                bridge.send(AbletonCommand::Record { enabled: None })?;
            } else if name == "muteChoke" {
                let Some(track) = state.selected_track() else {
                    return Ok(());
                };
                let muted = !track.mute;
                bridge.send(AbletonCommand::SetMute { value: muted })?;
                if let Some(track) = state.tracks.get_mut(state.selected_track.max(0) as usize) {
                    track.mute = muted;
                }
            } else if name == "solo" {
                let Some(track) = state.selected_track() else {
                    return Ok(());
                };
                let solo = !track.solo;
                bridge.send(AbletonCommand::SetSolo { value: solo })?;
                if let Some(track) = state.tracks.get_mut(state.selected_track.max(0) as usize) {
                    track.solo = solo;
                }
            } else if let Some(index) = name
                .strip_prefix('g')
                .and_then(|value| value.parse::<usize>().ok())
            {
                pending.clear();
                let track = if view.page == LivePageKind::Mixer {
                    view.bank_start + index.saturating_sub(1)
                } else {
                    index.saturating_sub(1)
                };
                select_track(bridge, live, state, view, track)?;
            } else if name == "arrowLeft" || name == "arrowRight" {
                pending.clear();
                if view.page == LivePageKind::Mixer {
                    let step = if name == "arrowRight" {
                        live.arrow_step as i32
                    } else {
                        -(live.arrow_step as i32)
                    };
                    let bank_size = live.mixer_bank_size;
                    let max_bank = state.tracks.len().saturating_sub(1) / bank_size * bank_size;
                    let next = (view.bank_start as i32 + step).clamp(0, max_bank as i32) as usize;
                    view.bank_start = next;
                    view.focus = next;
                    select_track(bridge, live, state, view, next)?;
                } else {
                    let step = if name == "arrowRight" { 1 } else { -1 };
                    let next = (state.selected_track + step)
                        .clamp(0, state.tracks.len().saturating_sub(1) as i32)
                        as usize;
                    select_track(bridge, live, state, view, next)?;
                }
            } else if name == "d1" {
                pending.clear_parameters();
                view.device = view.device.saturating_sub(1);
            } else if name == "d2" {
                pending.clear_parameters();
                view.device = view
                    .device
                    .saturating_add(1)
                    .min(state.devices.len().saturating_sub(1));
            } else if name == "d8" {
                let track = state.selected_track;
                let device_index = view.device;
                let Some(device) = state.devices.get_mut(device_index) else {
                    return Ok(());
                };
                let Some(parameter) = device
                    .parameters
                    .iter_mut()
                    .find(|parameter| parameter.name == "Device On")
                else {
                    return Ok(());
                };
                let enabled = parameter.value < 0.5;
                bridge.send(AbletonCommand::SetDeviceOn {
                    device: device_index,
                    enabled,
                })?;
                parameter.value = if enabled { 1.0 } else { 0.0 };
                view.device_toggle_hold = Some(DeviceToggleHold {
                    track,
                    device: device_index,
                    enabled,
                    until: Instant::now() + DEVICE_TOGGLE_HOLD,
                });
            } else if name == "scene" {
                if let Ok(scene) = usize::try_from(state.selected_scene) {
                    bridge.send(AbletonCommand::LaunchScene { scene })?;
                }
            }
        }
        InputEvent::Pad { pad, pressed, .. } if pressed => {
            if let Ok(track) = usize::try_from(state.selected_track) {
                bridge.send(AbletonCommand::LaunchClip {
                    track,
                    slot: pad as usize,
                })?;
            }
        }
        InputEvent::Encoder {
            name,
            delta,
            absolute: _,
        } if delta != 0 => {
            handle_encoder(bridge, live, state, pending, view, &name, delta)?;
        }
        _ => {}
    }
    Ok(())
}

fn handle_encoder(
    bridge: &dyn AbletonBridge,
    live: &LiveConfig,
    state: &mut AbletonState,
    pending: &mut PendingMixer,
    view: &mut ViewState,
    name: &str,
    delta: i16,
) -> Result<()> {
    if name == "master" {
        pending.clear();
        let count = state.tracks.len();
        if count == 0 {
            return Ok(());
        }
        if view.page == LivePageKind::Mixer {
            let next = (view.focus as i32 + i32::from(delta) * live.wheel_step)
                .clamp(0, count as i32 - 1) as usize;
            view.focus = next;
            view.bank_start = (next / live.mixer_bank_size) * live.mixer_bank_size;
            select_track(bridge, live, state, view, next)?;
        } else {
            let next =
                (state.selected_track + i32::from(delta)).clamp(0, count as i32 - 1) as usize;
            select_track(bridge, live, state, view, next)?;
        }
        return Ok(());
    }

    let Some(encoder) = encoder_index(name) else {
        return Ok(());
    };

    match view.page {
        LivePageKind::Channel => {
            let Some(track_index) = usize::try_from(state.selected_track).ok() else {
                return Ok(());
            };
            if state.tracks.get(track_index).is_none() {
                return Ok(());
            }
            let Some(slot) = live.channel_slot(encoder) else {
                return Ok(());
            };
            let delta = f64::from(delta);
            pending.track = Some(track_index);
            match slot.action {
                ChannelAction::Volume => {
                    let step = delta * VOLUME_STEP;
                    pending.volume += step;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.volume = (track.volume + step).clamp(0.0, 1.0);
                    }
                }
                ChannelAction::Pan => {
                    let step = delta * PAN_STEP;
                    pending.pan += step;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.pan = (track.pan + step).clamp(-1.0, 1.0);
                    }
                }
                ChannelAction::Send { index } => {
                    if index < pending.sends.len() {
                        let step = delta * SEND_STEP;
                        if let Some(track) = state.tracks.get_mut(track_index)
                            && let Some(parameter) = track.sends.get_mut(index)
                        {
                            pending.sends[index] += step;
                            *parameter = (*parameter + step).clamp(0.0, 1.0);
                        }
                    }
                }
                ChannelAction::Disabled => {}
            }
        }
        LivePageKind::Device => {
            let Some(track_index) = usize::try_from(state.selected_track).ok() else {
                return Ok(());
            };
            if state.tracks.get(track_index).is_none() {
                return Ok(());
            }
            let Some(device) = state.devices.get_mut(view.device) else {
                return Ok(());
            };
            let indices = filtered_parameter_indices(device, live);
            let Some(original_index) = indices.get(encoder).copied() else {
                return Ok(());
            };
            let Some(parameter) = device.parameters.get_mut(original_index) else {
                return Ok(());
            };
            let step = f64::from(delta) * PARAMETER_STEP;
            pending.track = Some(track_index);
            pending.device = Some(view.device);
            pending.parameters[encoder] += step;
            let range = parameter.max - parameter.min;
            let normalized = if range.abs() > f64::EPSILON {
                (parameter.value - parameter.min) / range
            } else {
                0.0
            };
            let next = (normalized + step).clamp(0.0, 1.0);
            parameter.value = parameter.min + next * range;
        }
        LivePageKind::Mixer => {
            if encoder >= live.mixer_bank_size {
                return Ok(());
            }
            let track = view.bank_start + encoder;
            let Some(parameter) = state.tracks.get_mut(track) else {
                return Ok(());
            };
            let step = f64::from(delta) * VOLUME_STEP;
            *pending.track_volumes.entry(track).or_insert(0.0) += step;
            parameter.volume = (parameter.volume + step).clamp(0.0, 1.0);
        }
    }
    Ok(())
}

fn select_track(
    bridge: &dyn AbletonBridge,
    live: &LiveConfig,
    state: &mut AbletonState,
    view: &mut ViewState,
    track: usize,
) -> Result<()> {
    if state.tracks.is_empty() {
        return Ok(());
    }
    let track = track.min(state.tracks.len() - 1);
    bridge.send(AbletonCommand::SelectTrack { index: track })?;
    state.selected_track = track as i32;
    view.focus = track;
    view.bank_start = (track / live.mixer_bank_size) * live.mixer_bank_size;
    view.selection_hold = Some(SelectionHold {
        track: track as i32,
        until: Instant::now() + SELECTION_HOLD,
    });
    Ok(())
}

fn flush_mixer(
    bridge: &dyn AbletonBridge,
    pending: &mut PendingMixer,
    state: &AbletonState,
    live: &LiveConfig,
    view: &ViewState,
) -> Result<()> {
    if let Some(pending_track) = pending.track {
        let selected = usize::try_from(state.selected_track).ok();
        if selected != Some(pending_track) {
            pending.clear_selected();
        } else {
            if pending.volume.abs() > 1.0e-12 {
                bridge.send(AbletonCommand::AdjustVolume {
                    delta: pending.volume,
                })?;
                pending.volume = 0.0;
            }
            if pending.pan.abs() > 1.0e-12 {
                bridge.send(AbletonCommand::AdjustPan { delta: pending.pan })?;
                pending.pan = 0.0;
            }
            for index in 0..pending.sends.len() {
                let delta = pending.sends[index];
                if delta.abs() > 1.0e-12 {
                    bridge.send(AbletonCommand::AdjustSend { index, delta })?;
                    pending.sends[index] = 0.0;
                }
            }
        }
    }

    let keys: Vec<usize> = pending.track_volumes.keys().copied().collect();
    for track in keys {
        let delta = pending.track_volumes.remove(&track).unwrap_or(0.0);
        if delta.abs() > 1.0e-12 {
            bridge.send(AbletonCommand::AdjustTrackVolume { track, delta })?;
        }
    }

    if pending.device == Some(view.device) {
        if let Some(device) = state.devices.get(view.device) {
            let indices = filtered_parameter_indices(device, live);
            for encoder in 0..pending.parameters.len() {
                let delta = pending.parameters[encoder];
                if delta.abs() > 1.0e-12 {
                    if let Some(original_index) = indices.get(encoder).copied() {
                        bridge.send(AbletonCommand::AdjustDeviceParameter {
                            device: view.device,
                            parameter: original_index,
                            delta,
                        })?;
                    }
                    pending.parameters[encoder] = 0.0;
                }
            }
        }
    } else if pending.device.is_some() {
        pending.clear_parameters();
    }

    Ok(())
}

fn encoder_index(name: &str) -> Option<usize> {
    name.strip_prefix('k')
        .and_then(|value| value.parse::<usize>().ok())
        .and_then(|value| value.checked_sub(1))
        .filter(|index| *index < ENCODER_CELLS)
}

fn filtered_parameter_indices(device: &DeviceState, live: &LiveConfig) -> Vec<usize> {
    device
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, parameter)| !live.skip_parameter(&parameter.name))
        .map(|(index, _)| index)
        .collect()
}

fn normalized_parameter(parameter: &ParameterState) -> f32 {
    let range = parameter.max - parameter.min;
    if range.abs() <= f64::EPSILON {
        0.0
    } else {
        ((parameter.value - parameter.min) / range).clamp(0.0, 1.0) as f32
    }
}

fn set_led_slot(buttons: &mut [u8; mk3_protocol::BUTTON_LED_SLOTS], addr: usize, value: u8) {
    if (1..=buttons.len()).contains(&addr) {
        buttons[addr - 1] = value;
    }
}

#[allow(clippy::too_many_arguments)]
fn update_leds(
    hid: &Mk3Hid,
    config: &ControllerConfig,
    state: &AbletonState,
    have_state: bool,
    view: &ViewState,
    live: &LiveConfig,
    led_colors: LedColors,
    keyboard: &KeyboardController,
    blink: bool,
) -> Result<()> {
    let buttons = build_button_leds(
        config, state, have_state, view, live, led_colors, keyboard, blink,
    )?;
    hid.set_button_leds(&buttons)?;

    let red = config.nearest_palette_index(led_colors.pad_recording);
    let amber = config.nearest_palette_index(led_colors.pad_loaded);
    let green = config.nearest_palette_index(led_colors.pad_playing);

    let mut pads = [0u8; mk3_protocol::PAD_COUNT];
    if keyboard.active() {
        let root = palette_level(config, led_colors.group_active, 3);
        let key = palette_level(config, led_colors.group_inactive, 1);
        let root_class = keyboard.root_note() % 12;
        for (pad, led) in pads.iter_mut().enumerate() {
            let note = keyboard.note_for_pad(pad as u8);
            let is_root = note % 12 == root_class;
            *led = match keyboard.pad_level(pad as u8) {
                Some(_) if is_root => root,
                Some(level) => {
                    let brightness = (1 + u16::from(level) * 2 / 127).min(3) as u8;
                    palette_level(config, led_colors.group_active, brightness)
                }
                None if is_root => root,
                None => key,
            };
        }
    } else if have_state && let Some(track) = state.selected_track() {
        for (slot, clip) in track.clips.iter().take(pads.len()).enumerate() {
            pads[slot] = if clip.is_playing {
                green
            } else if clip.is_recording {
                red
            } else if clip.has_clip {
                amber
            } else {
                0
            };
        }
    }
    hid.set_pad_leds(&[0u8; mk3_protocol::TOUCHSTRIP_LED_COUNT], &pads)?;
    Ok(())
}

/// Pick one of the four brightness steps in a palette hue block.
fn palette_level(config: &ControllerConfig, color: ColorRgb, level: u8) -> u8 {
    let base = config.nearest_palette_index(color) & !3;
    base + level.min(3)
}

#[allow(clippy::too_many_arguments)]
fn build_button_leds(
    config: &ControllerConfig,
    state: &AbletonState,
    have_state: bool,
    view: &ViewState,
    live: &LiveConfig,
    led_colors: LedColors,
    keyboard: &KeyboardController,
    blink: bool,
) -> Result<[u8; mk3_protocol::BUTTON_LED_SLOTS]> {
    let green = config.nearest_palette_index(led_colors.group_active);
    let green_dim = config.nearest_palette_index(led_colors.group_inactive);
    let mut buttons = blank_button_leds();

    let keyboard_led = if !keyboard.active() {
        PAGE_LED_DIM
    } else if keyboard.mpe() {
        if blink { 63 } else { 8 }
    } else if keyboard.layout() == mk3_midi::keyboard::KeyboardLayout::Scale {
        40
    } else {
        63
    };
    set_named_button_led(&mut buttons, config, "keyboard", keyboard_led)?;
    set_named_button_led(
        &mut buttons,
        config,
        "padMode",
        if keyboard.active() { 0 } else { 63 },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "settings",
        if keyboard.settings_open() {
            63
        } else if keyboard.active() {
            PAGE_LED_DIM
        } else {
            0
        },
    )?;

    // Page buttons stay dimly visible while another page is active.
    // Slot 4 is the physical Mixer LED; slot 2 is Plugin, slot 1 is Channel.
    let page_mixer = if view.page == LivePageKind::Mixer {
        63
    } else {
        PAGE_LED_DIM
    };
    let page_device = if view.page == LivePageKind::Device {
        63
    } else {
        PAGE_LED_DIM
    };
    let page_channel = if view.page == LivePageKind::Channel {
        63
    } else {
        PAGE_LED_DIM
    };
    set_led_slot(&mut buttons, 4, if have_state { page_mixer } else { 0 });
    set_led_slot(&mut buttons, 2, if have_state { page_device } else { 0 });
    set_led_slot(&mut buttons, 1, if have_state { page_channel } else { 0 });

    let device_count = state.devices.len();
    let has_device_on = state
        .devices
        .get(view.device)
        .map(|device| {
            device
                .parameters
                .iter()
                .any(|parameter| parameter.name == "Device On")
        })
        .unwrap_or(false);
    set_named_button_led(
        &mut buttons,
        config,
        "d1",
        if have_state && view.device > 0 {
            NAV_LED_DIM
        } else {
            0
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "d2",
        if have_state && view.device + 1 < device_count {
            NAV_LED_DIM
        } else {
            0
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "d8",
        if have_state && has_device_on {
            NAV_LED_DIM
        } else {
            0
        },
    )?;

    let (can_move_left, can_move_right) = if view.page == LivePageKind::Mixer {
        let max_bank =
            state.tracks.len().saturating_sub(1) / live.mixer_bank_size * live.mixer_bank_size;
        (view.bank_start > 0, view.bank_start < max_bank)
    } else {
        (
            have_state && state.selected_track > 0,
            have_state
                && !state.tracks.is_empty()
                && (state.selected_track + 1).max(0) < state.tracks.len() as i32,
        )
    };
    set_named_button_led(
        &mut buttons,
        config,
        "arrowLeft",
        if !have_state {
            0
        } else if can_move_left {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "arrowRight",
        if !have_state {
            0
        } else if can_move_right {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;

    set_named_button_led(
        &mut buttons,
        config,
        "play",
        if !have_state {
            0
        } else if state.playing {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "stop",
        if !have_state {
            0
        } else if !state.playing {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "recCountIn",
        if !have_state {
            0
        } else if state.recording {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;

    let selected_track = if have_state {
        state.selected_track()
    } else {
        None
    };
    let has_selected_track = selected_track.is_some();
    let muted = selected_track.map(|track| track.mute).unwrap_or(false);
    let soloed = selected_track.map(|track| track.solo).unwrap_or(false);
    set_named_button_led(
        &mut buttons,
        config,
        "muteChoke",
        if !has_selected_track {
            0
        } else if muted {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "solo",
        if !has_selected_track {
            0
        } else if soloed {
            63
        } else {
            PAGE_LED_DIM
        },
    )?;

    for index in 1..=8usize {
        let track_index = if view.page == LivePageKind::Mixer {
            view.bank_start + index - 1
        } else {
            index - 1
        };
        let available = have_state && track_index < state.tracks.len();
        let selected = available && state.selected_track == track_index as i32;
        let value = if selected {
            green
        } else if available {
            green_dim
        } else {
            0
        };
        set_named_button_led(&mut buttons, config, &format!("g{index}"), value)?;
    }

    set_named_button_led(
        &mut buttons,
        config,
        "scene",
        if have_state { PAGE_LED_DIM } else { 0 },
    )?;

    Ok(buttons)
}

fn send_updates(display: &Mk3Display, id: DisplayId, canvas: &mut Canvas) -> Result<()> {
    for rect in canvas.updates() {
        let pixels = canvas.rect_pixels(rect);
        display.send_frame(DisplayFormat::Legacy16, id, rect, &pixels)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_state(
    left: &mut Canvas,
    right: &mut Canvas,
    state: &AbletonState,
    view: &ViewState,
    have_state: bool,
    live: &LiveConfig,
    audio: Option<&AudioState>,
    keyboard: &KeyboardController,
) {
    left.clear(BG);
    right.clear(BG);
    left.fill_rect(0, 0, DISPLAY_WIDTH as i32, 44, PANEL);
    right.fill_rect(0, 0, DISPLAY_WIDTH as i32, 44, PANEL);

    if keyboard.active() {
        if keyboard.settings_open() {
            draw_keyboard_settings_screen(left, right, keyboard, have_state);
            let cells = keyboard_setting_cells(keyboard, Instant::now());
            let (left_cells, right_cells) = cells.split_at(4);
            draw_encoder_strip(left, left_cells, 4, 198);
            draw_encoder_strip(right, right_cells, 4, 198);
        } else {
            draw_keyboard_screen(left, right, keyboard, have_state);
            let cells = build_cells(state, view, live);
            let (left_cells, right_cells) = cells.split_at(4);
            draw_encoder_strip(left, left_cells, 4, 198);
            draw_encoder_strip(right, right_cells, 4, 198);
        }
        return;
    }

    let left_header = match (view.page, view.mixer_screen) {
        (LivePageKind::Mixer, MixerScreen::Levels) => "LOUDNESS",
        (LivePageKind::Mixer, MixerScreen::Spectrum) => "SPECTRUM L",
        _ => "OPENMACHINA LIVE",
    };
    left.draw_text(left_header, 16, 10, 3, WHITE);

    let title = match view.page {
        LivePageKind::Channel => live.page_name(LivePageKind::Channel).to_string(),
        LivePageKind::Device => format!(
            "{} {}/{}",
            live.page_name(LivePageKind::Device),
            view.device + 1,
            state.devices.len().max(1)
        ),
        LivePageKind::Mixer => match view.mixer_screen {
            MixerScreen::Tracks => {
                let end = (view.bank_start + live.mixer_bank_size)
                    .min(state.tracks.len())
                    .max(view.bank_start + 1);
                format!(
                    "{} {}-{}",
                    live.page_name(LivePageKind::Mixer),
                    view.bank_start + 1,
                    end
                )
            }
            MixerScreen::Levels => "SPECTRUM".to_string(),
            MixerScreen::Spectrum => "SPECTRUM R".to_string(),
        },
    };
    right.draw_text(&truncate(&title, 22), 16, 12, 2, WHITE);
    let (position, count) = live.page_position(view.page);
    right.draw_text(&format!("{position}/{count}"), 430, 14, 1, GRAY);

    if !have_state {
        left.draw_text("WAITING FOR ABLETON", 40, 120, 2, YELLOW);
        right.draw_text("Select OpenMachina Remote Script", 28, 120, 2, GRAY);
        draw_keyboard_error(left, keyboard);
        return;
    }

    let cells = build_cells(state, view, live);
    let (left_cells, right_cells) = cells.split_at(4);
    draw_encoder_strip(left, left_cells, 4, 198);
    draw_encoder_strip(right, right_cells, 4, 198);

    match view.page {
        LivePageKind::Channel => draw_channel_main(left, right, state),
        LivePageKind::Device => draw_device_main(left, right, state, view.device),
        LivePageKind::Mixer => match view.mixer_screen {
            MixerScreen::Tracks => draw_mixer_tracks(left, right, state, view, live),
            MixerScreen::Levels => {
                draw_loudness_screen(left, audio);
                draw_spectrum_screen(right, audio, None);
            }
            MixerScreen::Spectrum => {
                draw_spectrum_screen(left, audio, Some(true));
                draw_spectrum_screen(right, audio, Some(false));
            }
        },
    }
    draw_keyboard_error(left, keyboard);
}

fn draw_keyboard_error(canvas: &mut Canvas, keyboard: &KeyboardController) {
    if let Some(error) = keyboard.error() {
        canvas.draw_text(&truncate(error, 56), 18, 176, 1, RED);
    }
}

fn draw_keyboard_screen(
    left: &mut Canvas,
    right: &mut Canvas,
    keyboard: &KeyboardController,
    have_state: bool,
) {
    left.draw_text("KEYBOARD", 16, 10, 3, WHITE);
    let layout = if keyboard.layout() == mk3_midi::keyboard::KeyboardLayout::Scale {
        "SCALE"
    } else {
        "CHROMATIC"
    };
    right.draw_text(
        &format!("{} · {layout}", keyboard.root_label()),
        16,
        12,
        2,
        WHITE,
    );
    if keyboard.mpe() {
        right.draw_text("MPE", 430, 14, 1, CYAN);
    }

    let root_class = keyboard.root_note() % 12;
    for row in 0..4i32 {
        for column in 0..4i32 {
            let pad = (row * 4 + column) as u8;
            let x = 4 + column * 118;
            let y = 52 + row * 34;
            let note = keyboard.note_for_pad(pad);
            let is_root = note % 12 == root_class;
            left.fill_rect(x, y, 112, 30, PANEL);
            left.fill_rect(x, y, 112, 1, BORDER);
            if is_root {
                left.fill_rect(x, y, 3, 30, GREEN);
            }
            left.draw_text(
                &note_label(i32::from(note)),
                x + 8,
                y + 8,
                2,
                if is_root { WHITE } else { GRAY },
            );
        }
    }

    right.draw_text(
        if have_state { "LIVE" } else { "OFFLINE" },
        400,
        52,
        1,
        if have_state { GREEN } else { YELLOW },
    );
    draw_keyboard_detail(right, 56, "ROOT", &keyboard.root_label());
    let scale = keyboard
        .scale_label()
        .unwrap_or_else(|| "unavailable".to_string());
    draw_keyboard_detail(right, 80, "SCALE", &truncate(&scale, 26));
    draw_keyboard_detail(right, 104, "TOUCH", &format!("CC {}", keyboard.touch_cc()));
    draw_keyboard_detail(
        right,
        128,
        "OUT",
        keyboard.output_name().unwrap_or("not connected"),
    );
    draw_keyboard_detail(
        right,
        152,
        "VOICES",
        &format!("{}/15", keyboard.voice_count()),
    );
    if let Some(error) = keyboard.error() {
        right.draw_text(&truncate(error, 52), 18, 176, 1, RED);
    }
}

fn draw_keyboard_settings_screen(
    left: &mut Canvas,
    right: &mut Canvas,
    keyboard: &KeyboardController,
    have_state: bool,
) {
    left.draw_text("KEYBOARD SETTINGS", 16, 10, 3, WHITE);
    right.draw_text("ATTACK SLEW · DEFAULT", 16, 12, 2, WHITE);
    if !have_state {
        right.draw_text("OFFLINE", 416, 14, 1, YELLOW);
    }
    let pressure = keyboard.pressure_settings();
    let rows = [
        ("SLEW", format!("{}", pressure.slew_amount), "k8"),
        ("TIME", format!("{}ms", pressure.adaptation_time_ms), "k7"),
        ("SENS", format!("{}", pressure.pressure_sensitivity), "k6"),
        ("WINDOW", format!("{}ms", pressure.analysis_window_ms), "k5"),
        ("S-CURVE", format!("{:+.0}", pressure.s_curve), "k4"),
        ("HYST", format!("{}%", pressure.hysteresis), "k3"),
        ("SMOOTH", format!("{}%", pressure.smoothing), "k2"),
        ("REL", format!("{:+.0}", pressure.release_tune), "k1"),
    ];
    for (index, (label, value, encoder)) in rows.iter().enumerate() {
        let y = 52 + index as i32 * 17;
        left.draw_text(label, 18, y, 1, WHITE);
        left.draw_text(value, 240, y, 1, WHITE);
        left.draw_text(encoder, 430, y, 1, CYAN);
    }

    right.draw_text("SHELL ONLY", 18, 54, 1, GREEN);
    for (index, line) in [
        format!("CURVE     {:+.0}", pressure.curve),
        format!("FADE      {}ms", pressure.onset_fade_ms),
        format!("BASELINE  {}%", pressure.baseline_rate),
        format!("DEAD      {}", pressure.dead_zone),
        String::new(),
        "SETTINGS closes.".to_string(),
    ]
    .iter()
    .enumerate()
    {
        right.draw_text(line, 18, 76 + index as i32 * 14, 1, GRAY);
    }
}

fn draw_keyboard_detail(canvas: &mut Canvas, y: i32, label: &str, value: &str) {
    canvas.draw_text(label, 18, y, 1, GRAY);
    canvas.draw_text(&truncate(value, 40), 110, y, 1, WHITE);
}

fn keyboard_setting_cells(
    keyboard: &KeyboardController,
    now: Instant,
) -> [EncoderCell; ENCODER_CELLS] {
    keyboard.setting_views(now).map(|view| EncoderCell {
        label: view.label.to_string(),
        value: view.value,
        fraction: view.fraction.clamp(0.0, 1.0),
        active: view.active,
        focused: view.focused,
        color: if view.focused { YELLOW } else { CYAN },
    })
}

#[derive(Clone)]
struct EncoderCell {
    label: String,
    value: String,
    fraction: f32,
    active: bool,
    focused: bool,
    color: u16,
}

impl EncoderCell {
    fn inactive() -> Self {
        Self {
            label: "-".to_string(),
            value: "--".to_string(),
            fraction: 0.0,
            active: false,
            focused: false,
            color: GRAY,
        }
    }
}

fn build_cells(
    state: &AbletonState,
    view: &ViewState,
    live: &LiveConfig,
) -> [EncoderCell; ENCODER_CELLS] {
    let mut cells: [EncoderCell; ENCODER_CELLS] = std::array::from_fn(|_| EncoderCell::inactive());
    match view.page {
        LivePageKind::Channel => {
            let Some(track) = state.selected_track() else {
                return cells;
            };
            for (encoder, cell) in cells.iter_mut().enumerate() {
                let Some(slot) = live.channel_slot(encoder) else {
                    continue;
                };
                cell.label = truncate(&slot.label, 13);
                match slot.action {
                    ChannelAction::Volume => {
                        *cell = EncoderCell {
                            label: truncate(&slot.label, 13),
                            value: volume_label(track.volume),
                            fraction: track.volume as f32,
                            active: true,
                            focused: false,
                            color: GREEN,
                        };
                    }
                    ChannelAction::Pan => {
                        *cell = EncoderCell {
                            label: truncate(&slot.label, 13),
                            value: format!("{:+.2}", track.pan),
                            fraction: ((track.pan + 1.0) / 2.0) as f32,
                            active: true,
                            focused: false,
                            color: CYAN,
                        };
                    }
                    ChannelAction::Send { index } => {
                        if let Some(value) = track.sends.get(index) {
                            *cell = EncoderCell {
                                label: truncate(&slot.label, 13),
                                value: format!("{value:.2}"),
                                fraction: *value as f32,
                                active: true,
                                focused: false,
                                color: CYAN,
                            };
                        }
                    }
                    ChannelAction::Disabled => {}
                }
            }
        }
        LivePageKind::Device => {
            if let Some(device) = state.devices.get(view.device) {
                let indices = filtered_parameter_indices(device, live);
                for (encoder, cell) in cells.iter_mut().enumerate() {
                    if let Some(original_index) = indices.get(encoder).copied() {
                        let parameter = &device.parameters[original_index];
                        *cell = EncoderCell {
                            label: truncate(&parameter.name, 12),
                            value: format!("{:.0}%", normalized_parameter(parameter) * 100.0),
                            fraction: normalized_parameter(parameter),
                            active: true,
                            focused: false,
                            color: CYAN,
                        };
                    }
                }
            }
        }
        LivePageKind::Mixer => {
            for (index, cell) in cells.iter_mut().enumerate() {
                if index >= live.mixer_bank_size {
                    break;
                }
                let track_index = view.bank_start + index;
                if let Some(track) = state.tracks.get(track_index) {
                    *cell = EncoderCell {
                        label: truncate(&track.name, 12),
                        value: volume_label(track.volume),
                        fraction: track.volume as f32,
                        active: true,
                        focused: track_index == view.focus,
                        color: if track_index == view.focus {
                            YELLOW
                        } else {
                            GREEN
                        },
                    };
                }
            }
        }
    }
    cells
}

fn draw_encoder_strip(canvas: &mut Canvas, cells: &[EncoderCell], start_x: i32, y: i32) {
    for (index, cell) in cells.iter().enumerate() {
        let x = start_x + index as i32 * 118;
        canvas.fill_rect(x, y, 112, 68, PANEL);
        canvas.fill_rect(x, y, 112, 1, BORDER);
        canvas.fill_rect(x, y + 67, 112, 1, BORDER);
        if cell.focused {
            canvas.fill_rect(x, y, 112, 2, YELLOW);
            canvas.fill_rect(x, y + 66, 112, 2, YELLOW);
        }
        canvas.draw_text(
            &truncate(&cell.label, 13),
            x + 4,
            y + 4,
            1,
            if cell.active { GRAY } else { DIM },
        );
        canvas.draw_text(
            &cell.value,
            x + 4,
            y + 18,
            2,
            if cell.active { WHITE } else { DIM },
        );
        canvas.fill_rect(x + 4, y + 48, 104, 10, DIM);
        if cell.active {
            let width = (104.0 * cell.fraction.clamp(0.0, 1.0)) as i32;
            canvas.fill_rect(x + 4, y + 48, width, 10, cell.color);
        }
    }
}

fn draw_channel_main(left: &mut Canvas, right: &mut Canvas, state: &AbletonState) {
    let Some(track) = state.selected_track() else {
        left.draw_text("NO TRACK", 24, 80, 2, GRAY);
        return;
    };
    left.draw_text(&truncate(&track.name, 26), 18, 54, 2, WHITE);
    left.draw_text(
        if state.playing { "PLAY" } else { "STOP" },
        360,
        54,
        2,
        if state.playing { GREEN } else { GRAY },
    );
    if state.recording {
        left.draw_text("REC", 430, 54, 2, RED);
    }
    left.draw_text("VOLUME", 18, 86, 2, GRAY);
    draw_horizontal_bar(left, 110, 86, 350, 18, track.volume as f32, GREEN);
    left.draw_text("PAN", 18, 118, 2, GRAY);
    draw_bipolar_bar(left, 110, 118, 350, 18, track.pan as f32);
    left.draw_text(
        &format!(
            "CLIPS {}/{}   DEVICE {}",
            track.clips.iter().filter(|clip| clip.has_clip).count(),
            track.clips.len(),
            if state.devices.is_empty() { "-" } else { "ON" }
        ),
        18,
        156,
        2,
        GRAY,
    );

    right.draw_text("TRACKS", 18, 54, 2, GRAY);
    for (index, item) in state.tracks.iter().take(7).enumerate() {
        let y = 78 + index as i32 * 18;
        let selected = index as i32 == state.selected_track;
        right.draw_text(
            &format!("{:>2} {}", index + 1, truncate(&item.name, 20)),
            16,
            y,
            1,
            if selected { WHITE } else { GRAY },
        );
        if selected {
            right.fill_rect(12, y, 2, 9, GREEN);
        }
    }
}

fn draw_device_main(
    left: &mut Canvas,
    right: &mut Canvas,
    state: &AbletonState,
    selected_device: usize,
) {
    let Some(track) = state.selected_track() else {
        left.draw_text("NO TRACK", 24, 80, 2, GRAY);
        return;
    };
    left.draw_text(&truncate(&track.name, 34), 18, 54, 2, WHITE);
    if let Some(device) = state.devices.get(selected_device) {
        left.draw_text(&truncate(&device.name, 30), 18, 84, 2, CYAN);
        let enabled = device
            .parameters
            .iter()
            .find(|parameter| parameter.name == "Device On")
            .map(|parameter| parameter.value >= 0.5)
            .unwrap_or(true);
        left.draw_text(
            if enabled { "DEVICE ON" } else { "DEVICE OFF" },
            18,
            114,
            2,
            if enabled { GREEN } else { RED },
        );
        left.draw_text("d1/d2 select device   d8 on/off", 18, 148, 1, GRAY);
    } else {
        left.draw_text("NO DEVICE", 18, 84, 2, GRAY);
    }

    right.draw_text("DEVICE CHAIN", 18, 54, 2, GRAY);
    for (index, device) in state.devices.iter().take(6).enumerate() {
        let y = 78 + index as i32 * 18;
        let selected = index == selected_device;
        right.draw_text(
            &format!("{:>2} {}", index + 1, truncate(&device.name, 22)),
            16,
            y,
            1,
            if selected { WHITE } else { GRAY },
        );
        if selected {
            right.fill_rect(12, y, 2, 9, CYAN);
        }
    }
}

fn draw_mixer_tracks(
    left: &mut Canvas,
    right: &mut Canvas,
    state: &AbletonState,
    view: &ViewState,
    live: &LiveConfig,
) {
    draw_meter_column(left, state, view, 0, live.mixer_bank_size);
    draw_meter_column(right, state, view, 4, live.mixer_bank_size);
}

fn draw_meter_column(
    canvas: &mut Canvas,
    state: &AbletonState,
    view: &ViewState,
    start: usize,
    bank_size: usize,
) {
    for column in 0..4 {
        let slot = start + column;
        if slot >= bank_size {
            continue;
        }
        let track_index = view.bank_start + slot;
        let Some(track) = state.tracks.get(track_index) else {
            continue;
        };
        let x = 4 + column as i32 * 118;
        let focused = track_index == view.focus;
        canvas.draw_text(
            &format!("{:>2} {}", track_index + 1, truncate(&track.name, 16)),
            x + 4,
            54,
            1,
            if focused { WHITE } else { GRAY },
        );
        if focused {
            canvas.fill_rect(x + 4, 70, 104, 1, YELLOW);
        }
        draw_vertical_meter(canvas, x + 10, 76, 40, 100, track.output_meter_left as f32);
        draw_vertical_meter(canvas, x + 62, 76, 40, 100, track.output_meter_right as f32);
        canvas.draw_text("L", x + 10, 178, 1, DIM);
        canvas.draw_text("R", x + 62, 178, 1, DIM);
    }
}

fn draw_vertical_meter(canvas: &mut Canvas, x: i32, y: i32, width: i32, height: i32, level: f32) {
    canvas.fill_rect(x, y, width, height, PANEL);
    let level = level.clamp(0.0, 1.0);
    let filled = (height as f32 * level) as i32;
    let color = if level >= 0.95 {
        RED
    } else if level >= 0.8 {
        YELLOW
    } else {
        GREEN
    };
    canvas.fill_rect(x, y + height - filled, width, filled, color);
    canvas.fill_rect(x - 1, y - 1, width + 2, 1, BORDER);
    canvas.fill_rect(x - 1, y + height, width + 2, 1, BORDER);
}

fn draw_loudness_screen(canvas: &mut Canvas, audio: Option<&AudioState>) {
    let Some(audio) = audio else {
        canvas.draw_text("NO AUDIO LINK", 40, 120, 2, YELLOW);
        return;
    };
    let tap = &audio.tap;
    if !tap.listening || tap.stale {
        canvas.draw_text("WAITING FOR MASTER TAP", 30, 120, 2, YELLOW);
        return;
    }

    let rows = [
        (
            "MOMENTARY",
            format!("{:>6.1} LUFS", tap.momentary_lufs),
            WHITE,
        ),
        (
            "SHORT TERM",
            format!("{:>6.1} LUFS", tap.short_term_lufs),
            WHITE,
        ),
        (
            "INTEGRATED",
            format!("{:>6.1} LUFS", tap.integrated_lufs),
            WHITE,
        ),
        ("RANGE", format!("{:>6.1} LU", tap.range_lu), GRAY),
        (
            "TRUE PEAK",
            format!("{:>6.1} dBTP", tap.true_peak_dbtp),
            if tap.true_peak_dbtp >= -1.0 {
                RED
            } else if tap.true_peak_dbtp >= -3.0 {
                YELLOW
            } else {
                GREEN
            },
        ),
    ];
    for (index, (label, value, color)) in rows.iter().enumerate() {
        let y = 54 + index as i32 * 26;
        canvas.draw_text(label, 18, y, 1, GRAY);
        canvas.draw_text(value, 170, y - 4, 2, *color);
    }
}

fn draw_spectrum_screen(canvas: &mut Canvas, audio: Option<&AudioState>, channel: Option<bool>) {
    canvas.fill_rect(24, 184, 432, 1, BORDER);
    canvas.fill_rect(24, 60, 1, 124, BORDER);

    let Some(audio) = audio else {
        canvas.draw_text("NO AUDIO LINK", 40, 132, 2, YELLOW);
        return;
    };
    if !audio.tap.listening || audio.tap.stale {
        canvas.draw_text("WAITING FOR MASTER TAP", 30, 132, 2, YELLOW);
        return;
    }

    let bands = &audio.tap.spectrum_l;
    let count = bands.len().min(audio.tap.spectrum_r.len());
    if count == 0 {
        canvas.draw_text("SPECTRUM FEED PENDING", 58, 132, 2, YELLOW);
        return;
    }
    let slot = 432.0 / count as f32;
    let gap = if slot >= 3.0 { 2.0 } else { 0.0 };
    let bar_width = (slot - gap).max(1.0) as i32;
    for index in 0..count {
        let value = match channel {
            Some(true) => audio.tap.spectrum_l[index],
            Some(false) => audio.tap.spectrum_r[index],
            None => (audio.tap.spectrum_l[index] + audio.tap.spectrum_r[index]) * 0.5,
        };
        let level_db = if value <= 1.0e-6 {
            -120.0
        } else {
            20.0 * value.log10()
        };
        let normalized = ((level_db + 60.0) / 60.0).clamp(0.0, 1.0);
        let height = (124.0 * normalized) as i32;
        let x = 24 + (index as f32 * slot) as i32;
        canvas.fill_rect(x, 184 - height, bar_width, height, CYAN);
        canvas.fill_rect(x, 184 - height, bar_width, 1, WHITE);
    }
    for tick in 0..5 {
        let index = (tick as f32 * (count - 1) as f32 / 4.0).round() as usize;
        let frequency = 60.0 * (10000.0f32 / 60.0).powf(index as f32 / (count - 1) as f32);
        let label = if frequency >= 1000.0 {
            format!("{:.0}k", frequency / 1000.0)
        } else {
            format!("{frequency:.0}")
        };
        let x = 24 + (index as f32 * slot) as i32;
        canvas.fill_rect(x, 184, 1, 5, DIM);
        canvas.draw_text(&label, x.min(480 - 20), 187, 1, DIM);
    }
}

fn draw_horizontal_bar(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    value: f32,
    color: u16,
) {
    canvas.fill_rect(x, y, width, height, PANEL);
    canvas.fill_rect(
        x,
        y,
        (width as f32 * value.clamp(0.0, 1.0)) as i32,
        height,
        color,
    );
    canvas.fill_rect(x - 1, y - 1, width + 2, 1, BORDER);
    canvas.fill_rect(x - 1, y + height, width + 2, 1, BORDER);
}

fn draw_bipolar_bar(canvas: &mut Canvas, x: i32, y: i32, width: i32, height: i32, value: f32) {
    canvas.fill_rect(x, y, width, height, PANEL);
    let center = x + width / 2;
    let half = width / 2;
    let value = value.clamp(-1.0, 1.0);
    if value >= 0.0 {
        canvas.fill_rect(center, y, (half as f32 * value) as i32, height, CYAN);
    } else {
        let span = (half as f32 * -value) as i32;
        canvas.fill_rect(center - span, y, span, height, CYAN);
    }
    canvas.fill_rect(center, y - 2, 2, height + 4, WHITE);
}

fn volume_db(value: f64) -> f64 {
    if value <= 0.0 {
        return f64::NEG_INFINITY;
    }
    let value = value.clamp(0.0, 1.0) as f32;
    let steps = fader_steps();
    match steps.binary_search_by(|probe| {
        probe
            .partial_cmp(&value)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        Ok(index) => index as f64 - 70.0,
        Err(0) => f64::NEG_INFINITY,
        Err(index) if index >= steps.len() => 6.0,
        Err(index) => {
            let lower = steps[index - 1] as f64;
            let upper = steps[index] as f64;
            let span = upper - lower;
            let fraction = if span > 0.0 {
                (f64::from(value) - lower) / span
            } else {
                0.0
            };
            ((index - 1) as f64 - 70.0) + fraction
        }
    }
}

fn volume_label(value: f64) -> String {
    if value <= 0.0 {
        return " -inf dB".to_string();
    }
    let db = volume_db(value);
    if db <= -69.5 {
        return " -inf dB".to_string();
    }
    if db.abs() < 0.05 {
        return "  0.0 dB".to_string();
    }
    format!("{db:+5.1} dB")
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect()
    }
}

/// Mixer sub-screen to draw for an off-device preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewMixerScreen {
    Tracks,
    Levels,
    Spectrum,
}

/// Inputs for drawing the live-surface screens without opening hardware.
pub struct PreviewFrame<'a> {
    pub state: &'a AbletonState,
    pub live: &'a LiveConfig,
    pub audio: Option<&'a AudioState>,
    pub page: LivePageKind,
    pub mixer_screen: PreviewMixerScreen,
    pub device: usize,
    pub bank_start: usize,
    pub focus: usize,
    pub have_state: bool,
    pub font: Option<&'a DisplayFont>,
}

/// Draw both screens with the same code path as the live surface.
pub fn render_preview(frame: PreviewFrame<'_>) -> Result<(Canvas, Canvas)> {
    let (mut left, mut right) = build_canvases(frame.font)?;
    let mut view = ViewState::new(frame.live);
    view.page = frame.page;
    view.mixer_screen = match frame.mixer_screen {
        PreviewMixerScreen::Tracks => MixerScreen::Tracks,
        PreviewMixerScreen::Levels => MixerScreen::Levels,
        PreviewMixerScreen::Spectrum => MixerScreen::Spectrum,
    };
    view.device = frame.device;
    view.bank_start = frame.bank_start;
    view.focus = frame.focus;
    let keyboard = KeyboardController::new(None, frame.live.keyboard.clone(), None);
    draw_state(
        &mut left,
        &mut right,
        frame.state,
        &view,
        frame.have_state,
        frame.live,
        frame.audio,
        &keyboard,
    );
    Ok((left, right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk3_audio::SystemSnapshot;

    fn idle_keyboard() -> KeyboardController {
        KeyboardController::new(None, crate::config::KeyboardConfig::default(), None)
    }

    fn test_audio() -> AudioState {
        let mut tap = mk3_audio::AudioSnapshot::listening(57130, 12);
        tap.stale = false;
        tap.momentary_lufs = -14.0;
        tap.short_term_lufs = -15.0;
        tap.integrated_lufs = -16.0;
        tap.range_lu = 6.0;
        tap.true_peak_dbtp = -1.0;
        tap.spectrum_l = vec![0.4; 12];
        tap.spectrum_r = vec![0.3; 12];
        AudioState {
            tap,
            system: SystemSnapshot::disconnected(None),
        }
    }

    #[test]
    fn mixer_screens_cycle() {
        assert_eq!(MixerScreen::Tracks.next(), MixerScreen::Levels);
        assert_eq!(MixerScreen::Levels.next(), MixerScreen::Spectrum);
        assert_eq!(MixerScreen::Spectrum.next(), MixerScreen::Tracks);
    }

    #[test]
    fn preview_renders_both_screens() {
        let live = LiveConfig::default();
        let state = AbletonState {
            selected_track: 0,
            tracks: vec![mk3_ableton::TrackState {
                name: "Preview".to_string(),
                volume: 0.5,
                ..mk3_ableton::TrackState::default()
            }],
            ..AbletonState::default()
        };
        let audio = test_audio();
        let (left, right) = render_preview(PreviewFrame {
            state: &state,
            live: &live,
            audio: Some(&audio),
            page: LivePageKind::Channel,
            mixer_screen: PreviewMixerScreen::Tracks,
            device: 0,
            bank_start: 0,
            focus: 0,
            have_state: true,
            font: None,
        })
        .unwrap();
        assert_eq!(
            left.pixels().len(),
            DISPLAY_WIDTH * mk3_protocol::DISPLAY_HEIGHT
        );
        assert_eq!(
            right.pixels().len(),
            DISPLAY_WIDTH * mk3_protocol::DISPLAY_HEIGHT
        );
        assert!(left.pixels().iter().any(|&pixel| pixel != BG));
    }

    struct TestBridge {
        commands: Mutex<Vec<AbletonCommand>>,
    }

    impl AbletonBridge for TestBridge {
        fn send(&self, command: AbletonCommand) -> Result<()> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn take_state(&self) -> Option<AbletonState> {
            None
        }
    }

    #[test]
    fn mixer_encoder_adjusts_track_volume() {
        let bridge = TestBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            selected_track: 0,
            tracks: vec![mk3_ableton::TrackState {
                volume: 0.5,
                ..mk3_ableton::TrackState::default()
            }],
            ..AbletonState::default()
        };
        let mut pending = PendingMixer::default();
        let mut view = ViewState {
            page: LivePageKind::Mixer,
            mixer_screen: MixerScreen::Tracks,
            device: 0,
            bank_start: 0,
            focus: 0,
            selection_hold: None,
            device_toggle_hold: None,
        };

        handle_encoder(
            &bridge,
            &live,
            &mut state,
            &mut pending,
            &mut view,
            "k1",
            10,
        )
        .unwrap();
        assert!((state.tracks[0].volume - 0.51).abs() < 1.0e-9);
        flush_mixer(&bridge, &mut pending, &state, &live, &view).unwrap();

        let commands = bridge.commands.lock().unwrap();
        assert!(matches!(
            commands.first(),
            Some(AbletonCommand::AdjustTrackVolume { track: 0, delta })
                if (*delta - 0.01).abs() < 1.0e-9
        ));
    }

    #[test]
    fn mixer_encoder_works_with_master_selected() {
        let bridge = TestBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            selected_track: -1,
            tracks: vec![mk3_ableton::TrackState {
                volume: 0.5,
                ..mk3_ableton::TrackState::default()
            }],
            ..AbletonState::default()
        };
        let mut pending = PendingMixer::default();
        let mut view = ViewState {
            page: LivePageKind::Mixer,
            mixer_screen: MixerScreen::Tracks,
            device: 0,
            bank_start: 0,
            focus: 0,
            selection_hold: None,
            device_toggle_hold: None,
        };

        handle_encoder(
            &bridge,
            &live,
            &mut state,
            &mut pending,
            &mut view,
            "k1",
            10,
        )
        .unwrap();
        assert!((state.tracks[0].volume - 0.51).abs() < 1.0e-9);
        flush_mixer(&bridge, &mut pending, &state, &live, &view).unwrap();

        let commands = bridge.commands.lock().unwrap();
        assert!(matches!(
            commands.first(),
            Some(AbletonCommand::AdjustTrackVolume { track: 0, delta })
                if (*delta - 0.01).abs() < 1.0e-9
        ));
    }

    #[test]
    fn master_selection_does_not_toggle_first_track() {
        let bridge = TestBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            selected_track: -1,
            tracks: vec![mk3_ableton::TrackState::default()],
            ..AbletonState::default()
        };
        let mut pending = PendingMixer::default();
        let mut view = ViewState::new(&live);

        handle_input(
            &bridge,
            &live,
            &mut state,
            &mut pending,
            &mut view,
            InputEvent::Button {
                name: "muteChoke".to_string(),
                pressed: true,
            },
        )
        .unwrap();

        assert!(bridge.commands.lock().unwrap().is_empty());
        assert!(!state.tracks[0].mute);
    }

    #[test]
    fn volume_labels_follow_live_fader() {
        assert_eq!(volume_label(0.0), " -inf dB");
        assert_eq!(volume_label(0.85), "  0.0 dB");
        assert_eq!(volume_label(0.7), " -6.0 dB");
        assert_eq!(volume_label(0.55), "-12.0 dB");
        assert_eq!(volume_label(1.0), " +6.0 dB");
        for value in [0.0, 0.55, 0.7, 0.85, 1.0] {
            let label = volume_label(value);
            assert_eq!(label.chars().count(), 8);
            assert_eq!(&label[5..], " dB");
            if value > 0.0 {
                assert_eq!(
                    label.chars().position(|character| character == '.'),
                    Some(3)
                );
            }
        }
    }

    #[test]
    fn volume_labels_fit_encoder_cells() {
        let canvas = Canvas::mk3();
        for value in [0.0, 0.55, 0.7, 0.85, 1.0] {
            let label = volume_label(value);
            assert!(
                canvas.text_width(&label, 2) <= 108,
                "{label} is too wide for a mixer encoder card"
            );
        }
    }

    #[test]
    fn mixer_cells_show_volume_in_db() {
        let live = LiveConfig::default();
        let state = AbletonState {
            selected_track: 0,
            tracks: vec![mk3_ableton::TrackState {
                name: "Kick".to_string(),
                volume: 0.7,
                ..mk3_ableton::TrackState::default()
            }],
            ..AbletonState::default()
        };
        let view = ViewState {
            page: LivePageKind::Mixer,
            mixer_screen: MixerScreen::Tracks,
            device: 0,
            bank_start: 0,
            focus: 0,
            selection_hold: None,
            device_toggle_hold: None,
        };
        let cells = build_cells(&state, &view, &live);
        assert_eq!(cells[0].value, " -6.0 dB");
    }

    #[test]
    fn stale_selection_does_not_flip_view() {
        let now = Instant::now();
        let state = AbletonState {
            selected_track: 3,
            ..AbletonState::default()
        };
        let mut next = AbletonState {
            selected_track: 1,
            ..AbletonState::default()
        };
        let mut hold = Some(SelectionHold {
            track: 3,
            until: now + Duration::from_millis(500),
        });

        reconcile_selection(&state, &mut next, &mut hold, now);
        assert_eq!(next.selected_track, 3);
        assert!(hold.is_some());

        let mut caught_up = AbletonState {
            selected_track: 3,
            ..AbletonState::default()
        };
        reconcile_selection(
            &state,
            &mut caught_up,
            &mut hold,
            now + Duration::from_millis(100),
        );
        assert_eq!(caught_up.selected_track, 3);
        assert!(hold.is_none());
    }

    #[test]
    fn expired_selection_hold_accepts_remote() {
        let now = Instant::now();
        let state = AbletonState {
            selected_track: 3,
            ..AbletonState::default()
        };
        let mut next = AbletonState {
            selected_track: 1,
            ..AbletonState::default()
        };
        let mut hold = Some(SelectionHold {
            track: 3,
            until: now,
        });

        reconcile_selection(&state, &mut next, &mut hold, now + Duration::from_millis(1));
        assert_eq!(next.selected_track, 1);
        assert!(hold.is_none());
    }

    #[test]
    fn device_toggle_hold_rejects_stale_state() {
        let now = Instant::now();
        let mut next = AbletonState {
            selected_track: 0,
            devices: vec![device_with_power(false)],
            ..AbletonState::default()
        };
        let mut hold = Some(DeviceToggleHold {
            track: 0,
            device: 0,
            enabled: true,
            until: now + Duration::from_millis(500),
        });

        reconcile_device_toggle(&mut next, &mut hold, now);
        assert_eq!(device_power(&next, 0), 1.0);
        assert!(hold.is_some());

        next.devices[0] = device_with_power(true);
        reconcile_device_toggle(&mut next, &mut hold, now + Duration::from_millis(100));
        assert_eq!(device_power(&next, 0), 1.0);
        assert!(hold.is_none());
    }

    #[test]
    fn expired_device_toggle_hold_accepts_remote() {
        let now = Instant::now();
        let mut next = AbletonState {
            selected_track: 0,
            devices: vec![device_with_power(false)],
            ..AbletonState::default()
        };
        let mut hold = Some(DeviceToggleHold {
            track: 0,
            device: 0,
            enabled: true,
            until: now,
        });

        reconcile_device_toggle(&mut next, &mut hold, now + Duration::from_millis(1));
        assert_eq!(device_power(&next, 0), 0.0);
        assert!(hold.is_none());
    }

    #[test]
    fn d8_toggles_device_and_starts_hold() {
        let bridge = TestBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            selected_track: 0,
            devices: vec![device_with_power(true)],
            ..AbletonState::default()
        };
        let mut pending = PendingMixer::default();
        let mut view = ViewState::new(&live);
        view.page = LivePageKind::Device;
        view.device = 0;

        handle_input(
            &bridge,
            &live,
            &mut state,
            &mut pending,
            &mut view,
            InputEvent::Button {
                name: "d8".to_string(),
                pressed: true,
            },
        )
        .unwrap();

        assert_eq!(device_power(&state, 0), 0.0);
        assert_eq!(
            view.device_toggle_hold.map(|hold| hold.enabled),
            Some(false)
        );
        assert!(matches!(
            bridge.commands.lock().unwrap().first(),
            Some(AbletonCommand::SetDeviceOn {
                device: 0,
                enabled: false
            })
        ));
    }

    fn device_with_power(enabled: bool) -> mk3_ableton::DeviceState {
        mk3_ableton::DeviceState {
            parameters: vec![mk3_ableton::ParameterState {
                name: "Device On".to_string(),
                value: if enabled { 1.0 } else { 0.0 },
                min: 0.0,
                max: 1.0,
            }],
            ..mk3_ableton::DeviceState::default()
        }
    }

    fn device_power(state: &AbletonState, index: usize) -> f64 {
        state.devices[index]
            .parameters
            .iter()
            .find(|parameter| parameter.name == "Device On")
            .unwrap()
            .value
    }

    #[test]
    fn selecting_track_starts_hold() {
        let bridge = TestBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            tracks: vec![
                mk3_ableton::TrackState::default(),
                mk3_ableton::TrackState::default(),
            ],
            ..AbletonState::default()
        };
        let mut view = ViewState::new(&live);

        select_track(&bridge, &live, &mut state, &mut view, 1).unwrap();

        assert_eq!(state.selected_track, 1);
        assert_eq!(view.focus, 1);
        assert_eq!(view.selection_hold.map(|hold| hold.track), Some(1));
    }

    #[test]
    fn button_leds_show_functional_dim_state() {
        let config = ControllerConfig::load_embedded().unwrap();
        let live = LiveConfig::default();
        let mut view = ViewState::new(&live);
        view.page = LivePageKind::Channel;
        let state = AbletonState {
            selected_track: 1,
            playing: false,
            tracks: vec![
                mk3_ableton::TrackState::default(),
                mk3_ableton::TrackState {
                    mute: true,
                    ..mk3_ableton::TrackState::default()
                },
                mk3_ableton::TrackState::default(),
            ],
            ..AbletonState::default()
        };

        let buttons = build_button_leds(
            &config,
            &state,
            true,
            &view,
            &live,
            LedColors::default(),
            &idle_keyboard(),
            false,
        )
        .unwrap();
        assert_eq!(buttons[0], 63); // Channel page active
        assert_eq!(buttons[1], PAGE_LED_DIM); // Plugin available
        assert_eq!(buttons[3], PAGE_LED_DIM); // Mixer available
        assert_eq!(led_value(&buttons, &config, "play"), PAGE_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "stop"), 63);
        assert_eq!(led_value(&buttons, &config, "recCountIn"), PAGE_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "muteChoke"), 63);
        assert_eq!(led_value(&buttons, &config, "solo"), PAGE_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "scene"), PAGE_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "arrowLeft"), 63);
        assert_eq!(led_value(&buttons, &config, "arrowRight"), 63);

        let selected_group = led_value(&buttons, &config, "g2");
        let available_group = led_value(&buttons, &config, "g1");
        let unavailable_group = led_value(&buttons, &config, "g4");
        assert_eq!(
            selected_group,
            config.nearest_palette_index(ColorRgb::new(0, 255, 0))
        );
        assert_eq!(
            available_group,
            config.nearest_palette_index(ColorRgb::new(0, 40, 0))
        );
        assert_eq!(unavailable_group, 0);
    }

    #[test]
    fn button_leds_respect_bank_and_device_boundaries() {
        let config = ControllerConfig::load_embedded().unwrap();
        let live = LiveConfig::default();
        let mut view = ViewState::new(&live);
        view.page = LivePageKind::Mixer;
        view.bank_start = 8;
        view.focus = 8;
        let state = AbletonState {
            selected_track: 8,
            devices: vec![
                mk3_ableton::DeviceState {
                    parameters: vec![mk3_ableton::ParameterState {
                        name: "Device On".to_string(),
                        ..mk3_ableton::ParameterState::default()
                    }],
                    ..mk3_ableton::DeviceState::default()
                },
                mk3_ableton::DeviceState::default(),
            ],
            tracks: (0..10)
                .map(|_| mk3_ableton::TrackState::default())
                .collect(),
            ..AbletonState::default()
        };

        let buttons = build_button_leds(
            &config,
            &state,
            true,
            &view,
            &live,
            LedColors::default(),
            &idle_keyboard(),
            false,
        )
        .unwrap();
        assert_eq!(
            led_value(&buttons, &config, "g1"),
            config.nearest_palette_index(ColorRgb::new(0, 255, 0))
        );
        assert_eq!(led_value(&buttons, &config, "g3"), 0);
        assert_eq!(led_value(&buttons, &config, "arrowLeft"), 63);
        assert_eq!(led_value(&buttons, &config, "arrowRight"), PAGE_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "d1"), 0);
        assert_eq!(led_value(&buttons, &config, "d2"), NAV_LED_DIM);
        assert_eq!(led_value(&buttons, &config, "d8"), NAV_LED_DIM);
    }

    #[test]
    fn group_button_colors_are_configurable() {
        let config = ControllerConfig::load_embedded().unwrap();
        let live = LiveConfig::default();
        let mut view = ViewState::new(&live);
        view.page = LivePageKind::Channel;
        let state = AbletonState {
            selected_track: 0,
            tracks: vec![
                mk3_ableton::TrackState::default(),
                mk3_ableton::TrackState::default(),
            ],
            ..AbletonState::default()
        };
        let colors = LedColors {
            group_active: ColorRgb::new(255, 0, 0),
            group_inactive: ColorRgb::new(0, 0, 255),
            ..LedColors::default()
        };

        let buttons = build_button_leds(
            &config,
            &state,
            true,
            &view,
            &live,
            colors,
            &idle_keyboard(),
            false,
        )
        .unwrap();
        assert_eq!(
            led_value(&buttons, &config, "g1"),
            config.nearest_palette_index(ColorRgb::new(255, 0, 0))
        );
        assert_eq!(
            led_value(&buttons, &config, "g2"),
            config.nearest_palette_index(ColorRgb::new(0, 0, 255))
        );
    }

    #[test]
    fn button_leds_are_dark_without_state() {
        let config = ControllerConfig::load_embedded().unwrap();
        let live = LiveConfig::default();
        let view = ViewState::new(&live);
        let buttons = build_button_leds(
            &config,
            &AbletonState::default(),
            false,
            &view,
            &live,
            LedColors::default(),
            &idle_keyboard(),
            false,
        )
        .unwrap();
        for slot in config.button_led_slots() {
            if slot.name == "keyboard" || slot.name == "padMode" {
                continue;
            }
            assert_eq!(
                buttons[slot.addr - 1],
                0,
                "{} lit without Ableton state",
                slot.name
            );
        }
    }

    fn led_value(
        buttons: &[u8; mk3_protocol::BUTTON_LED_SLOTS],
        config: &ControllerConfig,
        name: &str,
    ) -> u8 {
        let slot = config
            .button_led_slots()
            .into_iter()
            .find(|slot| slot.name == name)
            .unwrap();
        buttons[slot.addr - 1]
    }

    #[test]
    fn default_display_fps_is_thirty() {
        assert_eq!(RunOptions::default().fps, 30);
    }

    #[test]
    fn metering_views_draw() {
        let audio = test_audio();
        let mut canvas = Canvas::mk3();
        draw_loudness_screen(&mut canvas, Some(&audio));
        assert!(canvas.pixels().iter().any(|pixel| *pixel != BG));

        let mut canvas = Canvas::mk3();
        draw_spectrum_screen(&mut canvas, Some(&audio), Some(true));
        assert!(canvas.pixels().iter().any(|pixel| *pixel != BG));

        let mut canvas = Canvas::mk3();
        draw_spectrum_screen(&mut canvas, Some(&audio), Some(false));
        assert!(canvas.pixels().iter().any(|pixel| *pixel != BG));
    }

    #[test]
    fn spectrum_draws_at_max_band_count() {
        let mut audio = test_audio();
        let count = mk3_audio::MAX_SPECTRUM_BANDS;
        audio.tap.spectrum_l = vec![0.4; count];
        audio.tap.spectrum_r = vec![0.3; count];
        let mut canvas = Canvas::mk3();
        draw_spectrum_screen(&mut canvas, Some(&audio), Some(true));
        assert!(canvas.pixels().iter().any(|pixel| *pixel != BG));
    }
}

#[cfg(test)]
mod scene_test {
    use super::*;
    use std::sync::Mutex;

    struct SceneBridge {
        commands: Mutex<Vec<AbletonCommand>>,
    }

    impl AbletonBridge for SceneBridge {
        fn send(&self, command: AbletonCommand) -> Result<()> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn take_state(&self) -> Option<AbletonState> {
            None
        }
    }

    #[test]
    fn scene_button_launches_the_selected_scene() {
        let bridge = SceneBridge {
            commands: Mutex::new(Vec::new()),
        };
        let live = LiveConfig::default();
        let mut state = AbletonState {
            selected_scene: 3,
            ..AbletonState::default()
        };
        let mut pending = PendingMixer::default();
        let mut view = ViewState::new(&live);
        handle_input(
            &bridge,
            &live,
            &mut state,
            &mut pending,
            &mut view,
            InputEvent::Button {
                name: "scene".to_string(),
                pressed: true,
            },
        )
        .unwrap();
        assert!(matches!(
            bridge.commands.lock().unwrap().first(),
            Some(AbletonCommand::LaunchScene { scene: 3 })
        ));
    }
}

#[cfg(test)]
mod volume_table_test {
    use super::fader_steps;

    #[test]
    fn fader_table_is_loaded_from_the_shared_source() {
        assert_eq!(fader_steps().len(), 77);
        assert!((fader_steps()[76] - 1.0).abs() < f32::EPSILON);
    }
}
