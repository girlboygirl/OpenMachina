//! Reusable OpenMachina live-surface engine.

mod bridge;
mod config;
mod engine;
mod status;

pub use bridge::AbletonBridge;
pub use config::{
    ChannelAction, ChannelSlot, LiveConfig, LivePage, LivePageKind, MAX_CHANNEL_SLOTS,
    MAX_SEND_INDEX,
};
pub use engine::{LedColors, RunOptions, run};
pub use status::{LiveSnapshot, LiveStatusSink};
