//! Bridge MK3 controls to a configurable MIDI output port.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Args as ClapArgs;
use midir::{MidiOutput, MidiOutputConnection};
use mk3_config::Profile;
use mk3_hardware::{DeviceEvent, Mk3Hid, Mk3Lock};
use mk3_midi::{ControlTracker, MappingEngine, MidiMessage, validate_profile};
use mk3_protocol::ControllerConfig;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Profile JSON to load.
    #[arg(long, default_value = "profiles/default.json")]
    pub profile: PathBuf,
    /// MIDI output port name or substring.
    #[arg(long, default_value = "Maschine MK3 Ctrl MIDI")]
    pub port: String,
    /// List available MIDI output ports and exit.
    #[arg(long)]
    pub list_ports: bool,
    /// Print MIDI messages without opening an output port.
    #[arg(long)]
    pub dry_run: bool,
    /// Print every MIDI message.
    #[arg(long)]
    pub verbose: bool,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    if args.list_ports {
        list_ports()?;
        return Ok(());
    }

    let device = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
    let profile = Profile::load(&args.profile)
        .with_context(|| format!("failed to load profile {}", args.profile.display()))?;
    validate_profile(&profile, &device)?;

    println!(
        "Profile '{}' loaded: {} controls",
        profile.name,
        profile.controls.len()
    );

    let _lock = Mk3Lock::acquire()?;
    let hid = Mk3Hid::open()?;
    println!("MK3 HID connected: {}", hid.summary.path);
    let stop = Arc::new(AtomicBool::new(false));
    let reader = hid.spawn_reader(device, stop)?;

    let mut output = if args.dry_run {
        println!("Dry-run mode: MIDI output disabled");
        None
    } else {
        Some(connect_output(&args.port)?)
    };

    let mut tracker = ControlTracker::new();
    let mut engine = MappingEngine::new(profile);
    let started = Instant::now();

    loop {
        if let Some(seconds) = args.seconds {
            if started.elapsed() >= Duration::from_secs(seconds) {
                break;
            }
        }
        match reader.events.recv_timeout(Duration::from_millis(500)) {
            Ok(DeviceEvent::Connected) => {}
            Ok(DeviceEvent::Controls(frame)) => {
                for event in tracker.update_controls(&frame) {
                    for message in engine.handle(&event) {
                        send(&mut output, message, args.verbose || args.dry_run)?;
                    }
                }
            }
            Ok(DeviceEvent::Pads(report)) => {
                for event in tracker.update_pads(&report) {
                    for message in engine.handle(&event) {
                        send(&mut output, message, args.verbose || args.dry_run)?;
                    }
                }
            }
            Ok(DeviceEvent::Disconnected(error)) => {
                bail!("MK3 HID disconnected: {error}");
            }
            Ok(DeviceEvent::Error(error)) => {
                eprintln!("MK3 input decode error: {error}");
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                bail!("MK3 HID reader stopped");
            }
        }
    }

    println!("MIDI bridge stopped.");
    Ok(())
}

fn connect_output(name_fragment: &str) -> Result<MidiOutputConnection> {
    let output = MidiOutput::new("OpenMachina")?;
    let ports = output.ports();
    let selected = ports.iter().find(|port| {
        output
            .port_name(port)
            .map(|name| name.contains(name_fragment))
            .unwrap_or(false)
    });
    let Some(port) = selected else {
        let names: Vec<String> = ports
            .iter()
            .filter_map(|port| output.port_name(port).ok())
            .collect();
        bail!("MIDI output port containing {name_fragment:?} not found. Available: {names:?}");
    };
    let port_name = output.port_name(port)?;
    let connection = output
        .connect(port, "OpenMachina MIDI")
        .map_err(|error| anyhow::anyhow!("failed to connect to {port_name}: {error}"))?;
    println!("MIDI output connected: {port_name}");
    Ok(connection)
}

fn list_ports() -> Result<()> {
    let output = MidiOutput::new("OpenMachina")?;
    let ports = output.ports();
    if ports.is_empty() {
        println!("No MIDI output ports found.");
        return Ok(());
    }
    for port in ports {
        println!("{}", output.port_name(&port)?);
    }
    Ok(())
}

fn send(
    output: &mut Option<MidiOutputConnection>,
    message: MidiMessage,
    print: bool,
) -> Result<()> {
    if print {
        let bytes = message.as_slice();
        let mut text = String::from("MIDI");
        for byte in bytes {
            text.push_str(&format!(" {byte:02x}"));
        }
        println!("{text}");
    }
    if let Some(connection) = output.as_mut() {
        connection
            .send(message.as_slice())
            .map_err(|error| anyhow::anyhow!("MIDI send failed: {error}"))?;
    }
    Ok(())
}
