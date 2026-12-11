use anyhow::Result;
use mk3_ableton::AbletonCommand;
use mk3_audio::AudioState;
use mk3_config::Profile;
use mk3_live::{
    DisplayFont, LiveConfig, LivePageKind, LiveSnapshot, PreviewFrame, PreviewMixerScreen,
};
use mk3_midi::keyboard::PressureSettings;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};

use crate::ableton_service::AbletonSnapshot;
use crate::config::{self, AppSettings, SurfaceMode};
use crate::hardware::{self, HardwareInfo};
use crate::live_service;
use crate::midi_service::MidiStatus;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct Bootstrap {
    pub version: String,
    pub config_root: String,
    pub settings: AppSettings,
    pub live: LiveConfig,
    pub profile: Profile,
    pub hardware: HardwareInfo,
    pub ableton: AbletonSnapshot,
    pub live_status: LiveSnapshot,
    pub midi_status: MidiStatus,
    pub audio_status: AudioState,
    pub midi_ports: Vec<String>,
    pub default_pressure: PressureSettings,
    pub startup_warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SurfaceStatus {
    pub mode: SurfaceMode,
    pub live: LiveSnapshot,
    pub midi: MidiStatus,
}

fn text(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    let live = state
        .live
        .lock()
        .map_err(|_| "live lock poisoned".to_string())?
        .clone();
    let profile = state
        .profile
        .lock()
        .map_err(|_| "profile lock poisoned".to_string())?
        .clone();
    let ableton = state
        .ableton_status
        .lock()
        .map_err(|_| "Ableton lock poisoned".to_string())?
        .clone();
    let live_status = state
        .live_status
        .lock()
        .map_err(|_| "live status lock poisoned".to_string())?
        .clone();
    let midi_status = state
        .midi_status
        .lock()
        .map_err(|_| "MIDI status lock poisoned".to_string())?
        .clone();
    let audio_status = state
        .audio_status
        .lock()
        .map_err(|_| "audio status lock poisoned".to_string())?
        .clone();
    let midi_ports = hardware::midi_ports().unwrap_or_default();
    Ok(Bootstrap {
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_root: state.paths.base.to_string_lossy().to_string(),
        settings,
        live,
        profile,
        hardware: hardware::inspect_with_timeout(std::time::Duration::from_millis(750)),
        ableton,
        live_status,
        midi_status,
        audio_status,
        midi_ports,
        default_pressure: PressureSettings::default(),
        startup_warnings: state.startup_warnings.clone(),
    })
}

#[tauri::command]
pub fn save_settings(
    mut settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if settings.display_fps == 0 || settings.display_fps > 120 {
        return Err("display FPS must be between 1 and 120".to_string());
    }
    if !mk3_audio::valid_spectrum_bands(settings.spectrum_bands) {
        return Err("spectrum bands must be an even number between 12 and 256".to_string());
    }
    if settings.ableton_control_port == settings.ableton_feedback_port {
        return Err("Ableton control and feedback ports must differ".to_string());
    }
    config::normalize_led_colors(&mut settings).map_err(text)?;
    let led_colors = config::led_colors(&settings).map_err(text)?;
    let previous = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    let font_changed = previous.display_font != settings.display_font;
    let font_bytes = if font_changed {
        live_service::load_font(&settings.display_font).map_err(text)?
    } else {
        None
    };
    let paths = state.paths.clone();
    config::save_json(&paths.settings, &settings).map_err(text)?;
    *state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())? = settings.clone();
    *state
        .led_colors
        .lock()
        .map_err(|_| "LED colour lock poisoned".to_string())? = led_colors;
    state
        .audio_bands
        .store(settings.spectrum_bands, Ordering::Relaxed);
    if previous.audio_tap_port != settings.audio_tap_port {
        state.restart_audio(&app).map_err(text)?;
    }
    if previous.surface_mode != settings.surface_mode {
        state
            .set_surface_mode(&app, settings.surface_mode)
            .map_err(text)?;
    } else {
        if font_changed {
            state.update_display_font(font_bytes);
        }
        if previous.display_fps != settings.display_fps
            || previous.keyboard_output_port != settings.keyboard_output_port
        {
            state.restart_live(&app).map_err(text)?;
        }
        if previous.midi_output_port != settings.midi_output_port
            || previous.scale_pads != settings.scale_pads
        {
            state.restart_midi(&app).map_err(text)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn save_live_config(
    mut live: LiveConfig,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    live.keyboard.pressure = live.keyboard.pressure.clamped();
    live.validate().map_err(text)?;
    let paths = state.paths.clone();
    config::save_json(&paths.live, &live).map_err(text)?;
    *state
        .live
        .lock()
        .map_err(|_| "live lock poisoned".to_string())? = live;
    state.restart_live(&app).map_err(text)
}

fn current_midi_status(state: &AppState) -> Result<MidiStatus, String> {
    Ok(state
        .midi_status
        .lock()
        .map_err(|_| "MIDI status lock poisoned".to_string())?
        .clone())
}

fn current_surface_status(state: &AppState) -> Result<SurfaceStatus, String> {
    Ok(SurfaceStatus {
        mode: state.surface_mode().map_err(text)?,
        live: current_live_status(state)?,
        midi: current_midi_status(state)?,
    })
}

#[tauri::command]
pub fn get_surface_status(state: State<'_, AppState>) -> Result<SurfaceStatus, String> {
    current_surface_status(&state)
}

#[tauri::command]
pub fn get_midi_status(state: State<'_, AppState>) -> Result<MidiStatus, String> {
    current_midi_status(&state)
}

#[tauri::command]
pub fn set_surface_mode(
    mode: SurfaceMode,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SurfaceStatus, String> {
    state.set_surface_mode(&app, mode).map_err(text)?;
    current_surface_status(&state)
}

fn current_live_status(state: &AppState) -> Result<LiveSnapshot, String> {
    Ok(state
        .live_status
        .lock()
        .map_err(|_| "live status lock poisoned".to_string())?
        .clone())
}

#[tauri::command]
pub fn get_live_status(state: State<'_, AppState>) -> Result<LiveSnapshot, String> {
    current_live_status(&state)
}

#[tauri::command]
pub fn start_live(app: AppHandle, state: State<'_, AppState>) -> Result<LiveSnapshot, String> {
    state
        .set_surface_mode(&app, SurfaceMode::Live)
        .map_err(text)?;
    current_live_status(&state)
}

#[tauri::command]
pub fn stop_live(app: AppHandle, state: State<'_, AppState>) -> Result<LiveSnapshot, String> {
    state.stop_live(&app).map_err(text)?;
    current_live_status(&state)
}

#[tauri::command]
pub fn start_midi(app: AppHandle, state: State<'_, AppState>) -> Result<MidiStatus, String> {
    state
        .set_surface_mode(&app, SurfaceMode::Midi)
        .map_err(text)?;
    current_midi_status(&state)
}

#[tauri::command]
pub fn stop_midi(app: AppHandle, state: State<'_, AppState>) -> Result<MidiStatus, String> {
    state.stop_midi(&app).map_err(text)?;
    current_midi_status(&state)
}

#[tauri::command]
pub fn save_profile(
    profile: Profile,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    config::save_profile(&state.paths, &profile).map_err(text)?;
    *state
        .profile
        .lock()
        .map_err(|_| "profile lock poisoned".to_string())? = profile;
    state.restart_midi(&app).map_err(text)
}

#[tauri::command]
pub fn ableton_command(command: AbletonCommand, state: State<'_, AppState>) -> Result<(), String> {
    state
        .ableton_tx
        .lock()
        .map_err(|_| "Ableton channel lock poisoned".to_string())?
        .send(command)
        .map_err(|_| "Ableton service is not running".to_string())
}

#[tauri::command]
pub fn refresh_ableton(state: State<'_, AppState>) -> Result<(), String> {
    state
        .ableton_tx
        .lock()
        .map_err(|_| "Ableton channel lock poisoned".to_string())?
        .send(AbletonCommand::Refresh)
        .map_err(|_| "Ableton service is not running".to_string())
}

#[tauri::command]
pub fn get_audio_status(state: State<'_, AppState>) -> Result<AudioState, String> {
    Ok(state
        .audio_status
        .lock()
        .map_err(|_| "audio status lock poisoned".to_string())?
        .clone())
}

#[tauri::command]
pub fn get_ableton_status(state: State<'_, AppState>) -> Result<AbletonSnapshot, String> {
    Ok(state
        .ableton_status
        .lock()
        .map_err(|_| "Ableton lock poisoned".to_string())?
        .clone())
}

#[tauri::command]
pub fn refresh_hardware() -> HardwareInfo {
    hardware::inspect_with_timeout(std::time::Duration::from_millis(750))
}

#[tauri::command]
pub fn reconnect_hardware(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.reconnect_hardware(&app).map_err(text)
}

#[tauri::command]
pub fn list_midi_ports() -> Result<Vec<String>, String> {
    hardware::midi_ports().map_err(text)
}

#[tauri::command]
pub fn run_led_test(mode: String) -> Result<String, String> {
    hardware::run_led_test(&mode).map_err(text)
}

#[tauri::command]
pub fn run_display_test(pattern: String) -> Result<String, String> {
    hardware::run_display_test(&pattern).map_err(text)
}

/// Render both live-surface screens to packed RGBA8 without touching hardware.
#[tauri::command]
pub fn display_preview(
    view: String,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let (page, mixer_screen) = match view.as_str() {
        "channel" => (LivePageKind::Channel, PreviewMixerScreen::Tracks),
        "device" => (LivePageKind::Device, PreviewMixerScreen::Tracks),
        "mixer-tracks" => (LivePageKind::Mixer, PreviewMixerScreen::Tracks),
        "mixer-levels" => (LivePageKind::Mixer, PreviewMixerScreen::Levels),
        "mixer-spectrum" => (LivePageKind::Mixer, PreviewMixerScreen::Spectrum),
        other => return Err(format!("unknown display preview view: {other}")),
    };
    let live = state
        .live
        .lock()
        .map_err(|_| "live lock poisoned".to_string())?
        .clone();
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    let status = state
        .live_status
        .lock()
        .map_err(|_| "live status lock poisoned".to_string())?
        .clone();
    let ableton = state
        .ableton_status
        .lock()
        .map_err(|_| "Ableton lock poisoned".to_string())?;
    let have_state = ableton.state.is_some();
    let mut state_data = ableton.state.clone().unwrap_or_else(sample_state);
    if have_state {
        state_data.apply_meters(&ableton.meters);
    }
    drop(ableton);
    let audio_status = state
        .audio_status
        .lock()
        .map_err(|_| "audio status lock poisoned".to_string())?
        .clone();
    let tap_live = audio_status.tap.listening && !audio_status.tap.stale;
    let audio = if have_state || tap_live {
        audio_status
    } else {
        sample_audio()
    };
    let font = live_service::load_font(&settings.display_font)
        .ok()
        .flatten()
        .map(|bytes| DisplayFont::new(Some(bytes)));
    let (left, right) = mk3_live::render_preview(PreviewFrame {
        state: &state_data,
        live: &live,
        audio: Some(&audio),
        page,
        mixer_screen,
        device: status.device_index,
        bank_start: status.bank_start,
        focus: status.focus,
        have_state: true,
        font: font.as_deref(),
    })
    .map_err(text)?;
    let mut rgba = left.rgba();
    rgba.extend_from_slice(&right.rgba());
    Ok(tauri::ipc::Response::new(rgba))
}

fn sample_state() -> mk3_ableton::AbletonState {
    use mk3_ableton::{AbletonState, ClipState, DeviceState, ParameterState, TrackState};

    let names = [
        "Drums", "Bass", "Keys", "Pad", "Vox", "Guitar", "FX", "Master",
    ];
    let tracks = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let volume = 0.76 - index as f64 * 0.04;
            let meter = 0.62 - index as f64 * 0.05;
            TrackState {
                name: (*name).to_string(),
                volume,
                pan: (index as f64 - 3.0) * 0.08,
                sends: vec![0.24, 0.12, 0.06],
                clips: (0..8)
                    .map(|slot| ClipState {
                        has_clip: (index + slot) % 3 != 0,
                        is_playing: index == 0 && slot == 2,
                        is_recording: index == 4 && slot == 1,
                        is_triggered: false,
                    })
                    .collect(),
                output_meter_left: meter,
                output_meter_right: (meter - 0.04).max(0.0),
                output_meter_level: meter,
                ..TrackState::default()
            }
        })
        .collect();
    let parameters = [
        ("Coarse", 0.50),
        ("Fine", 0.44),
        ("Glide", 0.18),
        ("Filter", 0.68),
        ("Reso", 0.32),
        ("Env", 0.56),
        ("Spread", 0.40),
        ("Level", 0.72),
    ];
    AbletonState {
        tempo: 124.0,
        playing: true,
        selected_track: 0,
        scale_mode: true,
        scale_name: "Major".to_string(),
        root_note: 0,
        scale_intervals: vec![0, 2, 4, 5, 7, 9, 11],
        tracks,
        devices: vec![DeviceState {
            name: "Operator".to_string(),
            class_name: "Operator".to_string(),
            parameters: parameters
                .iter()
                .map(|(name, value)| ParameterState {
                    name: (*name).to_string(),
                    value: *value,
                    min: 0.0,
                    max: 1.0,
                })
                .collect(),
            ..DeviceState::default()
        }],
        ..AbletonState::default()
    }
}

fn sample_audio() -> mk3_audio::AudioState {
    let bands = 64;
    let mut tap = mk3_audio::AudioSnapshot::listening(57130, bands);
    tap.stale = false;
    tap.peak_l = 0.82;
    tap.peak_r = 0.76;
    tap.rms_l = 0.31;
    tap.rms_r = 0.28;
    tap.momentary_lufs = -12.4;
    tap.short_term_lufs = -11.9;
    tap.integrated_lufs = -14.3;
    tap.range_lu = 6.8;
    tap.sample_peak_dbfs = -0.9;
    tap.true_peak_dbtp = -0.6;
    tap.spectrum_l = sample_spectrum(bands, 0.0);
    tap.spectrum_r = sample_spectrum(bands, 4.0);
    mk3_audio::AudioState {
        tap,
        system: mk3_audio::SystemSnapshot::listening("Speakers".to_string()),
    }
}

fn sample_spectrum(bands: usize, tilt: f32) -> Vec<f32> {
    (0..bands)
        .map(|index| {
            let position = index as f32 / (bands - 1).max(1) as f32;
            let level_db = -18.0 - 34.0 * position + 6.0 * (position * 24.0).sin() - tilt;
            10f32.powf(level_db / 20.0)
        })
        .collect()
}
