use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use mk3_config::Profile;
use mk3_live::{LedColors, LiveConfig};
use mk3_protocol::{ColorRgb, ControllerConfig};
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
    pub spectrum_bands: usize,
    pub ableton_control_port: u16,
    pub ableton_feedback_port: u16,
    pub display_fps: u32,
    pub display_font: String,
    #[serde(default = "default_group_active_color")]
    pub group_active_color: String,
    #[serde(default = "default_group_inactive_color")]
    pub group_inactive_color: String,
    #[serde(default = "default_pad_playing_color")]
    pub pad_playing_color: String,
    #[serde(default = "default_pad_recording_color")]
    pub pad_recording_color: String,
    #[serde(default = "default_pad_loaded_color")]
    pub pad_loaded_color: String,
    pub midi_output_port: String,
    pub keyboard_output_port: String,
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
            spectrum_bands: 12,
            ableton_control_port: 57131,
            ableton_feedback_port: 57132,
            display_fps: 30,
            display_font: "IBM Plex Mono (embedded)".to_string(),
            group_active_color: default_group_active_color(),
            group_inactive_color: default_group_inactive_color(),
            pad_playing_color: default_pad_playing_color(),
            pad_recording_color: default_pad_recording_color(),
            pad_loaded_color: default_pad_loaded_color(),
            midi_output_port: "Maschine MK3 Ctrl MIDI".to_string(),
            keyboard_output_port: "OpenMachina Keyboard (A)".to_string(),
            scale_pads: true,
            surface_mode: SurfaceMode::Live,
            start_minimized: false,
            demo_mode: false,
            ableton_auto_connect: true,
        }
    }
}

fn default_group_active_color() -> String {
    "#00ff00".to_string()
}

fn default_group_inactive_color() -> String {
    "#002800".to_string()
}

fn default_pad_playing_color() -> String {
    "#00ff30".to_string()
}

fn default_pad_recording_color() -> String {
    "#ff3038".to_string()
}

fn default_pad_loaded_color() -> String {
    "#ff8030".to_string()
}

pub fn parse_hex_color(value: &str) -> Result<ColorRgb> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() {
        bail!("colour must be a #rrggbb value");
    }
    let red = u8::from_str_radix(&hex[0..2], 16).context("invalid red channel")?;
    let green = u8::from_str_radix(&hex[2..4], 16).context("invalid green channel")?;
    let blue = u8::from_str_radix(&hex[4..6], 16).context("invalid blue channel")?;
    Ok(ColorRgb::new(red, green, blue))
}

pub fn led_colors(settings: &AppSettings) -> Result<LedColors> {
    Ok(LedColors {
        group_active: parse_hex_color(&settings.group_active_color)
            .context("invalid active group colour")?,
        group_inactive: parse_hex_color(&settings.group_inactive_color)
            .context("invalid inactive group colour")?,
        pad_playing: parse_hex_color(&settings.pad_playing_color)
            .context("invalid playing pad colour")?,
        pad_recording: parse_hex_color(&settings.pad_recording_color)
            .context("invalid recording pad colour")?,
        pad_loaded: parse_hex_color(&settings.pad_loaded_color)
            .context("invalid loaded pad colour")?,
    })
}

/// Snap the editable LED colour strings to exact indexed-palette values.
/// The MK3 cannot display arbitrary RGB, so storing the quantised value keeps
/// the shell selection and hardware output in sync.
pub fn normalize_led_colors(settings: &mut AppSettings) -> Result<bool> {
    let config = ControllerConfig::load_embedded()
        .map_err(|error| anyhow::anyhow!("failed to load MK3 LED palette: {error}"))?;
    let mut changed = false;
    for value in [
        &mut settings.group_active_color,
        &mut settings.group_inactive_color,
        &mut settings.pad_playing_color,
        &mut settings.pad_recording_color,
        &mut settings.pad_loaded_color,
    ] {
        let color = parse_hex_color(value)?;
        let index = config.nearest_palette_index(color) as usize;
        let entry = &config.indexed_led_mapping[index];
        let hex = format!("#{:02x}{:02x}{:02x}", entry.red, entry.green, entry.blue);
        if *value != hex {
            *value = hex;
            changed = true;
        }
    }
    Ok(changed)
}

pub fn load_settings(paths: &AppPaths) -> Result<AppSettings> {
    let mut settings = load_or_default(&paths.settings, AppSettings::default)?;
    let bands = mk3_audio::normalize_spectrum_bands(settings.spectrum_bands);
    let bands_changed = bands != settings.spectrum_bands;
    settings.spectrum_bands = bands;
    let colors_changed = normalize_led_colors(&mut settings)?;
    if colors_changed || bands_changed {
        save_json(&paths.settings, &settings)?;
    }
    Ok(settings)
}

pub fn load_live(paths: &AppPaths) -> Result<LiveConfig> {
    let mut live: LiveConfig = load_or_default(&paths.live, LiveConfig::default)?;
    live.keyboard.pressure = live.keyboard.pressure.clamped();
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

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_vec_pretty(value)?;
    mk3_config::write_atomic(path, &text)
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

    #[test]
    fn default_spectrum_bands_is_twelve() {
        assert_eq!(AppSettings::default().spectrum_bands, 12);
    }

    #[test]
    fn default_led_colors_parse() {
        let colors = led_colors(&AppSettings::default()).unwrap();
        assert_eq!(colors.group_active, ColorRgb::new(0, 255, 0));
        assert_eq!(colors.group_inactive, ColorRgb::new(0, 40, 0));
    }

    #[test]
    fn normalizes_colors_to_palette() {
        let mut settings = AppSettings {
            group_active_color: "#7bcf9b".to_string(),
            pad_loaded_color: "#ffffff".to_string(),
            ..AppSettings::default()
        };
        assert!(normalize_led_colors(&mut settings).unwrap());
        let config = ControllerConfig::load_embedded().unwrap();
        let green_index = config.nearest_palette_index(ColorRgb::new(123, 207, 155)) as usize;
        let green = &config.indexed_led_mapping[green_index];
        assert_eq!(
            settings.group_active_color,
            format!("#{:02x}{:02x}{:02x}", green.red, green.green, green.blue)
        );
        let white_index = config.nearest_palette_index(ColorRgb::WHITE) as usize;
        let white = &config.indexed_led_mapping[white_index];
        assert_eq!(
            settings.pad_loaded_color,
            format!("#{:02x}{:02x}{:02x}", white.red, white.green, white.blue)
        );
        assert!(!normalize_led_colors(&mut settings).unwrap());
    }

    #[test]
    fn parses_and_rejects_hex_colors() {
        assert_eq!(
            parse_hex_color("#7BCF9B").unwrap(),
            ColorRgb::new(123, 207, 155)
        );
        assert!(parse_hex_color("7bcF9b").is_ok());
        assert!(parse_hex_color("not-a-colour").is_err());
        assert!(parse_hex_color("#12345").is_err());
    }
}
