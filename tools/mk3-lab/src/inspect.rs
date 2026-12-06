//! Enumerate MK3 HID collections and print the Windows driver baseline.

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use hidapi::HidApi;
use mk3_protocol::{
    ControllerConfig, HID_USAGE_PAGE_VENDOR, HID_USAGE_VENDOR, IFACE_DISPLAY, IFACE_HID, PID_MK3,
    VID_NI,
};

use crate::device;
use crate::windows_info;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Print machine-readable JSON instead of text.
    #[arg(long)]
    pub json: bool,
    /// Skip the Windows PnP/driver query.
    #[arg(long)]
    pub no_windows: bool,
    /// Dump the HID report descriptor.
    #[arg(long)]
    pub descriptor: bool,
}

pub fn run(args: Args) -> Result<()> {
    let config = ControllerConfig::load_embedded().context("failed to load embedded MK3 config")?;
    let api = HidApi::new().context("failed to initialise hidapi")?;
    let devices = device::mk3_hid_devices(&api);

    if args.json {
        let values: Vec<_> = devices
            .iter()
            .map(|info| {
                let summary = device::summarize(info);
                serde_json::json!({
                    "path": summary.path,
                    "manufacturer": summary.manufacturer,
                    "product": summary.product,
                    "serial": summary.serial,
                    "release_number": summary.release_number,
                    "interface_number": summary.interface_number,
                    "usage_page": summary.usage_page,
                    "usage": summary.usage,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "device": {
                    "name": config.name,
                    "vendor_id": format!("0x{:04x}", config.vendor_id),
                    "product_id": format!("0x{:04x}", config.product_id),
                    "hid_interface": IFACE_HID,
                    "display_interface": IFACE_DISPLAY,
                },
                "hid_collections": values,
            }))?
        );
    } else {
        print_text(&config, &devices);
    }

    if args.descriptor {
        println!();
        println!("HID report descriptor");
        println!("---------------------");
        if let Some(info) = devices.first() {
            let device = api
                .open_path(info.path())
                .context("failed to open HID collection for descriptor dump")?;
            let mut descriptor = [0u8; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
            let length = device
                .get_report_descriptor(&mut descriptor)
                .context("failed to read HID report descriptor")?;
            println!("{length} bytes");
            for (index, chunk) in descriptor[..length].chunks(16).enumerate() {
                let bytes = chunk
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("  {:04x}: {bytes}", index * 16);
            }
        } else {
            println!("(no HID collection to query)");
        }
    }

    if !args.no_windows {
        println!();
        println!("Windows driver baseline");
        println!("-----------------------");
        if let Err(error) = windows_info::print_baseline() {
            eprintln!("warning: Windows baseline query failed: {error:#}");
        }
    }

    Ok(())
}

fn print_text(config: &ControllerConfig, devices: &[&hidapi::DeviceInfo]) {
    println!("Maschine MK3 hardware lab");
    println!("========================");
    println!(
        "USB device: {:04x}:{:04x} ({})",
        VID_NI, PID_MK3, config.name
    );
    println!("HID interface: {IFACE_HID}");
    println!("Display interface: {IFACE_DISPLAY} (bulk OUT endpoint 0x04)");
    println!(
        "Vendor HID collection: usage page 0x{:04x}, usage 0x{:04x}",
        HID_USAGE_PAGE_VENDOR, HID_USAGE_VENDOR
    );
    println!(
        "Mappings: {} buttons, {} knobs, {} output slots, {} palette entries",
        config.input.buttons.len(),
        config.input.knobs.len(),
        config.output.length,
        config.palette_len()
    );
    println!();
    println!("HID collections found: {}", devices.len());
    if devices.is_empty() {
        println!("  (none - check the USB cable and that the device is powered)");
        return;
    }

    for (index, info) in devices.iter().enumerate() {
        let summary = device::summarize(info);
        println!();
        println!("  [{index}] {}", summary.path);
        if let Some(product) = &summary.product {
            println!("      product:     {product}");
        }
        if let Some(manufacturer) = &summary.manufacturer {
            println!("      manufacturer:{manufacturer}");
        }
        if let Some(serial) = &summary.serial {
            println!("      serial:      {serial}");
        }
        println!("      interface:   {}", summary.interface_number);
        println!(
            "      usage:       page 0x{:04x}, usage 0x{:04x}",
            summary.usage_page, summary.usage
        );
        println!("      release:     0x{:04x}", summary.release_number);
    }
}
