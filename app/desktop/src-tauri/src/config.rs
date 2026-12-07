use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use mk3_config::Profile;
use mk3_live::LiveConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub base: PathBuf,
    pub settings: PathBuf,
    pub live: PathBuf,
    pub profile: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("OpenMachina");
        fs::create_dir_all(base.join("profiles"))?;
        Ok(Self {
            settings: base.join("settings.json"),
            live: base.join("live.json"),
            profile: base.join("profiles").join("default.json"),
            base,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceMode {
    #[default]
    Live,
    Midi,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub audio_tap_port: u16,
    pub ableton_control_port: u16,
    pub ableton_feedback_port: u16,
    pub display_fps: u32,
    pub display_font: String,
    pub midi_output_port: String,
    pub scale_pads: bool,
    pub surface_mode: SurfaceMode,
    pub start_minimized: bool,
    pub demo_mode: bool,
    pub ableton_auto_connect: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            audio_tap_port: 57130,
            ableton_control_port: 57131,
            ableton_feedback_port: 57132,
            display_fps: 30,
            display_font: "IBM Plex Mono (embedded)".to_string(),
            midi_output_port: "Maschine MK3 Ctrl MIDI".to_string(),
            scale_pads: true,
            surface_mode: SurfaceMode::Live,
            start_minimized: false,
            demo_mode: false,
            ableton_auto_connect: true,
        }
    }
}

pub fn load_settings(paths: &AppPaths) -> Result<AppSettings> {
    load_or_default(&paths.settings, AppSettings::default)
}

pub fn load_live(paths: &AppPaths) -> Result<LiveConfig> {
    let live: LiveConfig = load_or_default(&paths.live, LiveConfig::default)?;
    live.validate()?;
    Ok(live)
}

pub fn load_profile(paths: &AppPaths) -> Result<Profile> {
    if paths.profile.exists() {
        Profile::load(&paths.profile)
    } else {
        let profile = mk3_config::embedded_default()?;
        profile.save(&paths.profile)?;
        Ok(profile)
    }
}

pub fn save_json<T: Serialize>(path: &PathBuf, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(value)?)
        .with_context(|| format!("failed to write {}", path.display()))
}

pub fn save_profile(paths: &AppPaths, profile: &Profile) -> Result<()> {
    let device = mk3_protocol::ControllerConfig::load_embedded()?;
    profile.validate(&device)?;
    profile.save(&paths.profile)
}

fn load_or_default<T>(path: &PathBuf, default: impl FnOnce() -> T) -> Result<T>
where
    T: for<'de> Deserialize<'de> + Serialize,
{
    if path.exists() {
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
    } else {
        let value = default();
        save_json(path, &value)?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_display_fps_is_thirty() {
        assert_eq!(AppSettings::default().display_fps, 30);
    }
}
