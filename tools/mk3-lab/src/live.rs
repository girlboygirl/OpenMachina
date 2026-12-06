//! MK3 control surface for Ableton Live.
//!
//! The default mapping is intentionally small and direct:
//! - Play / Stop / Record: transport.
//! - Group buttons 1..8: select track.
//! - Left / Right arrows: previous / next track.
//! - Pads 1..16: launch the matching clip in the selected track.
//! - k1 / k2: selected-track volume / pan.
//! - k3 / k4: sends 1 / 2.
//! - k5..k8: parameters 1..4 of the selected device.
//! - master wheel: previous / next track.
//! - d1 / d2: previous / next device.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_ableton::{AbletonClient, AbletonState, DEFAULT_CONTROL_PORT, DEFAULT_FEEDBACK_PORT};
use mk3_display::Canvas;
use mk3_hardware::{DeviceEvent, Mk3Display, Mk3Hid};
use mk3_midi::{ControlTracker, InputEvent};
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

#[derive(Default)]
struct PendingMixer {
    track: Option<usize>,
    device: Option<usize>,
    volume: f64,
    pan: f64,
    sends: [f64; 2],
    parameters: [f64; 4],
}

impl PendingMixer {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn clear_parameters(&mut self) {
        self.device = None;
        self.parameters = [0.0; 4];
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
    let mut last_encoder = Instant::now() - Duration::from_secs(1);
    let mut tracker = ControlTracker::new();
    let mut pending = PendingMixer::default();
    let mut last_flush = Instant::now();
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
            if last_encoder.elapsed() < Duration::from_millis(400)
                && next.selected_track == state.selected_track
            {
                // Ableton's state feed is slower than the encoder. Keep the
                // locally accumulated mixer/device values while the user is
                // actively turning, then accept the authoritative state once
                // the encoder has been quiet briefly.
                if let Some(local) = state.selected_track().cloned()
                    && let Some(track) = next.tracks.get_mut(state.selected_track as usize)
                {
                    track.volume = local.volume;
                    track.pan = local.pan;
                    track.sends = local.sends;
                }
                if !state.devices.is_empty() {
                    next.devices = state.devices.clone();
                }
            }
            state = next;
            if !have_state {
                have_state = true;
                println!("Ableton state connected.");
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
            flush_mixer(&client, &mut pending, state.selected_track, selected_device)?;
            last_flush = Instant::now();
        }

        if last_render.elapsed() >= render_period {
            last_render = Instant::now();
            draw_state(&mut left, &mut right, &state, selected_device, have_state);
            if let Some(active) = display.as_ref() {
                let result = send_updates(active, DisplayId::Left, &mut left)
                    .and_then(|_| send_updates(active, DisplayId::Right, &mut right));
                if let Err(error) = result {
                    eprintln!("Display lost: {error:#}");
                    display = None;
                }
            }
            if leds_ok {
                if let Err(error) = update_leds(&hid, &config, &state, have_state) {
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
                    "track={} ({}) playing={} recording={} volume={:.2} pan={:+.2}",
                    state.selected_track,
                    name,
                    state.playing,
                    state.recording,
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

    flush_mixer(&client, &mut pending, state.selected_track, selected_device)?;
    // Do not leave transport/group/pad LEDs stuck on after the process exits.
    let _ = update_leds(&hid, &config, &AbletonState::default(), false);
    println!("Live control surface stopped.");
    Ok(())
}

fn handle_input(
    client: &AbletonClient,
    state: &mut AbletonState,
    selected_device: &mut usize,
    pending: &mut PendingMixer,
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
                    | "arrowLeft"
                    | "arrowRight"
                    | "d1"
                    | "d2"
                    | "scene"
            ) || name.starts_with('g')
            {
                println!("[LIVE] button {name}");
            }
            if name == "play" {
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
                client.select_track(index.saturating_sub(1))?;
            } else if name == "arrowLeft" {
                pending.clear();
                let index = (state.selected_track - 1).max(0);
                client.select_track(index as usize)?;
            } else if name == "arrowRight" {
                pending.clear();
                let count = state.tracks.len().max(1);
                let index = (state.selected_track + 1).min(count as i32 - 1);
                client.select_track(index as usize)?;
            } else if name == "d1" {
                pending.clear_parameters();
                *selected_device = selected_device.saturating_sub(1);
            } else if name == "d2" {
                pending.clear_parameters();
                *selected_device = selected_device.saturating_add(1);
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
            if name == "master" {
                pending.clear();
                let count = state.tracks.len().max(1);
                let index = (state.selected_track + i32::from(delta)).clamp(0, count as i32 - 1);
                client.select_track(index as usize)?;
                return Ok(());
            }
            let Some(track_index) = usize::try_from(state.selected_track).ok() else {
                return Ok(());
            };
            if state.tracks.get(track_index).is_none() {
                return Ok(());
            }
            match name.as_str() {
                "k1" => {
                    let delta = f64::from(delta) * VOLUME_STEP;
                    pending.track = Some(track_index);
                    pending.volume += delta;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.volume = (track.volume + delta).clamp(0.0, 1.0);
                    }
                }
                "k2" => {
                    let delta = f64::from(delta) * PAN_STEP;
                    pending.track = Some(track_index);
                    pending.pan += delta;
                    if let Some(track) = state.tracks.get_mut(track_index) {
                        track.pan = (track.pan + delta).clamp(-1.0, 1.0);
                    }
                }
                "k3" | "k4" => {
                    let send_index = if name == "k3" { 0 } else { 1 };
                    let delta = f64::from(delta) * SEND_STEP;
                    pending.track = Some(track_index);
                    pending.sends[send_index] += delta;
                    if let Some(track) = state.tracks.get_mut(track_index)
                        && let Some(send) = track.sends.get_mut(send_index)
                    {
                        *send = (*send + delta).clamp(0.0, 1.0);
                    }
                }
                "k5" | "k6" | "k7" | "k8" => {
                    let parameter_index = parameter_index(&name);
                    let device = state.devices.get_mut(*selected_device);
                    let Some(device) = device else {
                        return Ok(());
                    };
                    let Some(parameter) = device.parameters.get_mut(parameter_index) else {
                        return Ok(());
                    };
                    let delta = f64::from(delta) * PARAMETER_STEP;
                    pending.track = Some(track_index);
                    pending.device = Some(*selected_device);
                    pending.parameters[parameter_index] += delta;
                    let range = parameter.max - parameter.min;
                    let normalized = if range.abs() > f64::EPSILON {
                        (parameter.value - parameter.min) / range
                    } else {
                        0.0
                    };
                    let next = (normalized + delta).clamp(0.0, 1.0);
                    parameter.value = parameter.min + next * range;
                }
                _ => {}
            }
        }
        _ => {}
    }
    Ok(())
}

fn flush_mixer(
    client: &AbletonClient,
    pending: &mut PendingMixer,
    selected_track: i32,
    selected_device: usize,
) -> Result<()> {
    let Some(pending_track) = pending.track else {
        return Ok(());
    };
    let Ok(selected_track) = usize::try_from(selected_track) else {
        pending.clear();
        return Ok(());
    };
    if pending_track != selected_track {
        pending.clear();
        return Ok(());
    }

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

    if pending.device == Some(selected_device) {
        for index in 0..pending.parameters.len() {
            let delta = pending.parameters[index];
            if delta.abs() > 1.0e-12 {
                client.adjust_device_parameter(selected_device, index, delta)?;
                pending.parameters[index] = 0.0;
            }
        }
    } else if pending.device.is_some() {
        pending.clear_parameters();
    }

    Ok(())
}

fn parameter_index(name: &str) -> usize {
    name[1..].parse::<usize>().unwrap_or(1) - 5
}

fn update_leds(
    hid: &Mk3Hid,
    config: &ControllerConfig,
    state: &AbletonState,
    have_state: bool,
) -> Result<()> {
    let green = config.nearest_palette_index(ColorRgb::new(0, 220, 80));
    let red = config.nearest_palette_index(ColorRgb::new(240, 40, 50));
    let blue = config.nearest_palette_index(ColorRgb::new(40, 150, 255));
    let mut buttons = blank_button_leds();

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
                blue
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
    selected_device: usize,
    have_state: bool,
) {
    left.clear(BG);
    right.clear(BG);
    left.fill_rect(0, 0, DISPLAY_WIDTH as i32, 48, PANEL);
    right.fill_rect(0, 0, DISPLAY_WIDTH as i32, 48, PANEL);
    left.draw_text("OPENMACHINA LIVE", 18, 12, 3, WHITE);
    right.draw_text("LIVE CONTROL", 18, 12, 3, WHITE);

    if !have_state {
        left.draw_text("WAITING FOR ABLETON", 40, 120, 2, YELLOW);
        right.draw_text("Select OpenMachina Remote Script", 28, 120, 2, GRAY);
        return;
    }

    let track_name = state
        .selected_track()
        .map(|track| track.name.as_str())
        .unwrap_or("<no track>");
    left.draw_text(track_name, 24, 64, 3, WHITE);
    left.draw_text(
        if state.playing { "PLAYING" } else { "STOPPED" },
        330,
        70,
        2,
        if state.playing { GREEN } else { GRAY },
    );
    if state.recording {
        left.draw_text("REC", 420, 70, 2, RED);
    }

    if let Some(track) = state.selected_track() {
        left.draw_text("VOLUME", 24, 115, 2, GRAY);
        draw_horizontal_bar(left, 120, 115, 320, 20, track.volume as f32, GREEN);
        left.draw_text("PAN", 24, 150, 2, GRAY);
        draw_bipolar_bar(left, 120, 150, 320, 20, track.pan as f32);
        left.draw_text("SEND A", 24, 185, 2, GRAY);
        draw_horizontal_bar(
            left,
            120,
            185,
            320,
            20,
            track.sends.first().copied().unwrap_or(0.0) as f32,
            CYAN,
        );
        left.draw_text("SEND B", 24, 220, 2, GRAY);
        draw_horizontal_bar(
            left,
            120,
            220,
            320,
            20,
            track.sends.get(1).copied().unwrap_or(0.0) as f32,
            CYAN,
        );
    }

    right.draw_text("TRACKS", 18, 64, 2, GRAY);
    for (index, track) in state.tracks.iter().take(6).enumerate() {
        let y = 90 + index as i32 * 22;
        let selected = index as i32 == state.selected_track;
        right.draw_text(
            &format!("{:>2} {}", index + 1, truncate(&track.name, 18)),
            18,
            y,
            2,
            if selected { WHITE } else { GRAY },
        );
        if selected {
            right.fill_rect(14, y - 2, 3, 18, GREEN);
        }
    }

    if let Some(track) = state.selected_track() {
        for (slot, clip) in track.clips.iter().take(8).enumerate() {
            let x = 20 + slot as i32 * 28;
            let color = if clip.is_playing {
                GREEN
            } else if clip.is_recording {
                RED
            } else if clip.has_clip {
                CYAN
            } else {
                DIM
            };
            right.fill_rect(x, 235, 20, 20, color);
        }
    }

    right.draw_text("DEVICE", 20, 270, 2, GRAY);
    if let Some(device) = state.devices.get(selected_device) {
        right.draw_text(&truncate(&device.name, 26), 100, 270, 2, CYAN);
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
