use anyhow::{Context, Result};
use mk3_hardware::{Mk3Display, Mk3Hid, Mk3Lock, mk3_summaries};
use mk3_palette as palette;
use mk3_protocol::display::{DisplayFormat, DisplayId, solid_frame};
use mk3_protocol::{
    ColorRgb, ControllerConfig, PAD_COUNT, TOUCHSTRIP_LED_COUNT, blank_button_leds,
    fill_button_leds,
};
use rusb::UsbContext;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct HidInfo {
    pub path: String,
    pub product: Option<String>,
    pub manufacturer: Option<String>,
    pub serial: Option<String>,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub hid: Vec<HidInfo>,
    pub display_present: bool,
    pub error: Option<String>,
}

use std::sync::mpsc;
use std::time::Duration;

pub fn inspect_with_timeout(timeout: Duration) -> HardwareInfo {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(inspect());
    });
    rx.recv_timeout(timeout).unwrap_or_else(|_| HardwareInfo {
        hid: Vec::new(),
        display_present: false,
        error: Some("hardware inspection timed out; reconnect the MK3".to_string()),
    })
}

pub fn inspect() -> HardwareInfo {
    let display_present = display_present().unwrap_or(false);
    match mk3_summaries() {
        Ok(summaries) => HardwareInfo {
            hid: summaries
                .into_iter()
                .map(|summary| HidInfo {
                    path: summary.path,
                    product: summary.product,
                    manufacturer: summary.manufacturer,
                    serial: summary.serial,
                    interface: summary.interface_number,
                    usage_page: summary.usage_page,
                    usage: summary.usage,
                })
                .collect(),
            display_present,
            error: None,
        },
        Err(error) => HardwareInfo {
            hid: Vec::new(),
            display_present,
            error: Some(format!("hidapi: {error:#}")),
        },
    }
}

fn display_present() -> Result<bool> {
    let context = rusb::Context::new()?;
    for device in context.devices()?.iter() {
        let descriptor = match device.device_descriptor() {
            Ok(descriptor) => descriptor,
            Err(_) => continue,
        };
        if descriptor.vendor_id() == mk3_protocol::VID_NI
            && descriptor.product_id() == mk3_protocol::PID_MK3
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn run_led_test(mode: &str) -> Result<String> {
    let _lock = Mk3Lock::acquire()?;
    let config = ControllerConfig::load_embedded()?;
    let hid = Mk3Hid::open()?;
    match mode {
        "off" => {
            hid.set_button_leds(&blank_button_leds())?;
            hid.set_pad_leds(&[0u8; TOUCHSTRIP_LED_COUNT], &[0u8; PAD_COUNT])?;
            Ok("All MK3 LEDs cleared".to_string())
        }
        _ => {
            let buttons = fill_button_leds(config.led_brightest_value.min(63));
            hid.set_button_leds(&buttons)?;
            let mut pads = [0u8; PAD_COUNT];
            for (index, pad) in pads.iter_mut().enumerate() {
                *pad = config.nearest_palette_index(ColorRgb::new(
                    (index * 17) as u8,
                    (255 - index * 12) as u8,
                    (index * 9) as u8,
                ));
            }
            hid.set_pad_leds(&[0u8; TOUCHSTRIP_LED_COUNT], &pads)?;
            Ok("All MK3 LEDs and pads set".to_string())
        }
    }
}

pub fn run_display_test(pattern: &str) -> Result<String> {
    let _lock = Mk3Lock::acquire()?;
    let display = Mk3Display::open().context("display interface unavailable")?;
    let color = match pattern {
        "white" => palette::TEXT.rgb565(),
        "red" => palette::BAD.rgb565(),
        "green" => palette::GOOD.rgb565(),
        "off" => palette::BG_DEEP.rgb565(),
        "amber" | "cyan" => palette::ACCENT.rgb565(),
        _ => palette::ACCENT_ALT.rgb565(),
    };
    for id in [DisplayId::Left, DisplayId::Right] {
        let frame = solid_frame(DisplayFormat::Legacy16, id, color)?;
        display.write_frame(&frame)?;
    }
    Ok(format!("Display pattern '{pattern}' sent to both screens"))
}

#[cfg(windows)]
pub fn reset_device() -> Result<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GETIDLIST_FILTER_ENUMERATOR, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
        CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CM_REENUMERATE_SYNCHRONOUS,
        CM_Reenumerate_DevNode, CR_SUCCESS,
    };
    use windows::core::PCWSTR;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let filter = wide("USB");
    let mut length = 0u32;
    let result = unsafe {
        CM_Get_Device_ID_List_SizeW(
            &mut length,
            PCWSTR(filter.as_ptr()),
            CM_GETIDLIST_FILTER_ENUMERATOR,
        )
    };
    if result != CR_SUCCESS {
        return Err(anyhow::anyhow!(
            "failed to enumerate USB devices (0x{:x})",
            result.0
        ));
    }
    let mut buffer = vec![0u16; length as usize];
    let result = unsafe {
        CM_Get_Device_ID_ListW(
            PCWSTR(filter.as_ptr()),
            &mut buffer,
            CM_GETIDLIST_FILTER_ENUMERATOR,
        )
    };
    if result != CR_SUCCESS {
        return Err(anyhow::anyhow!(
            "failed to list USB devices (0x{:x})",
            result.0
        ));
    }
    let prefix = format!(
        "USB\\VID_{:04X}&PID_{:04X}\\",
        mk3_protocol::VID_NI,
        mk3_protocol::PID_MK3
    );
    let Some(id) = buffer.split(|&unit| unit == 0).find(|id| {
        let text = String::from_utf16_lossy(id);
        text.starts_with(&prefix) && !text.contains("&MI_")
    }) else {
        return Err(anyhow::anyhow!("Maschine MK3 not found on USB"));
    };
    let mut device_id = id.to_vec();
    device_id.push(0);
    let mut devinst = 0u32;
    let result = unsafe {
        CM_Locate_DevNodeW(
            &mut devinst,
            PCWSTR(device_id.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    if result != CR_SUCCESS {
        return Err(anyhow::anyhow!(
            "failed to locate MK3 device (0x{:x})",
            result.0
        ));
    }
    let result = unsafe { CM_Reenumerate_DevNode(devinst, CM_REENUMERATE_SYNCHRONOUS) };
    if result != CR_SUCCESS {
        return Err(anyhow::anyhow!(
            "failed to restart MK3 device (0x{:x})",
            result.0
        ));
    }
    Ok("MK3 USB device restarted".to_string())
}

#[cfg(not(windows))]
pub fn reset_device() -> Result<String> {
    Err(anyhow::anyhow!(
        "hardware reset is only supported on Windows"
    ))
}

pub fn midi_ports() -> Result<Vec<String>> {
    let output = midir::MidiOutput::new("OpenMachina desktop")?;
    let mut names = Vec::new();
    for port in output.ports() {
        if let Ok(name) = output.port_name(&port) {
            names.push(name);
        }
    }
    Ok(names)
}
