//! Status snapshots published by the live-surface engine.

use std::sync::Arc;

use serde::Serialize;

use crate::config::LivePageKind;

pub type LiveStatusSink = Arc<dyn Fn(LiveSnapshot) + Send + Sync>;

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
            error: None,
        }
    }

    pub fn summary(&self) -> String {
        if !self.running {
            return self.error.clone().unwrap_or_else(|| "stopped".to_string());
        }
        let track = self.track_name.as_deref().unwrap_or("<no track>");
        format!(
            "{} {}/{} · {} · bank {}",
            self.page_name,
            self.page_position.max(1),
            self.page_count.max(1),
            track,
            self.bank_start + 1
        )
    }
}
