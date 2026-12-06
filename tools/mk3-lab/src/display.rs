//! Draw test patterns on the two MK3 displays over the vendor bulk interface.
//!
//! This path only works after Windows interface 5 has been bound to WinUSB
//! (for example with Zadig). Interface 4 must stay on the Microsoft HID driver.

use std::time::Instant;

use anyhow::Result;
use clap::{Args as ClapArgs, ValueEnum};
use mk3_protocol::{
    DISPLAY_HEIGHT, DISPLAY_WIDTH, DisplayFormat, DisplayId, Rect, encode_frame, rgb565,
};

use crate::display_device::DisplayConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatChoice {
    Legacy,
    Padded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DisplayChoice {
    Left,
    Right,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Pattern {
    Bars,
    Gradient,
    Checker,
    Solid,
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, value_enum, default_value_t = FormatChoice::Legacy)]
    pub format: FormatChoice,
    #[arg(long, value_enum, default_value_t = DisplayChoice::Both)]
    pub display: DisplayChoice,
    #[arg(long, value_enum, default_value_t = Pattern::Bars)]
    pub pattern: Pattern,
    /// Send one row per bulk transfer instead of a full frame.
    #[arg(long)]
    pub rows: bool,
    /// Number of full frames to send.
    #[arg(long, default_value_t = 1)]
    pub repeat: u32,
}

pub fn run(args: Args) -> Result<()> {
    let format = match args.format {
        FormatChoice::Legacy => DisplayFormat::Legacy16,
        FormatChoice::Padded => DisplayFormat::Padded32,
    };
    let displays: &[DisplayId] = match args.display {
        DisplayChoice::Left => &[DisplayId::Left],
        DisplayChoice::Right => &[DisplayId::Right],
        DisplayChoice::Both => &[DisplayId::Left, DisplayId::Right],
    };

    let connection = DisplayConnection::open()?;
    println!(
        "Opened MK3 display interface {}.",
        mk3_protocol::IFACE_DISPLAY
    );

    let pixels = make_pattern(args.pattern);
    let start = Instant::now();
    let mut transfers = 0u32;

    for _ in 0..args.repeat {
        for display in displays {
            if args.rows {
                for y in 0..DISPLAY_HEIGHT {
                    let row = &pixels[y * DISPLAY_WIDTH..(y + 1) * DISPLAY_WIDTH];
                    let frame = encode_frame(
                        format,
                        *display,
                        Rect {
                            x: 0,
                            y: y as u16,
                            w: DISPLAY_WIDTH as u16,
                            h: 1,
                        },
                        row,
                    )?;
                    connection.write_frame(&frame)?;
                    transfers += 1;
                }
            } else {
                let frame = encode_frame(format, *display, Rect::FULL, &pixels)?;
                connection.write_frame(&frame)?;
                transfers += 1;
                println!(
                    "sent {:?} frame to {:?}: {} bytes",
                    format,
                    display,
                    frame.len()
                );
            }
        }
    }

    println!("Done: {transfers} bulk transfers in {:?}.", start.elapsed());
    Ok(())
}

fn make_pattern(pattern: Pattern) -> Vec<u16> {
    let mut pixels = vec![0u16; DISPLAY_WIDTH * DISPLAY_HEIGHT];
    match pattern {
        Pattern::Bars => {
            let colors = [
                (255, 0, 0),
                (255, 128, 0),
                (255, 255, 0),
                (0, 255, 0),
                (0, 255, 255),
                (0, 0, 255),
                (128, 0, 255),
                (255, 0, 128),
            ];
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let x = index % DISPLAY_WIDTH;
                let color = colors[(x * colors.len()) / DISPLAY_WIDTH];
                *pixel = rgb565(color.0, color.1, color.2);
            }
        }
        Pattern::Gradient => {
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let x = index % DISPLAY_WIDTH;
                let y = index / DISPLAY_WIDTH;
                let red = (x * 255 / (DISPLAY_WIDTH - 1)) as u8;
                let green = (y * 255 / (DISPLAY_HEIGHT - 1)) as u8;
                *pixel = rgb565(red, green, 128);
            }
        }
        Pattern::Checker => {
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let x = index % DISPLAY_WIDTH;
                let y = index / DISPLAY_WIDTH;
                *pixel = if ((x / 32) + (y / 32)) % 2 == 0 {
                    rgb565(255, 255, 255)
                } else {
                    rgb565(0, 0, 0)
                };
            }
        }
        Pattern::Solid => {
            pixels.fill(rgb565(0, 180, 255));
        }
    }
    pixels
}
