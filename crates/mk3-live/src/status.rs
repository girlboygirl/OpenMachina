//! Status snapshots published by the live-surface engine.

use std::sync::Arc;

use serde::Serialize;

use crate::config::LivePageKind;
use mk3_midi::keyboard::{PressureProbe, PressureSettings};

pub type LiveStatusSink = Arc<dyn Fn(LiveSnapshot) + Send + Sync>;

#[derive(Debug, Clone, Serialize)]
pub struct KeyboardSnapshot {
    pub active: bool,
    pub settings_open: bool,
    pub mpe: bool,
    pub layout: String,
    pub root: String,
    pub scale: Option<String>,
    pub octave: i32,
    pub output_port: Option<String>,
    pub voices: usize,
    pub scale_reason: Option<String>,
    pub pressure: Option<PressureProbe>,
    pub pressure_settings: PressureSettings,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveSnapshot {
    pub running: bool,
    pub hardware_connected: bool,
    pub ableton_connected: bool,
    pub page: LivePageKind,
    pub page_name: String,
    pub page_position: usize,
    pub page_count: usize,
    pub track_index: Option<usize>,
    pub track_name: Option<String>,
    pub bank_start: usize,
    pub focus: usize,
    pub device_index: usize,
    pub device_name: Option<String>,
    pub keyboard: Option<KeyboardSnapshot>,
    pub error: Option<String>,
}

impl LiveSnapshot {
    pub fn stopped() -> Self {
        Self {
            running: false,
            hardware_connected: false,
            ableton_connected: false,
            page: LivePageKind::Channel,
            page_name: LivePageKind::Channel.default_name().to_string(),
            page_position: 0,
            page_count: 0,
            track_index: None,
            track_name: None,
            bank_start: 0,
            focus: 0,
            device_index: 0,
            device_name: None,
            keyboard: None,
            error: None,
        }
    }

    pub fn summary(&self) -> String {
        if !self.running {
            return self.error.clone().unwrap_or_else(|| "stopped".to_string());
        }
        let track = self.track_name.as_deref().unwrap_or("<no track>");
        let keyboard = match &self.keyboard {
            Some(keyboard) if keyboard.active => {
                let mpe = if keyboard.mpe { " MPE" } else { "" };
                format!(" · KEYBOARD {} {}{}", keyboard.root, keyboard.layout, mpe)
            }
            _ => String::new(),
        };
        format!(
            "{} {}/{} · {} · bank {}{keyboard}",
            self.page_name,
            self.page_position.max(1),
            self.page_count.max(1),
            track,
            self.bank_start + 1
        )
    }
}
