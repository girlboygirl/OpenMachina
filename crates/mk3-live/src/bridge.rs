//! The host boundary between the live engine and its Ableton transport.

use anyhow::Result;
use mk3_ableton::{AbletonCommand, AbletonState};

/// A host-owned Ableton connection. The desktop host routes commands through
/// its single OSC service; the CLI routes them through its own client.
pub trait AbletonBridge: Send + Sync {
    fn send(&self, command: AbletonCommand) -> Result<()>;

    /// Return a newly received state snapshot, or `None` if nothing changed.
    fn take_state(&self) -> Option<AbletonState>;

    /// Return newly received meter values, or `None` if nothing changed.
    /// Meter packets arrive faster than state packets, so they are merged
    /// into the engine's existing state instead of cloning the full snapshot.
    fn take_meters(&self) -> Option<Vec<f32>> {
        None
    }
}
