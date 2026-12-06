//! Wire-format codecs for the Native Instruments Maschine MK3.
//!
//! This crate is deliberately free of I/O. The hardware lab feeds it bytes
//! read from the device and sends the encoded output back over HID or bulk USB.
//!
//! Mapping data is adapted from `asutherland/ni-controllers-lib`
//! (`lib/maschine_mk3_config.json`, ISC licence) and cross-checked against the
//! Drachenkaetzchen/cabl Mk3 documentation and `cannuri/openmk3`.
//! See `THIRD_PARTY_NOTICES.md` at the repository root.

pub mod config;
pub mod display;
pub mod hid_in;
pub mod hid_out;

pub use config::*;
pub use display::*;
pub use hid_in::*;
pub use hid_out::*;

/// Native Instruments USB vendor id.
pub const VID_NI: u16 = 0x17cc;
/// Maschine Mk3 USB product id.
pub const PID_MK3: u16 = 0x1600;

/// HID interface (controls and LED output).
pub const IFACE_HID: u8 = 4;
/// Vendor-defined bulk interface (displays).
pub const IFACE_DISPLAY: u8 = 5;

/// Bulk OUT endpoint used for display writes.
pub const EP_DISPLAY_OUT: u8 = 0x04;

/// HID usage page of the vendor-defined control collection.
pub const HID_USAGE_PAGE_VENDOR: u16 = 0xff01;
/// HID usage of the vendor-defined control collection.
pub const HID_USAGE_VENDOR: u16 = 0x0000;

pub const DISPLAY_WIDTH: usize = 480;
pub const DISPLAY_HEIGHT: usize = 272;
pub const DISPLAY_PIXEL_COUNT: usize = DISPLAY_WIDTH * DISPLAY_HEIGHT;

pub const PAD_COUNT: usize = 16;
pub const TOUCHSTRIP_LED_COUNT: usize = 25;
/// Monochrome/indexed LED slots in HID report 0x80 (excluding the report id).
pub const BUTTON_LED_SLOTS: usize = 62;

pub const REPORT_OUT_BUTTON_LEDS: u8 = 0x80;
pub const REPORT_OUT_PAD_LEDS: u8 = 0x81;

/// Errors raised by protocol parsers and encoders.
#[derive(Debug, thiserror::Error)]
pub enum ProtoError {
    #[error("input too short: need {need} bytes, have {have}")]
    Short { need: usize, have: usize },
    #[error("unexpected report id 0x{0:02x}")]
    UnknownReport(u8),
    #[error("invalid pad index {0}")]
    BadPad(u8),
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error("output buffer too small: need {need}, have {have}")]
    OutputTooSmall { need: usize, have: usize },
    #[error("invalid display rectangle: x={x} y={y} w={w} h={h}")]
    BadRect { x: u16, y: u16, w: u16, h: u16 },
}
