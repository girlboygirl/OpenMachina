use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use mk3_config::Profile;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub audio_tap_port: u16,
    pub ableton_control_port: u16,
    pub ableton_feedback_port: u16,
    pub display_fps: u32,
    pub display_font: String,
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
            display_fps: 15,
            display_font: "IBM Plex Mono (embedded)".to_string(),
            start_minimized: false,
            demo_mode: false,
            ableton_auto_connect: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveConfig {
    pub version: u32,
    pub pages: Vec<LivePage>,
    pub channel_slots: Vec<ChannelSlot>,
    pub skip_device_parameters: Vec<String>,
    pub mixer_bank_size: usize,
    pub wheel_step: i32,
    pub arrow_step: usize,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            version: 1,
            pages: vec![
                LivePage {
                    id: "channel".to_string(),
                    name: "Channel".to_string(),
                    kind: LivePageKind::Channel,
                    enabled: true,
                    default: true,
                },
                LivePage {
                    id: "device".to_string(),
                    name: "Device".to_string(),
                    kind: LivePageKind::Device,
                    enabled: true,
                    default: false,
                },
                LivePage {
                    id: "mixer".to_string(),
                    name: "Mixer".to_string(),
                    kind: LivePageKind::Mixer,
                    enabled: true,
                    default: false,
                },
            ],
            channel_slots: vec![
                ChannelSlot::new("Volume", ChannelAction::Volume),
                ChannelSlot::new("Pan", ChannelAction::Pan),
                ChannelSlot::new("Send A", ChannelAction::Send { index: 0 }),
                ChannelSlot::new("Send B", ChannelAction::Send { index: 1 }),
                ChannelSlot::new("Send C", ChannelAction::Send { index: 2 }),
                ChannelSlot::new("Send D", ChannelAction::Send { index: 3 }),
                ChannelSlot::new("Send E", ChannelAction::Send { index: 4 }),
                ChannelSlot::new("Send F", ChannelAction::Send { index: 5 }),
            ],
            skip_device_parameters: vec!["Device On".to_string()],
            mixer_bank_size: 8,
            wheel_step: 1,
            arrow_step: 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivePage {
    pub id: String,
    pub name: String,
    pub kind: LivePageKind,
    pub enabled: bool,
    #[serde(default)]
    pub default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePageKind {
    Channel,
    Device,
    Mixer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelSlot {
    pub label: String,
    pub action: ChannelAction,
}

impl ChannelSlot {
    pub fn new(label: &str, action: ChannelAction) -> Self {
        Self {
            label: label.to_string(),
            action,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChannelAction {
    Volume,
    Pan,
    Send { index: usize },
    Disabled,
}

impl LiveConfig {
    pub fn validate(&self) -> Result<()> {
        if self.pages.is_empty() {
            bail!("at least one live page is required");
        }
        if self.channel_slots.len() > 8 {
            bail!("channel page supports at most eight encoder slots");
        }
        if !(1..=8).contains(&self.mixer_bank_size) {
            bail!("mixer bank size must be between 1 and 8");
        }
        if self.wheel_step == 0 || self.arrow_step == 0 {
            bail!("navigation steps must be non-zero");
        }
        let mut ids = std::collections::HashSet::new();
        for page in &self.pages {
            if page.id.trim().is_empty() {
                bail!("page ids must not be empty");
            }
            if !ids.insert(page.id.as_str()) {
                bail!("duplicate page id: {}", page.id);
            }
        }
        if self.pages.iter().filter(|page| page.default).count() > 1 {
            bail!("only one page may be the default");
        }
        Ok(())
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
