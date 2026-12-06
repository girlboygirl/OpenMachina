//! HID device selection and connection handling.

use anyhow::{Context, Result};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use mk3_protocol::{
    ControllerConfig, HID_USAGE_PAGE_VENDOR, HID_USAGE_VENDOR, IFACE_HID, PID_MK3, VID_NI,
};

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

pub struct HidConnection {
    // Drop the device before the API that created it.
    pub device: HidDevice,
    pub _api: HidApi,
    pub summary: HidSummary,
}

impl HidConnection {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("failed to initialise hidapi")?;
        let config = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
        let info = select_mk3_hid(&api, &config)
            .context("Maschine MK3 HID collection not found; check USB connection")?;
        let summary = summarize(info);
        let path = info.path().to_owned();
        let device = api
            .open_path(&path)
            .with_context(|| format!("failed to open MK3 HID collection at {}", summary.path))?;
        Ok(Self {
            device,
            _api: api,
            summary,
        })
    }
}

pub fn mk3_hid_devices(api: &HidApi) -> Vec<&DeviceInfo> {
    let mut devices: Vec<&DeviceInfo> = api
        .device_list()
        .filter(|info| info.vendor_id() == VID_NI && info.product_id() == PID_MK3)
        .collect();
    devices.sort_by_key(|info| std::cmp::Reverse(score(info)));
    devices
}

fn select_mk3_hid<'a>(api: &'a HidApi, _config: &ControllerConfig) -> Option<&'a DeviceInfo> {
    mk3_hid_devices(api)
        .into_iter()
        .find(|info| score(info) > 0)
        .or_else(|| mk3_hid_devices(api).into_iter().next())
}

fn score(info: &DeviceInfo) -> i32 {
    let mut score = 1;
    if info.usage_page() == HID_USAGE_PAGE_VENDOR {
        score += 100;
    }
    if info.usage() == HID_USAGE_VENDOR {
        score += 20;
    }
    if info.interface_number() == i32::from(IFACE_HID) {
        score += 50;
    }
    if info
        .product_string()
        .is_some_and(|product| product.to_ascii_lowercase().contains("maschine"))
    {
        score += 10;
    }
    // Consumer-control collections are not the vendor control surface.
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
