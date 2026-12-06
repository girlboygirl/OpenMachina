//! Watch the MK3 across unplug/replug cycles using the background event stream.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Args as ClapArgs;
use mk3_hardware::{DeviceEvent, Mk3Hid};
use mk3_protocol::ControllerConfig;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Delay between presence polls while disconnected.
    #[arg(long, default_value_t = 1)]
    pub poll_secs: u64,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    let config = ControllerConfig::load_embedded()?;
    let poll = Duration::from_secs(args.poll_secs.max(1));
    let mut was_present = false;
    let started = Instant::now();
    let deadline = args
        .seconds
        .map(|seconds| started + Duration::from_secs(seconds));

    loop {
        if let Some(seconds) = args.seconds {
            if started.elapsed() >= Duration::from_secs(seconds) {
                break;
            }
        }
        match Mk3Hid::open() {
            Ok(hid) => {
                was_present = true;
                println!(
                    "[WATCH] connected: {} (interface {}, usage 0x{:04x}:0x{:04x})",
                    hid.summary.path,
                    hid.summary.interface_number,
                    hid.summary.usage_page,
                    hid.summary.usage
                );

                let stop = Arc::new(AtomicBool::new(false));
                match hid.spawn_reader(config.clone(), stop) {
                    Ok(mut reader) => {
                        loop {
                            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                                reader.stop();
                                return Ok(());
                            }
                            match reader.events.recv_timeout(Duration::from_millis(500)) {
                                Ok(DeviceEvent::Connected) => {}
                                Ok(DeviceEvent::Controls(frame)) => {
                                    let pressed: Vec<&str> = frame
                                        .buttons
                                        .iter()
                                        .filter_map(|(name, pressed)| {
                                            pressed.then_some(name.as_str())
                                        })
                                        .collect();
                                    println!(
                                        "[WATCH] controls len={} master={} pressed=[{}]",
                                        frame.raw.len(),
                                        frame.master_step,
                                        pressed.join(", ")
                                    );
                                }
                                Ok(DeviceEvent::Pads(frame)) => {
                                    println!(
                                        "[WATCH] pads len={} samples={:?}",
                                        frame.raw.len(),
                                        frame.samples
                                    );
                                }
                                Ok(DeviceEvent::Disconnected(error)) => {
                                    println!("[WATCH] disconnected: {error}");
                                    break;
                                }
                                Ok(DeviceEvent::Error(error)) => {
                                    println!("[WATCH] decode error: {error}");
                                }
                                Err(RecvTimeoutError::Timeout) => continue,
                                Err(RecvTimeoutError::Disconnected) => break,
                            }
                        }
                        reader.stop();
                    }
                    Err(error) => {
                        println!("[WATCH] failed to start reader: {error:#}");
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

    Ok(())
}
