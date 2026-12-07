//! Reusable OpenMachina live-surface engine.

mod bridge;
mod config;
mod engine;
mod lock;
mod status;

pub use bridge::AbletonBridge;
pub use config::{
    ChannelAction, ChannelSlot, LiveConfig, LivePage, LivePageKind, MAX_CHANNEL_SLOTS,
    MAX_SEND_INDEX,
};
pub use engine::{RunOptions, run};
pub use lock::LiveLock;
pub use status::{LiveSnapshot, LiveStatusSink};
