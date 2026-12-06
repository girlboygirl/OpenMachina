//! Persistent WinUSB connection to the MK3 display bulk interface.

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use mk3_protocol::{
    DisplayFormat, DisplayId, EP_DISPLAY_OUT, IFACE_DISPLAY, PID_MK3, Rect, VID_NI, encode_frame,
};
use rusb::{Context as RusbContext, DeviceHandle, UsbContext};

pub struct DisplayConnection {
    // Keep the libusb context alive for the lifetime of the handle.
    pub _context: RusbContext,
    pub handle: DeviceHandle<RusbContext>,
}

impl DisplayConnection {
    pub fn open() -> Result<Self> {
        let context = RusbContext::new().context("failed to initialise libusb")?;
        let devices = context
            .devices()
            .context("failed to enumerate USB devices")?;

        let mut last_error = None;
        for device in devices.iter() {
            let descriptor = match device.device_descriptor() {
                Ok(descriptor) => descriptor,
                Err(error) => {
                    last_error = Some(anyhow!(error));
                    continue;
                }
            };
            if descriptor.vendor_id() != VID_NI || descriptor.product_id() != PID_MK3 {
                continue;
            }
            match device.open() {
                Ok(handle) => {
                    handle.claim_interface(IFACE_DISPLAY).with_context(|| {
                        format!(
                            "failed to claim display interface {IFACE_DISPLAY}; \
                                 is MI_05 bound to WinUSB?"
                        )
                    })?;
                    return Ok(Self {
                        _context: context,
                        handle,
                    });
                }
                Err(error) => last_error = Some(anyhow!(error)),
            }
        }

        Err(last_error.unwrap_or_else(|| {
            anyhow!(
                "Maschine MK3 not found on the libusb/WinUSB path; \
                 bind the Maschine MK3 BD interface (MI_05) to WinUSB"
            )
        }))
    }

    pub fn write_frame(&self, frame: &[u8]) -> Result<()> {
        self.handle
            .write_bulk(EP_DISPLAY_OUT, frame, Duration::from_secs(5))
            .context("display bulk transfer failed")?;
        Ok(())
    }

    pub fn send_frame(
        &self,
        format: DisplayFormat,
        display: DisplayId,
        rect: Rect,
        pixels: &[u16],
    ) -> Result<()> {
        let frame = encode_frame(format, display, rect, pixels)?;
        self.write_frame(&frame)
    }
}
