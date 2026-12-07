//! MK3 control surface for Ableton Live.
//!
//! Pages:
//! - Mixer: selected-track volume, pan and sends.
//! - Device: eight parameters of the selected device. `Device On` is excluded
//!   from the encoders and moved to the `d8` button.
//! - Track volumes: eight track volumes at a time. The master wheel moves focus
//!   by one track; the left/right arrows move by eight tracks.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_ableton::{
    AbletonClient, AbletonState, DEFAULT_CONTROL_PORT, DEFAULT_FEEDBACK_PORT, DeviceState,
    ParameterState,
};
use mk3_display::Canvas;
use mk3_hardware::{DeviceEvent, Mk3Display, Mk3Hid};
use mk3_midi::{ControlTracker, InputEvent};
use mk3_palette as palette;
use mk3_protocol::{
    ColorRgb, ControllerConfig, DISPLAY_WIDTH, DisplayFormat, DisplayId, blank_button_leds,
    set_named_button_led,
};

use crate::dashboard::{BG, BORDER, CYAN, DIM, GRAY, GREEN, PANEL, RED, WHITE, YELLOW};

const VOLUME_STEP: f64 = 0.001;
const PAN_STEP: f64 = 0.002;
const SEND_STEP: f64 = 0.001;
const PARAMETER_STEP: f64 = 0.002;
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);
const ENCODER_CELLS: usize = 8;
const PAGE_LED_DIM: u8 = 4;
const NAV_LED_DIM: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Channel,
    Device,
    Mixer,
}

impl Page {
    fn title(self, state: &AbletonState, selected_device: usize, bank_start: usize) -> String {
        match self {
            Self::Channel => "CHANNEL".to_string(),
            Self::Device => format!(
                "DEVICE {}/{}",
                selected_device + 1,
                state.devices.len().max(1)
            ),
            Self::Mixer => format!(
                "MIXER {}-{}",
                bank_start + 1,
                (bank_start + 8).min(state.tracks.len())
            ),
        }
    }
}

struct ViewState {
    page: Page,
    bank_start: usize,
    focus: usize,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            page: Page::Channel,
            bank_start: 0,
            focus: 0,
        }
    }
}

impl ViewState {
    fn sync_to_track(&mut self, track: i32) {
        if track >= 0 {
            self.focus = track as usize;
            self.bank_start = (self.focus / 8) * 8;
        }
    }

    fn enter(&mut self, page: Page, state: &AbletonState) {
        self.page = page;
        self.sync_to_track(state.selected_track);
    }
}

#[derive(Default)]
struct PendingMixer {
    track: Option<usize>,
    device: Option<usize>,
    volume: f64,
    pan: f64,
    sends: [f64; 6],
    parameters: [f64; 8],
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
        self.sends = [0.0; 6];
        self.clear_parameters();
    }

    fn clear_parameters(&mut self) {
        self.device = None;
        self.parameters = [0.0; 8];
    }
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, default_value_t = DEFAULT_CONTROL_PORT)]
    pub control_port: u16,
    #[arg(long, default_value_t = DEFAULT_FEEDBACK_PORT)]
    pub feedback_port: u16,
    /// Do not open the MK3 display interface.
    #[arg(long)]
    pub no_display: bool,
    /// Display refresh rate.
    #[arg(long, default_value_t = 15)]
    pub fps: u32,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    let client = AbletonClient::new(args.control_port, args.feedback_port)
        .context("failed to create Ableton client")?;
    let config = ControllerConfig::load_embedded()?;
    let hid = Mk3Hid::open()?;
    println!("MK3 connected: {}", hid.summary.path);
    let stop = Arc::new(AtomicBool::new(false));
    let reader = hid.spawn_reader(config.clone(), stop)?;
    let mut leds_ok = true;

    let mut display = if args.no_display {
        None
    } else {
        match Mk3Display::open() {
            Ok(display) => Some(display),
            Err(error) => {
                eprintln!("Display unavailable: {error:#}");
                None
            }
        }
    };
    let mut left = Canvas::mk3();
    let mut right = Canvas::mk3();

    println!("Waiting for Ableton state; keep OpenMachina selected as the Control Surface.");
    let mut state = AbletonState::default();
    let mut have_state = false;
    let mut selected_device = 0usize;
    let mut view = ViewState::default();
    let mut last_selected_track = i32::MIN;
    let mut last_encoder = Instant::now() - Duration::from_secs(1);
    let mut pending = PendingMixer::default();
    let mut last_flush = Instant::now();
    let mut tracker = ControlTracker::new();
    let mut last_render = Instant::now() - Duration::from_secs(1);
    let render_period = Duration::from_secs_f32(1.0 / args.fps.max(1) as f32);
    let started = Instant::now();
    let mut last_state_print = Instant::now();

    loop {
        if let Some(seconds) = args.seconds {
            if started.elapsed() >= Duration::from_secs(seconds) {
                break;
            }
        }

        if let Ok(Some(mut next)) = client.try_recv_state() {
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
                view.sync_to_track(state.selected_track);
                println!("Ableton state connected.");
            }
            if selected_device >= state.devices.len() {
                selected_device = state.devices.len().saturating_sub(1);
            }
            if last_selected_track != state.selected_track {
                last_selected_track = state.selected_track;
                view.sync_to_track(state.selected_track);
            }
        }

        while let Ok(event) = reader.events.try_recv() {
            match event {
                DeviceEvent::Connected => {}
                DeviceEvent::Controls(frame) => {
                    for input in tracker.update_controls(&frame) {
                        if matches!(&input, InputEvent::Encoder { .. }) {
                            last_encoder = Instant::now();
                        }
                        handle_input(
                            &client,
                            &mut state,
                            &mut selected_device,
                            &mut pending,
                            &mut view,
                            input,
                        )?;
                    }
                }
                DeviceEvent::Pads(report) => {
                    for input in tracker.update_pads(&report) {
                        handle_input(
                            &client,
                            &mut state,
                            &mut selected_device,
                            &mut pending,
                            &mut view,
                            input,
                        )?;
                    }
                }
                DeviceEvent::Disconnected(error) => {
                    eprintln!("MK3 disconnected: {error}");
                }
                DeviceEvent::Error(error) => {
                    eprintln!("MK3 input error: {error}");
                }
            }
        }

        if last_flush.elapsed() >= FLUSH_INTERVAL {
            flush_mixer(&client, &mut pending, &state, selected_device)?;
            last_flush = Instant::now();
        }

        if last_render.elapsed() >= render_period {
            last_render = Instant::now();
            draw_state(
                &mut left,
                &mut right,
                &state,
                &view,
                selected_device,
                have_state,
            );
            if let Some(active) = display.as_ref() {
                let result = send_updates(active, DisplayId::Left, &mut left)
                    .and_then(|_| send_updates(active, DisplayId::Right, &mut right));
                if let Err(error) = result {
                    eprintln!("Display lost: {error:#}");
                    display = None;
                }
            }
            if leds_ok {
                if let Err(error) = update_leds(&hid, &config, &state, have_state, &view) {
                    eprintln!("LED update failed: {error:#}");
                    leds_ok = false;
                }
            }
        }

        if last_state_print.elapsed() >= Duration::from_secs(2) {
            last_state_print = Instant::now();
            if have_state {
                let name = state
                    .selected_track()
                    .map(|track| track.name.as_str())
                    .unwrap_or("<none>");
                println!(
                    "page={:?} track={} ({}) playing={} volume={:.2} pan={:+.2}",
                    view.page,
                    state.selected_track,
                    name,
                    state.playing,
                    state
                        .selected_track()
                        .map(|track| track.volume)
                        .unwrap_or(0.0),
                    state.selected_track().map(|track| track.pan).unwrap_or(0.0),
                );
            }
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    flush_mixer(&client, &mut pending, &state, selected_device)?;
    // Do not leave transport/group/pad LEDs stuck on after the process exits.
    let _ = update_leds(
        &hid,
        &config,
        &AbletonState::default(),
        false,
        &ViewState::default(),
    );
    println!("Live control surface stopped.");
    Ok(())
}

fn handle_input(
    client: &AbletonClient,
    state: &mut AbletonState,
    selected_device: &mut usize,
    pending: &mut PendingMixer,
    view: &mut ViewState,
    input: InputEvent,
) -> Result<()> {
    match input {
        InputEvent::Button { name, pressed } if pressed => {
            if matches!(
                name.as_str(),
                "play"
                    | "stop"
                    | "recCountIn"
                    | "muteChoke"
                    | "solo"
                    | "mixer"
                    | "plugin"
                    | "channelMidi"
                    | "arrowLeft"
                    | "arrowRight"
                    | "d1"
                    | "d2"
                    | "d8"
                    | "scene"
            ) || name.starts_with('g')
            {
                println!("[LIVE] button {name}");
            }

            if name == "mixer" {
                pending.clear();
                view.enter(Page::Mixer, state);
            } else if name == "plugin" {
                pending.clear();
                view.enter(Page::Device, state);
            } else if name == "channelMidi" {
                pending.clear();
                view.enter(Page::Channel, state);
            } else if name == "play" {
                client.play()?;
            } else if name == "stop" {
                client.stop()?;
            } else if name == "recCountIn" {
                client.record(None)?;
            } else if name == "muteChoke" {
                let muted = !state
                    .selected_track()
                    .map(|track| track.mute)
                    .unwrap_or(false);
                client.set_mute(muted)?;
                if let Some(track) = state.tracks.get_mut(state.selected_track.max(0) as usize) {
                    track.mute = muted;
                }
            } else if name == "solo" {
                let solo = !state
                    .selected_track()
                    .map(|track| track.solo)
                    .unwrap_or(false);
                client.set_solo(solo)?;
                if let Some(track) = state.tracks.get_mut(state.selected_track.max(0) as usize) {
                    track.solo = solo;
                }
            } else if let Some(index) = name
                .strip_prefix('g')
                .and_then(|value| value.parse::<usize>().ok())
            {
                pending.clear();
                let track = if view.page == Page::Mixer {
                    view.bank_start + index.saturating_sub(1)
                } else {
                    index.saturating_sub(1)
                };
                select_track(client, state, view, track)?;
            } else if name == "arrowLeft" || name == "arrowRight" {
                pending.clear();
                if view.page == Page::Mixer {
                    let step = if name == "arrowRight" { 8 } else { -8 };
                    let max_bank = state.tracks.len().saturating_sub(1) / 8 * 8;
                    let next = (view.bank_start as i32 + step).clamp(0, max_bank as i32) as usize;
                    view.bank_start = next;
                    view.focus = next;
                    select_track(client, state, view, next)?;
                } else {
                    let step = if name == "arrowRight" { 1 } else { -1 };
                    let next = (state.selected_track + step)
                        .clamp(0, state.tracks.len().saturating_sub(1) as i32)
                        as usize;
                    select_track(client, state, view, next)?;
                }
            } else if name == "d1" {
                pending.clear_parameters();
                *selected_device = selected_device.saturating_sub(1);
            } else if name == "d2" {
                pending.clear_parameters();
                *selected_device = selected_device
                    .saturating_add(1)
                    .min(state.devices.len().saturating_sub(1));
            } else if name == "d8" {
                if let Some(device) = state.devices.get_mut(*selected_device) {
                    let enabled = device
                        .parameters
                        .iter()
                        .find(|parameter| parameter.name == "Device On")
                        .map(|parameter| parameter.value < 0.5)
                        .unwrap_or(true);
                    client.set_device_on(*selected_device, enabled)?;
                    if let Some(parameter) = device
                        .parameters
                        .iter_mut()
                        .find(|parameter| parameter.name == "Device On")
                    {
                        parameter.value = if enabled { 1.0 } else { 0.0 };
                    }
                }
            } else if name == "scene" {
                client.launch_scene(0)?;
            }
        }
        InputEvent::Pad { pad, pressed, .. } if pressed => {
            println!("[LIVE] pad {}", pad + 1);
            client.launch_clip(state.selected_track.max(0) as usize, pad as usize)?;
        }
        InputEvent::Encoder {
            name,
            delta,
            absolute: _,
        } if delta != 0 => {
            if matches!(
                name.as_str(),
                "k1" | "k2" | "k3" | "k4" | "k5" | "k6" | "k7" | "k8" | "master"
            ) {
                println!("[LIVE] encoder {name} delta={delta}");
            }
            handle_encoder(client, state, *selected_device, pending, view, &name, delta)?;
        }
        _ => {}
    }
    Ok(())
}

fn handle_encoder(
    client: &AbletonClient,
    state: &mut AbletonState,
    selected_device: usize,
    pending: &mut PendingMixer,
    view: &mut ViewState,
    name: &str,
    delta: i16,
) -> Result<()> {
    if name == "master" {
        pending.clear();
        if view.page == Page::Mixer {
            let count = state.tracks.len();
            if count == 0 {
                return Ok(());
            }
            let next = (view.focus as i32 + i32::from(delta)).clamp(0, count as i32 - 1) as usize;
            view.focus = next;
            view.bank_start = (next / 8) * 8;
            select_track(client, state, view, next)?;
        } else {
            let count = state.tracks.len();
            if count == 0 {
                return Ok(());
            }
            let next =
                (state.selected_track + i32::from(delta)).clamp(0, count as i32 - 1) as usize;
            select_track(client, state, view, next)?;
        }
        return Ok(());
    }

    let Some(encoder) = encoder_index(name) else {
        return Ok(());
    };
    let Some(track_index) = usize::try_from(state.selected_track).ok() else {
        return Ok(());
    };
    if state.tracks.get(track_index).is_none() {
        return Ok(());
    }

    match view.page {
        Page::Channel => {
            let delta = f64::from(delta);
            pending.track = Some(track_index);
            match encoder {
                0 => {
                    let step = delta * VOLUME_STEP;
                    pending.volume += step;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.volume = (track.volume + step).clamp(0.0, 1.0);
                    }
                }
                1 => {
                    let step = delta * PAN_STEP;
                    pending.pan += step;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.pan = (track.pan + step).clamp(-1.0, 1.0);
                    }
                }
                send_index => {
                    let send = send_index - 2;
                    if send < 6 {
                        let step = delta * SEND_STEP;
                        pending.sends[send] += step;
                        if let Some(track) = state.tracks.get_mut(track_index)
                            && let Some(parameter) = track.sends.get_mut(send)
                        {
                            *parameter = (*parameter + step).clamp(0.0, 1.0);
                        }
                    }
                }
            }
        }
        Page::Device => {
            let Some(device) = state.devices.get_mut(selected_device) else {
                return Ok(());
            };
            let indices = filtered_parameter_indices(device);
            let Some(original_index) = indices.get(encoder).copied() else {
                return Ok(());
            };
            let Some(parameter) = device.parameters.get_mut(original_index) else {
                return Ok(());
            };
            let step = f64::from(delta) * PARAMETER_STEP;
            pending.track = Some(track_index);
            pending.device = Some(selected_device);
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
        Page::Mixer => {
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
    client: &AbletonClient,
    state: &mut AbletonState,
    view: &mut ViewState,
    track: usize,
) -> Result<()> {
    if state.tracks.is_empty() {
        return Ok(());
    }
    let track = track.min(state.tracks.len() - 1);
    client.select_track(track)?;
    state.selected_track = track as i32;
    view.focus = track;
    view.bank_start = (track / 8) * 8;
    Ok(())
}

fn flush_mixer(
    client: &AbletonClient,
    pending: &mut PendingMixer,
    state: &AbletonState,
    selected_device: usize,
) -> Result<()> {
    if let Some(pending_track) = pending.track {
        let selected = usize::try_from(state.selected_track).ok();
        if selected != Some(pending_track) {
            pending.clear_selected();
        } else {
            if pending.volume.abs() > 1.0e-12 {
                client.adjust_volume(pending.volume)?;
                pending.volume = 0.0;
            }
            if pending.pan.abs() > 1.0e-12 {
                client.adjust_pan(pending.pan)?;
                pending.pan = 0.0;
            }
            for index in 0..pending.sends.len() {
                let delta = pending.sends[index];
                if delta.abs() > 1.0e-12 {
                    client.adjust_send(index, delta)?;
                    pending.sends[index] = 0.0;
                }
            }
        }
    }

    let keys: Vec<usize> = pending.track_volumes.keys().copied().collect();
    for track in keys {
        let delta = pending.track_volumes.remove(&track).unwrap_or(0.0);
        if delta.abs() > 1.0e-12 {
            client.adjust_track_volume(track, delta)?;
        }
    }

    if pending.device == Some(selected_device) {
        if let Some(device) = state.devices.get(selected_device) {
            let indices = filtered_parameter_indices(device);
            for encoder in 0..pending.parameters.len() {
                let delta = pending.parameters[encoder];
                if delta.abs() > 1.0e-12 {
                    if let Some(original_index) = indices.get(encoder).copied() {
                        client.adjust_device_parameter(selected_device, original_index, delta)?;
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

fn filtered_parameter_indices(device: &DeviceState) -> Vec<usize> {
    device
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, parameter)| parameter.name != "Device On")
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

fn update_leds(
    hid: &Mk3Hid,
    config: &ControllerConfig,
    state: &AbletonState,
    have_state: bool,
    view: &ViewState,
) -> Result<()> {
    let green = config.nearest_palette_index(ColorRgb::new(
        palette::GOOD.0,
        palette::GOOD.1,
        palette::GOOD.2,
    ));
    let red = config.nearest_palette_index(ColorRgb::new(
        palette::BAD.0,
        palette::BAD.1,
        palette::BAD.2,
    ));
    let amber = config.nearest_palette_index(ColorRgb::new(
        palette::ACCENT.0,
        palette::ACCENT.1,
        palette::ACCENT.2,
    ));
    let mut buttons = blank_button_leds();

    // Navigation buttons: dim when available, bright for the active page.
    // Slot 4 is the physical Mixer LED; slot 2 is Plugin, slot 1 is Channel.
    let page_mixer = if view.page == Page::Mixer {
        63
    } else {
        PAGE_LED_DIM
    };
    let page_device = if view.page == Page::Device {
        63
    } else {
        PAGE_LED_DIM
    };
    let page_channel = if view.page == Page::Channel {
        63
    } else {
        PAGE_LED_DIM
    };
    set_led_slot(&mut buttons, 4, if have_state { page_mixer } else { 0 });
    set_led_slot(&mut buttons, 2, if have_state { page_device } else { 0 });
    set_led_slot(&mut buttons, 1, if have_state { page_channel } else { 0 });

    let device_count = state.devices.len();
    set_led_slot(
        &mut buttons,
        13,
        if have_state && device_count > 1 {
            NAV_LED_DIM
        } else {
            0
        },
    );
    set_led_slot(
        &mut buttons,
        14,
        if have_state && device_count > 1 {
            NAV_LED_DIM
        } else {
            0
        },
    );
    set_led_slot(
        &mut buttons,
        20,
        if have_state && device_count > 0 {
            NAV_LED_DIM
        } else {
            0
        },
    );

    set_named_button_led(
        &mut buttons,
        config,
        "play",
        if have_state && state.playing { 63 } else { 0 },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "stop",
        if have_state && !state.playing { 63 } else { 0 },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "recCountIn",
        if have_state && state.recording { 63 } else { 0 },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "muteChoke",
        if have_state
            && state
                .selected_track()
                .map(|track| track.mute)
                .unwrap_or(false)
        {
            63
        } else {
            0
        },
    )?;
    set_named_button_led(
        &mut buttons,
        config,
        "solo",
        if have_state
            && state
                .selected_track()
                .map(|track| track.solo)
                .unwrap_or(false)
        {
            63
        } else {
            0
        },
    )?;
    for index in 1..=8 {
        let selected = have_state && state.selected_track == index - 1;
        set_named_button_led(
            &mut buttons,
            config,
            &format!("g{index}"),
            if selected { green } else { 0 },
        )?;
    }
    hid.set_button_leds(&buttons)?;

    let mut pads = [0u8; mk3_protocol::PAD_COUNT];
    if have_state && let Some(track) = state.selected_track() {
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

fn send_updates(display: &Mk3Display, id: DisplayId, canvas: &mut Canvas) -> Result<()> {
    for rect in canvas.updates() {
        let pixels = canvas.rect_pixels(rect);
        display.send_frame(DisplayFormat::Legacy16, id, rect, &pixels)?;
    }
    Ok(())
}

fn draw_state(
    left: &mut Canvas,
    right: &mut Canvas,
    state: &AbletonState,
    view: &ViewState,
    selected_device: usize,
    have_state: bool,
) {
    left.clear(BG);
    right.clear(BG);
    left.fill_rect(0, 0, DISPLAY_WIDTH as i32, 44, PANEL);
    right.fill_rect(0, 0, DISPLAY_WIDTH as i32, 44, PANEL);
    left.draw_text("OPENMACHINA LIVE", 16, 10, 3, WHITE);
    right.draw_text(
        &view.page.title(state, selected_device, view.bank_start),
        16,
        12,
        2,
        WHITE,
    );

    if !have_state {
        left.draw_text("WAITING FOR ABLETON", 40, 120, 2, YELLOW);
        right.draw_text("Select OpenMachina Remote Script", 28, 120, 2, GRAY);
        return;
    }

    let cells = build_cells(state, view, selected_device);
    let (left_cells, right_cells) = cells.split_at(4);
    draw_encoder_strip(left, left_cells, 4, 198);
    draw_encoder_strip(right, right_cells, 4, 198);

    match view.page {
        Page::Channel => draw_channel_main(left, right, state),
        Page::Device => draw_device_main(left, right, state, selected_device),
        Page::Mixer => draw_mixer_main(left, right, state, view),
    }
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
    selected_device: usize,
) -> [EncoderCell; ENCODER_CELLS] {
    let mut cells: [EncoderCell; ENCODER_CELLS] = std::array::from_fn(|_| EncoderCell::inactive());
    match view.page {
        Page::Channel => {
            if let Some(track) = state.selected_track() {
                cells[0] = EncoderCell {
                    label: "VOLUME".to_string(),
                    value: format!("{:.2}", track.volume),
                    fraction: track.volume as f32,
                    active: true,
                    focused: false,
                    color: GREEN,
                };
                cells[1] = EncoderCell {
                    label: "PAN".to_string(),
                    value: format!("{:+.2}", track.pan),
                    fraction: ((track.pan + 1.0) / 2.0) as f32,
                    active: true,
                    focused: false,
                    color: CYAN,
                };
                for (send, cell) in cells[2..].iter_mut().enumerate() {
                    let label = format!("SEND {}", (b'A' + send as u8) as char);
                    if let Some(value) = track.sends.get(send) {
                        *cell = EncoderCell {
                            label,
                            value: format!("{value:.2}"),
                            fraction: *value as f32,
                            active: true,
                            focused: false,
                            color: CYAN,
                        };
                    } else {
                        cell.label = label;
                    }
                }
            }
        }
        Page::Device => {
            if let Some(device) = state.devices.get(selected_device) {
                let indices = filtered_parameter_indices(device);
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
        Page::Mixer => {
            for (index, cell) in cells.iter_mut().enumerate() {
                let track_index = view.bank_start + index;
                if let Some(track) = state.tracks.get(track_index) {
                    *cell = EncoderCell {
                        label: truncate(&track.name, 12),
                        value: format!("{:.2}", track.volume),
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

fn draw_mixer_main(left: &mut Canvas, right: &mut Canvas, state: &AbletonState, view: &ViewState) {
    draw_track_volume_column(left, state, view, 0);
    draw_track_volume_column(right, state, view, 4);
    left.draw_text("wheel ±1   arrows ±8", 14, 184, 1, GRAY);
}

fn draw_track_volume_column(
    canvas: &mut Canvas,
    state: &AbletonState,
    view: &ViewState,
    start: usize,
) {
    for row in 0..4 {
        let track_index = view.bank_start + start + row;
        let y = 56 + row as i32 * 34;
        if let Some(track) = state.tracks.get(track_index) {
            let focused = track_index == view.focus;
            canvas.draw_text(
                &format!("{:>2} {}", track_index + 1, truncate(&track.name, 20)),
                14,
                y,
                1,
                if focused { WHITE } else { GRAY },
            );
            canvas.fill_rect(14, y + 12, 330, 12, DIM);
            canvas.fill_rect(
                14,
                y + 12,
                (330.0 * track.volume as f32) as i32,
                12,
                if focused { YELLOW } else { GREEN },
            );
        }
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

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect()
    }
}
