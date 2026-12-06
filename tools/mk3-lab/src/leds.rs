//! Exercise the MK3 button, pad and touch-strip LEDs.

use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args as ClapArgs, ValueEnum};
use mk3_protocol::{
    BUTTON_LED_SLOTS, ColorRgb, ControllerConfig, PAD_COUNT, TOUCHSTRIP_LED_COUNT,
    blank_button_leds, encode_button_leds, encode_pad_leds, fill_button_leds,
};

use crate::device::HidConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Mode {
    /// Light every slot and show a rainbow across the pads.
    All,
    /// Walk one LED at a time so the physical slot can be identified.
    Walk,
    /// Light the pads and touch strip only.
    Pads,
    /// Turn everything off.
    Off,
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, value_enum, default_value_t = Mode::All)]
    pub mode: Mode,
    /// Delay between steps in walk mode.
    #[arg(long, default_value_t = 200)]
    pub delay_ms: u64,
    /// Monochrome LED brightness (0..=63).
    #[arg(long, default_value_t = 63)]
    pub brightness: u8,
}

pub fn run(args: Args) -> Result<()> {
    let config = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
    let connection = HidConnection::open()?;
    println!("Connected: {}", connection.summary.path);
    println!(
        "LED test mode={:?} brightness={} delay={}ms",
        args.mode, args.brightness, args.delay_ms
    );
    println!("If nothing lights, stop and record the raw HID write result.");

    match args.mode {
        Mode::All => {
            let buttons = fill_button_leds(args.brightness.min(config.led_brightest_value));
            write_button_report(&connection, &buttons)?;

            let mut strip = [0u8; TOUCHSTRIP_LED_COUNT];
            let mut pads = [0u8; PAD_COUNT];
            for (index, value) in strip.iter_mut().enumerate() {
                *value = config.nearest_palette_index(hsv_to_rgb(index as f32 * 360.0 / 25.0));
            }
            for (index, value) in pads.iter_mut().enumerate() {
                *value = config.nearest_palette_index(hsv_to_rgb(index as f32 * 360.0 / 16.0));
            }
            write_pad_report(&connection, &strip, &pads)?;
            println!("All LEDs and pads set. Use --mode off to clear.");
        }
        Mode::Pads => {
            let buttons = blank_button_leds();
            write_button_report(&connection, &buttons)?;

            let mut strip = [0u8; TOUCHSTRIP_LED_COUNT];
            let mut pads = [0u8; PAD_COUNT];
            for (index, value) in strip.iter_mut().enumerate() {
                *value = config.nearest_palette_index(hsv_to_rgb(index as f32 * 360.0 / 25.0));
            }
            for (index, value) in pads.iter_mut().enumerate() {
                *value = config.nearest_palette_index(hsv_to_rgb(index as f32 * 360.0 / 16.0));
            }
            write_pad_report(&connection, &strip, &pads)?;
            println!("Pad and touch-strip LEDs set.");
        }
        Mode::Off => {
            write_button_report(&connection, &fill_button_leds(0))?;
            write_pad_report(&connection, &[0u8; TOUCHSTRIP_LED_COUNT], &[0u8; PAD_COUNT])?;
            println!("All LEDs off.");
        }
        Mode::Walk => {
            walk(&connection, &config, &args)?;
        }
    }

    Ok(())
}

fn walk(connection: &HidConnection, config: &ControllerConfig, args: &Args) -> Result<()> {
    let delay = Duration::from_millis(args.delay_ms);
    let brightness = args.brightness.min(config.led_brightest_value);
    let slots = config.button_led_slots();
    let white = config.nearest_palette_index(ColorRgb::WHITE);

    println!("Walking report 0x80 slots 1..={BUTTON_LED_SLOTS}");
    for addr in 1..=BUTTON_LED_SLOTS {
        let mut values = blank_button_leds();
        values[addr - 1] = brightness;
        let named = slots
            .iter()
            .find(|slot| slot.addr == addr)
            .map(|slot| format!("{} ({:?})", slot.name, slot.kind))
            .unwrap_or_else(|| "(unnamed)".to_string());
        println!("  0x80 slot {addr:02}: {named}");
        write_button_report(connection, &values)?;
        sleep(delay);
    }

    println!("Walking report 0x81 pads 1..={PAD_COUNT}");
    for pad in 0..PAD_COUNT {
        let mut pads = [0u8; PAD_COUNT];
        pads[pad] = white;
        write_pad_report(connection, &[0u8; TOUCHSTRIP_LED_COUNT], &pads)?;
        println!("  0x81 pad {:02}", pad + 1);
        sleep(delay);
    }

    println!("Walking report 0x81 touch strip 1..={TOUCHSTRIP_LED_COUNT}");
    for led in 0..TOUCHSTRIP_LED_COUNT {
        let mut strip = [0u8; TOUCHSTRIP_LED_COUNT];
        strip[led] = white;
        write_pad_report(connection, &strip, &[0u8; PAD_COUNT])?;
        println!("  0x81 strip {:02}", led + 1);
        sleep(delay);
    }

    write_button_report(connection, &fill_button_leds(0))?;
    write_pad_report(connection, &[0u8; TOUCHSTRIP_LED_COUNT], &[0u8; PAD_COUNT])?;
    println!("Walk complete; all LEDs off.");
    Ok(())
}

fn write_button_report(connection: &HidConnection, values: &[u8; BUTTON_LED_SLOTS]) -> Result<()> {
    let report = encode_button_leds(values);
    let written = connection
        .device
        .write(&report)
        .context("HID write of report 0x80 failed")?;
    if written != report.len() {
        eprintln!(
            "warning: report 0x80 wrote {written}/{} bytes",
            report.len()
        );
    }
    Ok(())
}

fn write_pad_report(
    connection: &HidConnection,
    strip: &[u8; TOUCHSTRIP_LED_COUNT],
    pads: &[u8; PAD_COUNT],
) -> Result<()> {
    let report = encode_pad_leds(strip, pads);
    let written = connection
        .device
        .write(&report)
        .context("HID write of report 0x81 failed")?;
    if written != report.len() {
        eprintln!(
            "warning: report 0x81 wrote {written}/{} bytes",
            report.len()
        );
    }
    Ok(())
}

fn hsv_to_rgb(hue: f32) -> ColorRgb {
    let h = hue.rem_euclid(360.0) / 60.0;
    let sector = h.floor() as i32;
    let f = h - h.floor();
    let q = 1.0 - f;
    let (r, g, b) = match sector {
        0 => (1.0, f, 0.0),
        1 => (q, 1.0, 0.0),
        2 => (0.0, 1.0, f),
        3 => (0.0, q, 1.0),
        4 => (f, 0.0, 1.0),
        _ => (1.0, 0.0, q),
    };
    ColorRgb::new((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}
