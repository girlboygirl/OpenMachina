//! Read and decode HID input reports from the MK3 control interface.

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_protocol::{
    ControllerConfig, ControlsFrame, InReport, PAD_PRESS_THRESHOLD, PadSample, PadsReport,
    parse_report,
};

use mk3_hardware::Mk3Hid;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Print every raw input report.
    #[arg(long)]
    pub raw: bool,
    /// Print the byte/bit evidence for every button transition.
    #[arg(long)]
    pub learn: bool,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    let config = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
    let connection = Mk3Hid::open()?;
    println!("Connected: {}", connection.summary.path);
    println!(
        "product={:?} interface={} usage=0x{:04x}:0x{:04x}",
        connection.summary.product,
        connection.summary.interface_number,
        connection.summary.usage_page,
        connection.summary.usage
    );
    println!("Press controls on the MK3. Ctrl+C to stop.");
    if args.learn {
        println!("Learn mode: button transitions include raw byte and bitmask evidence.");
    }

    let start = Instant::now();
    let mut buffer = [0u8; 256];
    let mut previous_controls: Option<ControlsFrame> = None;
    let mut pad_pressed = [false; 16];
    let mut last_pressure = [0u16; 16];
    let mut reports = 0u64;

    loop {
        if let Some(seconds) = args.seconds {
            if start.elapsed() >= Duration::from_secs(seconds) {
                break;
            }
        }

        let read = connection
            .device
            .read_timeout(&mut buffer, 250)
            .context("HID read failed")?;
        if read == 0 {
            continue;
        }
        reports += 1;
        let raw = &buffer[..read];
        let data = normalize_report(raw);

        if args.raw {
            println!("IN len={} {}", data.len(), hex(data));
        }

        match parse_report(data, &config) {
            Ok(InReport::Controls(frame)) => {
                handle_controls(&frame, previous_controls.as_ref(), &args, &config);
                previous_controls = Some(frame);
            }
            Ok(InReport::Pads(frame)) => {
                handle_pads(&frame, &mut pad_pressed, &mut last_pressure, &args);
            }
            Err(error) => {
                println!(
                    "IN len={} {} (decode error: {error})",
                    data.len(),
                    hex(data)
                );
            }
        }
    }

    println!("Stopped after {reports} reports.");
    Ok(())
}

fn handle_controls(
    frame: &ControlsFrame,
    previous: Option<&ControlsFrame>,
    args: &Args,
    config: &ControllerConfig,
) {
    if previous.is_none() {
        let pressed: Vec<&str> = frame
            .buttons
            .iter()
            .filter_map(|(name, pressed)| pressed.then_some(name.as_str()))
            .collect();
        let knobs: Vec<String> = frame
            .knobs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        println!(
            "[CTRL] first report: master={} pressed=[{}] knobs=[{}]",
            frame.master_step,
            pressed.join(", "),
            knobs.join(", ")
        );
    }

    if let Some(previous) = previous {
        for (name, pressed) in &frame.buttons {
            let was = previous.buttons.get(name).copied().unwrap_or(false);
            if *pressed != was {
                if args.learn {
                    if let Some((addr, mask)) = frame_spec(config, name) {
                        println!(
                            "[BTN] {name:<20} {} addr={} mask=0x{:02x}",
                            if *pressed { "DOWN" } else { "UP  " },
                            addr,
                            mask
                        );
                    } else {
                        println!(
                            "[BTN] {name:<20} {}",
                            if *pressed { "DOWN" } else { "UP  " }
                        );
                    }
                } else {
                    println!(
                        "[BTN] {name:<20} {}",
                        if *pressed { "DOWN" } else { "UP  " }
                    );
                }
            }
        }

        let delta = (i16::from(frame.master_step) - i16::from(previous.master_step)).rem_euclid(16);
        let delta = if delta > 8 { delta - 16 } else { delta };
        if delta != 0 {
            println!("[WHEEL] master {:+.0} ({})", delta, frame.master_step);
        }

        for (name, value) in &frame.knobs {
            let old = previous.knobs.get(name).copied().unwrap_or(*value);
            if *value != old {
                if name.starts_with('k') {
                    let old = old % 1000;
                    let value = *value % 1000;
                    let raw = (i32::from(value) - i32::from(old)).rem_euclid(1000);
                    let raw = if raw > 500 { raw - 1000 } else { raw };
                    println!("[KNOB] {name}: {old:#05x} -> {value:#05x} (delta {raw:+})");
                } else {
                    println!("[KNOB] {name}: {old:#05x} -> {value:#05x}");
                }
            }
        }

        for (name, reading) in &frame.touch_strips {
            if let Some(old) = previous.touch_strips.get(name) {
                if reading.value != old.value {
                    println!(
                        "[STRIP] {name}: {} -> {} (t={})",
                        old.value, reading.value, reading.timestamp
                    );
                }
            }
        }
    }
}

fn handle_pads(
    frame: &PadsReport,
    pressed: &mut [bool; 16],
    last_pressure: &mut [u16; 16],
    args: &Args,
) {
    for sample in &frame.samples {
        update_pad(sample, pressed, last_pressure, args);
    }
}

fn update_pad(
    sample: &PadSample,
    pressed: &mut [bool; 16],
    last_pressure: &mut [u16; 16],
    _args: &Args,
) {
    let index = sample.pad as usize;
    if index >= pressed.len() {
        return;
    }
    let is_pressed = sample.pressure > PAD_PRESS_THRESHOLD;
    if is_pressed && !pressed[index] {
        pressed[index] = true;
        println!(
            "[PAD {:02}] DOWN pressure={} (0x{:04x})",
            index + 1,
            sample.pressure,
            sample.pressure
        );
    } else if !is_pressed && pressed[index] {
        pressed[index] = false;
        println!("[PAD {:02}] UP", index + 1);
    } else if is_pressed {
        let old = last_pressure[index];
        let difference = sample.pressure.abs_diff(old);
        if difference >= 32 {
            println!(
                "[PAD {:02}] pressure={} (0x{:04x}) delta={:+}",
                index + 1,
                sample.pressure,
                sample.pressure,
                i32::from(sample.pressure) - i32::from(old)
            );
        }
    }
    last_pressure[index] = sample.pressure;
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

fn frame_spec(config: &ControllerConfig, name: &str) -> Option<(usize, u8)> {
    let spec = config.input.buttons.get(name)?;
    let mask = spec.bitmask_value().ok()?;
    Some((spec.addr, u8::try_from(mask).ok()?))
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}
