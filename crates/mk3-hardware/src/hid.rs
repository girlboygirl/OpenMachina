//! HID discovery, output writes and a background input event stream.

use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use anyhow::{Context, Result};
use hidapi::{HidApi, HidDevice};
use mk3_protocol::{
    ControllerConfig, ControlsFrame, InReport, PAD_COUNT, PadsReport, TOUCHSTRIP_LED_COUNT,
    encode_pad_leds, parse_report,
};

pub use hidapi::{DeviceInfo, HidApi as Api, HidDevice as Device};
pub use mk3_protocol::hid_out::encode_button_leds;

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
    pub _api: HidApi,
    pub device: HidDevice,
    pub summary: HidSummary,
    path: CString,
}

impl Mk3Hid {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("failed to initialise hidapi")?;
        let info = select_mk3_hid(&api)
            .context("Maschine MK3 HID collection not found; check the USB connection")?;
        let summary = summarize(info);
        let path = info.path().to_owned();
        let device = api
            .open_path(&path)
            .with_context(|| format!("failed to open MK3 HID collection at {}", summary.path))?;
        Ok(Self {
            _api: api,
            device,
            summary,
            path,
        })
    }

    pub fn read_timeout(&self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize> {
        self.device
            .read_timeout(buffer, timeout_ms)
            .context("HID read failed")
    }

    pub fn write_report(&self, report: &[u8]) -> Result<usize> {
        self.device
            .write(report)
            .context("HID output report failed")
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
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            let _ = tx.send(DeviceEvent::Disconnected(format!(
                "failed to initialise hidapi: {error}"
            )));
            return;
        }
    };
    let device = match api.open_path(&path) {
        Ok(device) => device,
        Err(error) => {
            let _ = tx.send(DeviceEvent::Disconnected(format!(
                "failed to open HID reader: {error}"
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
                    Err(mk3_protocol::ProtoError::UnknownReport(0x20 | 0x40)) => {
                        // Additional input reports are not decoded yet.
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

pub fn mk3_devices(api: &HidApi) -> Vec<&DeviceInfo> {
    let mut devices: Vec<&DeviceInfo> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == mk3_protocol::VID_NI && info.product_id() == mk3_protocol::PID_MK3
        })
        .collect();
    devices.sort_by_key(|info| std::cmp::Reverse(score(info)));
    devices
}

fn select_mk3_hid(api: &HidApi) -> Option<&DeviceInfo> {
    mk3_devices(api)
        .into_iter()
        .find(|info| score(info) > 0)
        .or_else(|| mk3_devices(api).into_iter().next())
}

fn score(info: &DeviceInfo) -> i32 {
    let mut score = 1;
    if info.usage_page() == mk3_protocol::HID_USAGE_PAGE_VENDOR {
        score += 100;
    }
    if info.usage() == mk3_protocol::HID_USAGE_VENDOR {
        score += 20;
    }
    if info.interface_number() == i32::from(mk3_protocol::IFACE_HID) {
        score += 50;
    }
    if info
        .product_string()
        .is_some_and(|product| product.to_ascii_lowercase().contains("maschine"))
    {
        score += 10;
    }
    if info.usage_page() == 0x0001 {
        score -= 200;
    }
    score
}

pub fn summarize(info: &DeviceInfo) -> HidSummary {
    HidSummary {
        path: info.path().to_string_lossy().into_owned(),
        manufacturer: info.manufacturer_string().map(ToOwned::to_owned),
        product: info.product_string().map(ToOwned::to_owned),
        serial: info.serial_number().map(ToOwned::to_owned),
        release_number: info.release_number(),
        interface_number: info.interface_number(),
        usage_page: info.usage_page(),
        usage: info.usage(),
    }
}
