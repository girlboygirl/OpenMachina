//! Live-surface configuration shared by the CLI and the desktop host.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use mk3_midi::keyboard::{KeyboardLayout, PressureSettings};

/// Maximum number of channel-strip encoder slots exposed by the MK3.
pub const MAX_CHANNEL_SLOTS: usize = 8;
/// Maximum send index accepted by the configuration editor.
pub const MAX_SEND_INDEX: usize = 16;
/// Default global CC for the touch strip in keyboard mode (MPE timbre).
pub const DEFAULT_TOUCH_CC: u8 = 74;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveConfig {
    pub version: u32,
    pub pages: Vec<LivePage>,
    pub channel_slots: Vec<ChannelSlot>,
    pub skip_device_parameters: Vec<String>,
    pub mixer_bank_size: usize,
    pub wheel_step: i32,
    pub arrow_step: usize,
    #[serde(default)]
    pub keyboard: KeyboardConfig,
}

/// Persisted defaults for the pad keyboard mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardConfig {
    #[serde(default)]
    pub layout: KeyboardLayout,
    #[serde(default)]
    pub mpe: bool,
    #[serde(default = "default_touch_cc")]
    pub touch_cc: u8,
    #[serde(default)]
    pub pressure: PressureSettings,
}

impl Default for KeyboardConfig {
    fn default() -> Self {
        Self {
            layout: KeyboardLayout::Chromatic,
            mpe: false,
            touch_cc: DEFAULT_TOUCH_CC,
            pressure: PressureSettings::default(),
        }
    }
}

fn default_touch_cc() -> u8 {
    DEFAULT_TOUCH_CC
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
            keyboard: KeyboardConfig::default(),
        }
    }
}

impl LiveConfig {
    pub fn validate(&self) -> Result<()> {
        if self.pages.is_empty() {
            bail!("at least one live page is required");
        }
        if !self.pages.iter().any(|page| page.enabled) {
            bail!("at least one live page must be enabled");
        }
        if self.pages.iter().filter(|page| page.default).count() > 1 {
            bail!("only one page may be the default");
        }
        if self.pages.iter().any(|page| page.default && !page.enabled) {
            bail!("the default live page must be enabled");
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
        if self.channel_slots.len() > MAX_CHANNEL_SLOTS {
            bail!("channel page supports at most {MAX_CHANNEL_SLOTS} encoder slots");
        }
        for slot in &self.channel_slots {
            if let ChannelAction::Send { index } = slot.action
                && index >= MAX_SEND_INDEX
            {
                bail!("send index {index} is outside 0..{MAX_SEND_INDEX}");
            }
        }
        if !(1..=MAX_CHANNEL_SLOTS).contains(&self.mixer_bank_size) {
            bail!("mixer bank size must be between 1 and {MAX_CHANNEL_SLOTS}");
        }
        if self.wheel_step == 0 || self.arrow_step == 0 {
            bail!("navigation steps must be non-zero");
        }
        if self.keyboard.touch_cc > 127 {
            bail!("touch strip CC must be between 0 and 127");
        }
        Ok(())
    }

    /// Enabled pages in their configured order.
    pub fn active_pages(&self) -> impl Iterator<Item = &LivePage> {
        self.pages.iter().filter(|page| page.enabled)
    }

    /// The page selected when the surface starts.
    pub fn default_kind(&self) -> LivePageKind {
        self.pages
            .iter()
            .find(|page| page.enabled && page.default)
            .or_else(|| self.pages.iter().find(|page| page.enabled))
            .map(|page| page.kind)
            .unwrap_or(LivePageKind::Channel)
    }

    pub fn has_page(&self, kind: LivePageKind) -> bool {
        self.pages
            .iter()
            .any(|page| page.enabled && page.kind == kind)
    }

    pub fn page_name(&self, kind: LivePageKind) -> &str {
        self.pages
            .iter()
            .find(|page| page.enabled && page.kind == kind)
            .map(|page| page.name.as_str())
            .unwrap_or_else(|| kind.default_name())
    }

    /// One-based position of a page among enabled pages, plus the active count.
    pub fn page_position(&self, kind: LivePageKind) -> (usize, usize) {
        let active: Vec<&LivePage> = self.active_pages().collect();
        let position = active
            .iter()
            .position(|page| page.kind == kind)
            .map(|index| index + 1)
            .unwrap_or(0);
        (position, active.len())
    }

    pub fn channel_slot(&self, encoder: usize) -> Option<&ChannelSlot> {
        self.channel_slots.get(encoder)
    }

    /// Device On is always owned by `d8`; the configured list adds more skips.
    pub fn skip_parameter(&self, name: &str) -> bool {
        name == "Device On"
            || self
                .skip_device_parameters
                .iter()
                .any(|parameter| parameter == name)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePageKind {
    Channel,
    Device,
    Mixer,
}

impl LivePageKind {
    pub const fn default_name(self) -> &'static str {
        match self {
            Self::Channel => "Channel",
            Self::Device => "Device",
            Self::Mixer => "Mixer",
        }
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChannelAction {
    Volume,
    Pan,
    Send { index: usize },
    Disabled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        let config = LiveConfig::default();
        config.validate().unwrap();
        assert_eq!(config.default_kind(), LivePageKind::Channel);
        assert_eq!(config.page_position(LivePageKind::Mixer), (3, 3));
        assert_eq!(config.channel_slot(0).unwrap().label, "Volume");
        assert!(config.skip_parameter("Device On"));
    }

    #[test]
    fn page_order_and_names_are_respected() {
        let mut config = LiveConfig::default();
        config.pages.swap(0, 2);
        config.pages[0].default = true;
        config.pages[2].default = false;
        config.pages[0].name = "Main mix".to_string();
        config.validate().unwrap();
        assert_eq!(config.default_kind(), LivePageKind::Mixer);
        assert_eq!(config.page_position(LivePageKind::Mixer), (1, 3));
        assert_eq!(config.page_name(LivePageKind::Mixer), "Main mix");
    }

    #[test]
    fn disabled_pages_are_not_selectable() {
        let mut config = LiveConfig::default();
        config.pages[1].enabled = false;
        config.validate().unwrap();
        assert!(!config.has_page(LivePageKind::Device));
        assert_eq!(config.page_position(LivePageKind::Mixer), (2, 2));
    }

    #[test]
    fn invalid_configs_are_rejected() {
        let mut config = LiveConfig::default();
        config.pages[0].enabled = false;
        assert!(config.validate().is_err());

        let mut config = LiveConfig::default();
        config
            .channel_slots
            .push(ChannelSlot::new("Extra", ChannelAction::Pan));
        assert!(config.validate().is_err());

        let config = LiveConfig {
            wheel_step: 0,
            ..Default::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn configs_without_a_keyboard_section_still_load() {
        let json = r#"{
            "version": 1,
            "pages": [{"id":"channel","name":"Channel","kind":"channel","enabled":true,"default":true}],
            "channel_slots": [],
            "skip_device_parameters": [],
            "mixer_bank_size": 8,
            "wheel_step": 1,
            "arrow_step": 8
        }"#;
        let config: LiveConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.keyboard, KeyboardConfig::default());
        assert_eq!(config.keyboard.layout, KeyboardLayout::Chromatic);
        assert_eq!(config.keyboard.touch_cc, DEFAULT_TOUCH_CC);
    }

    #[test]
    fn keyboard_settings_without_pressure_get_defaults() {
        let json = r#"{
            "version": 1,
            "pages": [{"id":"channel","name":"Channel","kind":"channel","enabled":true,"default":true}],
            "channel_slots": [],
            "skip_device_parameters": [],
            "mixer_bank_size": 8,
            "wheel_step": 1,
            "arrow_step": 8,
            "keyboard": {"layout": "scale", "mpe": true, "touch_cc": 74}
        }"#;
        let config: LiveConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.keyboard.layout, KeyboardLayout::Scale);
        assert_eq!(config.keyboard.pressure, PressureSettings::default());
    }
}
