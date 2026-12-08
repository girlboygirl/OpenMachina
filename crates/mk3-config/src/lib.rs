//! Saveable control profiles for OpenMachina.
//!
//! A profile maps MK3 control names to MIDI messages. The control names come
//! from the embedded MK3 mapping (`play`, `k1`, `pad1`, `master`, ...), with a
//! small number of special names for pad and master-wheel controls.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use mk3_protocol::ControllerConfig;
use serde::{Deserialize, Serialize};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to a temporary sibling file and rename it over `path`.
///
/// A crash leaves either the old file or the new file, never a half-written
/// one. The rename is atomic on Windows for files on the same volume.
pub fn write_atomic(path: impl AsRef<Path>, bytes: &[u8]) -> Result<()> {
    let path = path.as_ref();
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config");
    let temp = parent.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));

    let result = (|| -> Result<()> {
        let mut file = fs::File::create(&temp)
            .with_context(|| format!("failed to create {}", temp.display()))?;
        file.write_all(bytes)
            .with_context(|| format!("failed to write {}", temp.display()))?;
        file.sync_all()
            .with_context(|| format!("failed to flush {}", temp.display()))?;
        fs::rename(&temp, path).with_context(|| format!("failed to replace {}", path.display()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub controls: BTreeMap<String, Mapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Mapping {
    Note {
        channel: u8,
        note: u8,
        #[serde(default)]
        mode: ButtonMode,
    },
    Cc {
        channel: u8,
        cc: u8,
        #[serde(default)]
        mode: ButtonMode,
    },
    Encoder {
        channel: u8,
        cc: u8,
        #[serde(default)]
        mode: EncoderMode,
        /// Maximum absolute value, used by the `absolute` mode. Macro knobs are
        /// 0..=999; the master wheel is 0..=15.
        #[serde(default = "default_encoder_max")]
        max: u16,
        /// Raw encoder counts per MIDI step in the relative modes. The macro
        /// encoders are stepless; 8 counts gives roughly 125 MIDI steps per
        /// full 1000-count revolution.
        #[serde(default = "default_encoder_sensitivity")]
        sensitivity: u16,
    },
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ButtonMode {
    #[default]
    Momentary,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EncoderMode {
    /// 64 = no movement, 65/63 = one step up/down (binary offset).
    #[default]
    RelativeOffset,
    /// 1 = up, 127 = down.
    RelativeSigned,
    /// Send the absolute position scaled to 0..=127.
    Absolute,
}

fn default_encoder_max() -> u16 {
    999
}

fn default_encoder_sensitivity() -> u16 {
    1
}

impl Profile {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read profile {}", path.display()))?;
        let profile: Self = serde_json::from_str(&text)
            .with_context(|| format!("failed to parse profile {}", path.display()))?;
        Ok(profile)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        write_atomic(path, text.as_bytes())
    }

    /// Check every mapping against the MK3 control map and MIDI ranges.
    pub fn validate(&self, device: &ControllerConfig) -> Result<()> {
        if self.name.trim().is_empty() {
            bail!("profile name must not be empty");
        }
        for (control, mapping) in &self.controls {
            validate_control_name(control, device)?;
            validate_mapping(control, mapping)?;
        }
        Ok(())
    }
}

fn validate_control_name(name: &str, device: &ControllerConfig) -> Result<()> {
    if name == "master" {
        return Ok(());
    }
    if let Some(rest) = name.strip_prefix("pad") {
        if let Ok(index) = rest.parse::<usize>() {
            if (1..=mk3_protocol::PAD_COUNT).contains(&index) {
                return Ok(());
            }
        }
    }
    if device.input.buttons.contains_key(name)
        || device.input.knobs.contains_key(name)
        || device.input.touch_strips.contains_key(name)
    {
        return Ok(());
    }
    bail!("unknown MK3 control in profile: {name}");
}

fn validate_mapping(control: &str, mapping: &Mapping) -> Result<()> {
    match mapping {
        Mapping::Disabled => Ok(()),
        Mapping::Note {
            channel,
            note,
            mode: _,
        } => {
            validate_channel(*channel)?;
            if *note > 127 {
                bail!("note out of range for {control}: {note}");
            }
            Ok(())
        }
        Mapping::Cc {
            channel,
            cc,
            mode: _,
        } => {
            validate_channel(*channel)?;
            if *cc > 127 {
                bail!("CC out of range for {control}: {cc}");
            }
            Ok(())
        }
        Mapping::Encoder {
            channel,
            cc,
            mode: _,
            max,
            sensitivity,
        } => {
            validate_channel(*channel)?;
            if *cc > 127 {
                bail!("CC out of range for {control}: {cc}");
            }
            if *max == 0 {
                bail!("encoder max must be greater than zero for {control}");
            }
            if *sensitivity == 0 {
                bail!("encoder sensitivity must be greater than zero for {control}");
            }
            Ok(())
        }
    }
}

fn validate_channel(channel: u8) -> Result<()> {
    if (1..=16).contains(&channel) {
        Ok(())
    } else {
        bail!("MIDI channel out of range: {channel} (expected 1..=16)")
    }
}

/// Load the embedded profile used by the lab. The file is still the editable
/// source of truth; this is a convenience for tests and first-run defaults.
pub fn embedded_default() -> Result<Profile> {
    let text = include_str!("../../../profiles/default.json");
    let profile: Profile = serde_json::from_str(text)?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_parses_and_validates() {
        let device = ControllerConfig::load_embedded().unwrap();
        let profile = embedded_default().unwrap();
        profile.validate(&device).unwrap();
        assert!(profile.controls.contains_key("play"));
        assert!(profile.controls.contains_key("pad1"));
        assert!(profile.controls.contains_key("k1"));
        assert!(profile.controls.contains_key("master"));
    }

    #[test]
    fn rejects_bad_channel() {
        let profile = Profile {
            name: "bad".to_string(),
            controls: BTreeMap::from([(
                "play".to_string(),
                Mapping::Note {
                    channel: 17,
                    note: 36,
                    mode: ButtonMode::Momentary,
                },
            )]),
        };
        assert!(
            profile
                .validate(&ControllerConfig::load_embedded().unwrap())
                .is_err()
        );
    }

    #[test]
    fn rejects_unknown_control() {
        let profile = Profile {
            name: "bad".to_string(),
            controls: BTreeMap::from([("nope".to_string(), Mapping::Disabled)]),
        };
        assert!(
            profile
                .validate(&ControllerConfig::load_embedded().unwrap())
                .is_err()
        );
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "openmachina-atomic-{}-{stamp}.json",
            std::process::id()
        ));
        fs::write(&path, b"old").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let _ = fs::remove_file(&path);
    }
}
