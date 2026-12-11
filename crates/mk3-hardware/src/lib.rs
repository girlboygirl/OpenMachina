//! Hardware transport for the Maschine MK3.
//!
//! `Mk3Hid` owns the HID output handle and `EventReader` owns a separate HID
//! input handle on a background thread. `Mk3Display` owns the WinUSB interface
//! used for the two displays.

pub mod display;
pub mod hid;
mod lock;

pub use display::Mk3Display;
pub use hid::{
    DeviceEvent, EventReader, HidSummary, Mk3Hid, mk3_summaries, read_report_descriptor,
};
pub use lock::Mk3Lock;

/// Re-export the protocol crate so applications only need one hardware
/// dependency for basic work.
pub use mk3_protocol as protocol;
