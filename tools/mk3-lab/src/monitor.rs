//! Receive audio levels from the M4L tap and render them on the MK3 displays.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_display::Canvas;
use mk3_hardware::Mk3Display;
use mk3_protocol::{DisplayFormat, DisplayId};

use crate::dashboard::{self, Levels, db};
use crate::display::FormatChoice;
use crate::osc;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// UDP port used by the Max for Live tap.
    #[arg(long, default_value_t = 57130)]
    pub port: u16,
    /// Display refresh rate.
    #[arg(long, default_value_t = 10)]
    pub fps: u32,
    #[arg(long, value_enum, default_value_t = FormatChoice::Legacy)]
    pub format: FormatChoice,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    let format = match args.format {
        FormatChoice::Legacy => DisplayFormat::Legacy16,
        FormatChoice::Padded => DisplayFormat::Padded32,
    };

    let socket = UdpSocket::bind(("127.0.0.1", args.port))
        .with_context(|| format!("failed to bind UDP port {}", args.port))?;
    socket
        .set_nonblocking(true)
        .context("failed to set UDP socket non-blocking")?;

    let mut display = match Mk3Display::open() {
        Ok(display) => Some(display),
        Err(error) => {
            eprintln!("Display not available yet: {error:#}");
            None
        }
    };
    let mut last_reconnect = Instant::now();

    let mut left = Canvas::mk3();
    let mut right = Canvas::mk3();
    let mut levels = Levels::default();
    let mut hold_l = -120.0f32;
    let mut hold_r = -120.0f32;
    let mut last_packet = Instant::now();
    let mut last_status = Instant::now();
    let mut frames = 0u64;
    let mut transfers = 0u64;
    let mut buffer = [0u8; 2048];
    let frame_budget = Duration::from_secs_f32(1.0 / args.fps.max(1) as f32);
    let started = Instant::now();

    println!(
        "Listening for the M4L tap on 127.0.0.1:{} and rendering at {} fps.",
        args.port, args.fps
    );
    println!("Start audio in Live and keep the OpenMachina Tap on the Master track.");

    loop {
        if let Some(seconds) = args.seconds {
            if started.elapsed() >= Duration::from_secs(seconds) {
                break;
            }
        }
        let frame_start = Instant::now();

        loop {
            match socket.recv_from(&mut buffer) {
                Ok((length, _)) => {
                    if let Some(message) = osc::parse(&buffer[..length]) {
                        levels.apply(&message);
                        last_packet = Instant::now();
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(error) => {
                    eprintln!("UDP receive error: {error}");
                    break;
                }
            }
        }

        let stale = last_packet.elapsed() > Duration::from_secs(2);
        if stale {
            levels = Levels::default();
        }

        let current_l = db(levels.peak_l);
        let current_r = db(levels.peak_r);
        if current_l >= hold_l {
            hold_l = current_l;
        } else {
            hold_l = (hold_l - 0.8).max(-120.0);
        }
        if current_r >= hold_r {
            hold_r = current_r;
        } else {
            hold_r = (hold_r - 0.8).max(-120.0);
        }

        dashboard::draw_dashboard(&mut left, &mut right, &levels, hold_l, hold_r, stale);

        if display.is_none() && last_reconnect.elapsed() >= Duration::from_secs(1) {
            last_reconnect = Instant::now();
            match Mk3Display::open() {
                Ok(reconnected) => {
                    println!("Display reconnected.");
                    display = Some(reconnected);
                    left.invalidate();
                    right.invalidate();
                }
                Err(error) => {
                    eprintln!("Display reconnect failed: {error:#}");
                }
            }
        }

        if let Some(active_display) = display.as_ref() {
            let result = send_updates(active_display, format, DisplayId::Left, &mut left).and_then(
                |left_count| {
                    send_updates(active_display, format, DisplayId::Right, &mut right)
                        .map(|right_count| left_count + right_count)
                },
            );
            match result {
                Ok(count) => {
                    transfers += count;
                    frames += 1;
                }
                Err(error) => {
                    eprintln!("Display lost: {error:#}");
                    display = None;
                    last_reconnect = Instant::now();
                }
            }
        }

        if last_status.elapsed() >= Duration::from_secs(1) {
            println!(
                "peak L/R {:>6.1}/{:>6.1} dBFS  rms L/R {:>6.1}/{:>6.1} dBFS  frames={frames} transfers={transfers} stale={stale}",
                db(levels.peak_l),
                db(levels.peak_r),
                db(levels.rms_l),
                db(levels.rms_r),
            );
            last_status = Instant::now();
        }

        let elapsed = frame_start.elapsed();
        if elapsed < frame_budget {
            std::thread::sleep(frame_budget - elapsed);
        }
    }

    println!("Stopped after {frames} display frames and {transfers} dirty transfers.");
    Ok(())
}

fn send_updates(
    display: &Mk3Display,
    format: DisplayFormat,
    id: DisplayId,
    canvas: &mut Canvas,
) -> Result<u64> {
    let mut count = 0;
    for rect in canvas.updates() {
        let pixels = canvas.rect_pixels(rect);
        display.send_frame(format, id, rect, &pixels)?;
        count += 1;
    }
    Ok(count)
}
