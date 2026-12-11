//! HID discovery, output writes and a background input event stream.
//!
//! hidapi's default `HidApi::new()` enumerates every HID device on the system.
//! A single misbehaving device (one that hangs while returning its product
//! string) is enough to block that call forever, and with it the whole live
//! surface. We only ever need the MK3, so this module talks to hidapi's C API
//! with the NI vendor/product filter applied. hidapi filters before querying
//! strings, so unrelated devices are never touched.

use std::ffi::{CStr, CString};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

// The Rust wrapper is unused, but keeping the dependency compiles and links the
// hidapi C library that the filtered FFI calls below target.
use hidapi as _;

use anyhow::{Context, Result, bail};
use mk3_protocol::{
    ControllerConfig, ControlsFrame, InReport, PAD_COUNT, PadsReport, TOUCHSTRIP_LED_COUNT,
    encode_pad_leds, parse_report,
};

pub use mk3_protocol::hid_out::encode_button_leds;

mod ffi {
    use std::ffi::{c_char, c_int};

    #[repr(C)]
    pub struct HidDeviceInfo {
        pub path: *mut c_char,
        pub vendor_id: u16,
        pub product_id: u16,
        pub serial_number: *mut libc::wchar_t,
        pub release_number: u16,
        pub manufacturer_string: *mut libc::wchar_t,
        pub product_string: *mut libc::wchar_t,
        pub usage_page: u16,
        pub usage: u16,
        pub interface_number: c_int,
        pub next: *mut HidDeviceInfo,
        pub bus_type: c_int,
    }

    #[repr(C)]
    pub struct HidDevice {
        _private: [u8; 0],
    }

    unsafe extern "C" {
        pub fn hid_enumerate(vendor_id: u16, product_id: u16) -> *mut HidDeviceInfo;
        pub fn hid_free_enumeration(devs: *mut HidDeviceInfo);
        pub fn hid_open_path(path: *const c_char) -> *mut HidDevice;
        pub fn hid_close(dev: *mut HidDevice);
        pub fn hid_read_timeout(
            dev: *mut HidDevice,
            data: *mut u8,
            length: usize,
            milliseconds: c_int,
        ) -> c_int;
        pub fn hid_write(dev: *mut HidDevice, data: *const u8, length: usize) -> c_int;
        pub fn hid_get_report_descriptor(
            dev: *mut HidDevice,
            buffer: *mut u8,
            buffer_size: usize,
        ) -> c_int;
        pub fn hid_error(dev: *mut HidDevice) -> *const libc::wchar_t;
    }
}

/// Human-readable HID collection information.
#[derive(Debug, Clone)]
pub struct HidSummary {
    pub path: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub release_number: u16,
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
}

/// Events emitted by the background HID reader.
#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Connected,
    Controls(ControlsFrame),
    Pads(PadsReport),
    Disconnected(String),
    Error(String),
}

pub struct Mk3Hid {
    device: RawHid,
    pub summary: HidSummary,
    path: CString,
}

impl Mk3Hid {
    pub fn open() -> Result<Self> {
        let summary = select_mk3_hid()?;
        let path = CString::new(summary.path.clone()).context("MK3 HID path contains NUL")?;
        let device = RawHid::open_path(&path)?;
        Ok(Self {
            device,
            summary,
            path,
        })
    }

    pub fn read_timeout(&self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize> {
        self.device.read_timeout(buffer, timeout_ms)
    }

    pub fn write_report(&self, report: &[u8]) -> Result<usize> {
        self.device.write(report)
    }

    pub fn set_button_leds(&self, values: &[u8; mk3_protocol::BUTTON_LED_SLOTS]) -> Result<()> {
        let report = encode_button_leds(values);
        self.write_report(&report)?;
        Ok(())
    }

    pub fn set_pad_leds(
        &self,
        strip: &[u8; TOUCHSTRIP_LED_COUNT],
        pads: &[u8; PAD_COUNT],
    ) -> Result<()> {
        let report = encode_pad_leds(strip, pads);
        self.write_report(&report)?;
        Ok(())
    }

    /// Open a second HID handle on a background thread and stream parsed input
    /// events. The write handle remains usable while the reader runs.
    pub fn spawn_reader(
        &self,
        config: ControllerConfig,
        stop: Arc<AtomicBool>,
    ) -> Result<EventReader> {
        let path = self.path.clone();
        let (tx, rx) = mpsc::channel();
        let thread_stop = stop.clone();
        let handle = thread::Builder::new()
            .name("mk3-hid-reader".to_string())
            .spawn(move || reader_loop(path, config, stop, tx))
            .context("failed to spawn MK3 HID reader")?;
        Ok(EventReader {
            events: rx,
            stop: thread_stop,
            handle: Some(handle),
        })
    }
}

pub struct EventReader {
    pub events: Receiver<DeviceEvent>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl EventReader {
    pub fn finished(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| handle.is_finished())
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for EventReader {
    fn drop(&mut self) {
        self.stop();
    }
}

fn reader_loop(
    path: CString,
    config: ControllerConfig,
    stop: Arc<AtomicBool>,
    tx: Sender<DeviceEvent>,
) {
    let device = match RawHid::open_path(&path) {
        Ok(device) => device,
        Err(error) => {
            let _ = tx.send(DeviceEvent::Disconnected(format!(
                "failed to open HID reader: {error:#}"
            )));
            return;
        }
    };
    let _ = tx.send(DeviceEvent::Connected);

    let mut buffer = [0u8; 256];
    while !stop.load(Ordering::Relaxed) {
        match device.read_timeout(&mut buffer, 250) {
            Ok(0) => continue,
            Ok(read) => {
                let report = normalize_report(&buffer[..read]);
                match parse_report(report, &config) {
                    Ok(InReport::Controls(frame)) => {
                        if tx.send(DeviceEvent::Controls(frame)).is_err() {
                            break;
                        }
                    }
                    Ok(InReport::Pads(frame)) => {
                        if tx.send(DeviceEvent::Pads(frame)).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = tx.send(DeviceEvent::Error(error.to_string()));
                    }
                }
            }
            Err(error) => {
                let _ = tx.send(DeviceEvent::Disconnected(error.to_string()));
                break;
            }
        }
    }
}

fn normalize_report(buffer: &[u8]) -> &[u8] {
    if matches!(buffer.first(), Some(1 | 2)) {
        return buffer;
    }
    if buffer.len() > 1 && matches!(buffer.get(1), Some(1 | 2)) {
        return &buffer[1..];
    }
    buffer
}

struct RawHid {
    device: *mut ffi::HidDevice,
}

impl RawHid {
    fn open_path(path: &CStr) -> Result<Self> {
        let device = unsafe { ffi::hid_open_path(path.as_ptr()) };
        if device.is_null() {
            bail!("failed to open MK3 HID collection: {}", last_error());
        }
        Ok(Self { device })
    }

    fn read_timeout(&self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize> {
        let read = unsafe {
            ffi::hid_read_timeout(self.device, buffer.as_mut_ptr(), buffer.len(), timeout_ms)
        };
        if read < 0 {
            bail!("HID read failed: {}", self.error());
        }
        Ok(read as usize)
    }

    fn write(&self, report: &[u8]) -> Result<usize> {
        let written = unsafe { ffi::hid_write(self.device, report.as_ptr(), report.len()) };
        if written < 0 {
            bail!("HID output report failed: {}", self.error());
        }
        Ok(written as usize)
    }

    fn report_descriptor(&self) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; 4096];
        let length = unsafe {
            ffi::hid_get_report_descriptor(self.device, buffer.as_mut_ptr(), buffer.len())
        };
        if length < 0 {
            bail!("failed to read HID report descriptor: {}", self.error());
        }
        buffer.truncate(length as usize);
        Ok(buffer)
    }

    fn error(&self) -> String {
        wide_to_string(unsafe { ffi::hid_error(self.device) })
            .unwrap_or_else(|| "unknown hidapi error".to_string())
    }
}

impl Drop for RawHid {
    fn drop(&mut self) {
        if !self.device.is_null() {
            unsafe { ffi::hid_close(self.device) };
        }
    }
}

/// Every MK3 HID collection, best match first. Only the NI vendor/product pair
/// is enumerated, so unrelated HID devices cannot block discovery.
pub fn mk3_summaries() -> Result<Vec<HidSummary>> {
    let head = unsafe { ffi::hid_enumerate(mk3_protocol::VID_NI, mk3_protocol::PID_MK3) };
    if head.is_null() {
        bail!(
            "Maschine MK3 HID collection not found; check the USB connection: {}",
            last_error()
        );
    }

    let mut devices = Vec::new();
    let mut current = head;
    unsafe {
        while !current.is_null() {
            devices.push(summary_from_info(&*current));
            current = (*current).next;
        }
        ffi::hid_free_enumeration(head);
    }
    devices.sort_by_key(|summary| std::cmp::Reverse(score(summary)));
    Ok(devices)
}

/// Read the raw HID report descriptor for one MK3 collection path.
pub fn read_report_descriptor(path: &str) -> Result<Vec<u8>> {
    let path = CString::new(path).context("MK3 HID path contains NUL")?;
    RawHid::open_path(&path)?.report_descriptor()
}

fn select_mk3_hid() -> Result<HidSummary> {
    let mut devices = mk3_summaries()?;
    devices.sort_by_key(|summary| std::cmp::Reverse(score(summary)));
    devices
        .into_iter()
        .next()
        .context("Maschine MK3 HID collection not found; check the USB connection")
}

fn score(summary: &HidSummary) -> i32 {
    let mut score = 1;
    if summary.usage_page == mk3_protocol::HID_USAGE_PAGE_VENDOR {
        score += 100;
    }
    if summary.usage == mk3_protocol::HID_USAGE_VENDOR {
        score += 20;
    }
    if summary.interface_number == i32::from(mk3_protocol::IFACE_HID) {
        score += 50;
    }
    if summary
        .product
        .as_deref()
        .is_some_and(|product| product.to_ascii_lowercase().contains("maschine"))
    {
        score += 10;
    }
    if summary.usage_page == 0x0001 {
        score -= 200;
    }
    score
}

unsafe fn summary_from_info(info: &ffi::HidDeviceInfo) -> HidSummary {
    HidSummary {
        path: unsafe { CStr::from_ptr(info.path) }
            .to_string_lossy()
            .into_owned(),
        manufacturer: wide_to_string(info.manufacturer_string),
        product: wide_to_string(info.product_string),
        serial: wide_to_string(info.serial_number),
        release_number: info.release_number,
        interface_number: info.interface_number,
        usage_page: info.usage_page,
        usage: info.usage,
    }
}

fn last_error() -> String {
    wide_to_string(unsafe { ffi::hid_error(std::ptr::null_mut()) })
        .unwrap_or_else(|| "unknown hidapi error".to_string())
}

#[cfg(windows)]
fn wide_to_string(pointer: *const libc::wchar_t) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    unsafe {
        while *pointer.add(length) != 0 {
            length += 1;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            pointer, length,
        )))
    }
}

#[cfg(not(windows))]
fn wide_to_string(pointer: *const libc::wchar_t) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    unsafe {
        while *pointer.add(length) != 0 {
            length += 1;
        }
        Some(
            std::slice::from_raw_parts(pointer, length)
                .iter()
                .filter_map(|value| char::from_u32(*value as u32))
                .collect(),
        )
    }
}
