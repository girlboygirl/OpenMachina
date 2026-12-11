//! Reusable OpenMachina live-surface engine.

mod bridge;
mod config;
mod engine;
mod keyboard;
mod status;

pub use bridge::AbletonBridge;
pub use config::{
    ChannelAction, ChannelSlot, KeyboardConfig, LiveConfig, LivePage, LivePageKind,
    MAX_CHANNEL_SLOTS, MAX_SEND_INDEX,
};
pub use engine::{
    DisplayFont, LedColors, PreviewFrame, PreviewMixerScreen, RunOptions, render_preview, run,
};
pub use keyboard::{KeyboardController, KeyboardPrefsSink};
pub use status::{KeyboardSnapshot, LiveSnapshot, LiveStatusSink};
