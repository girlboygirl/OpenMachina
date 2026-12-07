use anyhow::Result;
use mk3_config::Profile;
use serde::Serialize;
use tauri::State;

use crate::ableton_service::{AbletonCommand, AbletonSnapshot};
use crate::config::{self, AppSettings, LiveConfig};
use crate::hardware::{self, HardwareInfo};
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
    pub midi_ports: Vec<String>,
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
    let midi_ports = hardware::midi_ports().unwrap_or_default();
    Ok(Bootstrap {
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_root: state.paths.base.to_string_lossy().to_string(),
        settings,
        live,
        profile,
        hardware: hardware::inspect(),
        ableton,
        midi_ports,
    })
}

#[tauri::command]
pub fn save_settings(settings: AppSettings, state: State<'_, AppState>) -> Result<(), String> {
    if settings.display_fps == 0 || settings.display_fps > 120 {
        return Err("display FPS must be between 1 and 120".to_string());
    }
    if settings.ableton_control_port == settings.ableton_feedback_port {
        return Err("Ableton control and feedback ports must differ".to_string());
    }
    let paths = state.paths.clone();
    config::save_json(&paths.settings, &settings).map_err(text)?;
    *state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())? = settings;
    Ok(())
}

#[tauri::command]
pub fn save_live_config(live: LiveConfig, state: State<'_, AppState>) -> Result<(), String> {
    live.validate().map_err(text)?;
    let paths = state.paths.clone();
    config::save_json(&paths.live, &live).map_err(text)?;
    *state
        .live
        .lock()
        .map_err(|_| "live lock poisoned".to_string())? = live;
    Ok(())
}

#[tauri::command]
pub fn save_profile(profile: Profile, state: State<'_, AppState>) -> Result<(), String> {
    config::save_profile(&state.paths, &profile).map_err(text)?;
    *state
        .profile
        .lock()
        .map_err(|_| "profile lock poisoned".to_string())? = profile;
    Ok(())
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
pub fn get_ableton_status(state: State<'_, AppState>) -> Result<AbletonSnapshot, String> {
    Ok(state
        .ableton_status
        .lock()
        .map_err(|_| "Ableton lock poisoned".to_string())?
        .clone())
}

#[tauri::command]
pub fn refresh_hardware() -> HardwareInfo {
    hardware::inspect()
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
