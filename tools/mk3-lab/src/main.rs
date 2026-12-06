//! `mk3-lab` — hardware diagnostic CLI for the Maschine MK3.

mod ableton;
mod dashboard;
mod display;
mod input;
mod inspect;
mod leds;
mod live;
mod midi;
mod monitor;
mod osc;
mod watch;
mod windows_info;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "mk3-lab",
    version,
    about = "Diagnose and exercise a Native Instruments Maschine MK3"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Enumerate the device, HID collections and Windows driver bindings.
    Inspect(inspect::Args),
    /// Read and decode HID input reports.
    Input(input::Args),
    /// Exercise the button, pad and touch-strip LEDs.
    Leds(leds::Args),
    /// Draw test patterns on the two displays (requires WinUSB on interface 5).
    Display(display::Args),
    /// Render live peak/RMS levels from the M4L tap on both displays.
    Monitor(monitor::Args),
    /// Map MK3 controls to a MIDI output using a profile.
    Midi(midi::Args),
    /// Control and inspect the Ableton Remote Script over OSC/UDP.
    Ableton(ableton::Args),
    /// Run the MK3 as an Ableton control surface with display feedback.
    Live(live::Args),
    /// Watch for device connect/disconnect and read input.
    Watch(watch::Args),
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect(args) => inspect::run(args),
        Command::Input(args) => input::run(args),
        Command::Leds(args) => leds::run(args),
        Command::Display(args) => display::run(args),
        Command::Monitor(args) => monitor::run(args),
        Command::Midi(args) => midi::run(args),
        Command::Ableton(args) => ableton::run(args),
        Command::Live(args) => live::run(args),
        Command::Watch(args) => watch::run(args),
    }
}
