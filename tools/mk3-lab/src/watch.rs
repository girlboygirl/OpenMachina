//! Watch the MK3 across unplug/replug cycles and keep reading HID input.

use std::time::Duration;

use anyhow::Result;
use clap::Args as ClapArgs;
use mk3_protocol::{ControllerConfig, InReport, parse_report};

use crate::device::HidConnection;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Delay between presence polls while disconnected.
    #[arg(long, default_value_t = 1)]
    pub poll_secs: u64,
}

pub fn run(args: Args) -> Result<()> {
    let config = ControllerConfig::load_embedded()?;
    let poll = Duration::from_secs(args.poll_secs.max(1));
    let mut was_present = false;

    loop {
        match HidConnection::open() {
            Ok(connection) => {
                was_present = true;
                println!(
                    "[WATCH] connected: {} (interface {}, usage 0x{:04x}:0x{:04x})",
                    connection.summary.path,
                    connection.summary.interface_number,
                    connection.summary.usage_page,
                    connection.summary.usage
                );
                let mut buffer = [0u8; 256];
                loop {
                    match connection.device.read_timeout(&mut buffer, 500) {
                        Ok(0) => continue,
                        Ok(read) => {
                            let raw = &buffer[..read];
                            let data = if matches!(raw.first(), Some(1 | 2)) {
                                raw
                            } else if raw.len() > 1 && matches!(raw.get(1), Some(1 | 2)) {
                                &raw[1..]
                            } else {
                                raw
                            };
                            match parse_report(data, &config) {
                                Ok(InReport::Controls(frame)) => {
                                    let pressed: Vec<&str> = frame
                                        .buttons
                                        .iter()
                                        .filter_map(|(name, pressed)| {
                                            pressed.then_some(name.as_str())
                                        })
                                        .collect();
                                    println!(
                                        "[WATCH] controls len={} master={} pressed=[{}]",
                                        data.len(),
                                        frame.master_step,
                                        pressed.join(", ")
                                    );
                                }
                                Ok(InReport::Pads(frame)) => {
                                    println!(
                                        "[WATCH] pads len={} samples={:?}",
                                        data.len(),
                                        frame.samples
                                    );
                                }
                                Err(error) => {
                                    println!(
                                        "[WATCH] report 0x{:02x} len={} decode error: {error}",
                                        data.first().copied().unwrap_or(0),
                                        data.len()
                                    );
                                }
                            }
                        }
                        Err(error) => {
                            println!("[WATCH] disconnected: {error}");
                            break;
                        }
                    }
                }
            }
            Err(error) => {
                if was_present {
                    println!("[WATCH] device missing: {error}");
                    was_present = false;
                }
                std::thread::sleep(poll);
            }
        }
    }
}
