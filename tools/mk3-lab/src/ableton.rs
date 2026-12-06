//! Test and control the OpenMachina Ableton Remote Script.

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_ableton::{AbletonClient, AbletonState, DEFAULT_CONTROL_PORT, DEFAULT_FEEDBACK_PORT};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, default_value_t = DEFAULT_CONTROL_PORT)]
    pub control_port: u16,
    #[arg(long, default_value_t = DEFAULT_FEEDBACK_PORT)]
    pub feedback_port: u16,
    /// Print incoming Ableton state.
    #[arg(long)]
    pub status: bool,
    /// Status duration in seconds.
    #[arg(long, default_value_t = 5)]
    pub seconds: u64,
    #[arg(long)]
    pub play: bool,
    #[arg(long)]
    pub stop: bool,
    #[arg(long)]
    pub record: bool,
    #[arg(long)]
    pub select_track: Option<usize>,
    #[arg(long)]
    pub volume: Option<f64>,
    #[arg(long)]
    pub pan: Option<f64>,
    #[arg(long)]
    pub mute: Option<bool>,
    #[arg(long)]
    pub solo: Option<bool>,
    /// Send index and value, e.g. --send 0 0.5
    #[arg(long, num_args = 2, value_names = ["INDEX", "VALUE"])]
    pub send: Option<Vec<f64>>,
    /// Device index, parameter index and normalized value.
    #[arg(long, num_args = 3, value_names = ["DEVICE", "PARAM", "VALUE"])]
    pub device_param: Option<Vec<f64>>,
    /// Track index and clip-slot index.
    #[arg(long, num_args = 2, value_names = ["TRACK", "SLOT"])]
    pub clip: Option<Vec<usize>>,
    #[arg(long)]
    pub scene: Option<usize>,
    #[arg(long)]
    pub tempo: Option<f64>,
    #[arg(long)]
    pub refresh: bool,
}

pub fn run(args: Args) -> Result<()> {
    let client = AbletonClient::new(args.control_port, args.feedback_port)
        .context("failed to create Ableton client")?;

    let mut action = false;
    if args.play {
        client.play()?;
        action = true;
    }
    if args.stop {
        client.stop()?;
        action = true;
    }
    if args.record {
        client.record(None)?;
        action = true;
    }
    if let Some(index) = args.select_track {
        client.select_track(index)?;
        action = true;
    }
    if let Some(value) = args.volume {
        client.set_volume(value)?;
        action = true;
    }
    if let Some(value) = args.pan {
        client.set_pan(value)?;
        action = true;
    }
    if let Some(value) = args.mute {
        client.set_mute(value)?;
        action = true;
    }
    if let Some(value) = args.solo {
        client.set_solo(value)?;
        action = true;
    }
    if let Some(send) = &args.send {
        client.set_send(send[0] as usize, send[1])?;
        action = true;
    }
    if let Some(param) = &args.device_param {
        client.set_device_parameter(param[0] as usize, param[1] as usize, param[2])?;
        action = true;
    }
    if let Some(clip) = &args.clip {
        client.launch_clip(clip[0], clip[1])?;
        action = true;
    }
    if let Some(scene) = args.scene {
        client.launch_scene(scene)?;
        action = true;
    }
    if let Some(tempo) = args.tempo {
        client.set_tempo(tempo)?;
        action = true;
    }
    if args.refresh {
        client.refresh()?;
        action = true;
    }

    if action {
        // Give Live a moment to process and send the next state packet.
        std::thread::sleep(Duration::from_millis(250));
    }

    if args.status || !action {
        let started = Instant::now();
        let mut received = false;
        while started.elapsed() < Duration::from_secs(args.seconds.max(1)) {
            match client.recv_state(Duration::from_millis(500)) {
                Ok(Some(state)) => {
                    received = true;
                    print_state(&state);
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("Ableton state error: {error:#}");
                    break;
                }
            }
        }
        if !received {
            eprintln!(
                "No Ableton state received. Is the OpenMachina Remote Script selected as a Control Surface?"
            );
        }
    }

    Ok(())
}

fn print_state(state: &AbletonState) {
    let selected = state
        .selected_track()
        .map(|track| track.name.as_str())
        .unwrap_or("<none>");
    println!(
        "tempo={:.1} playing={} recording={} metronome={} selected={} ({}) tracks={} devices={}",
        state.tempo,
        state.playing,
        state.recording,
        state.metronome,
        state.selected_track,
        selected,
        state.tracks.len(),
        state.devices.len()
    );
    if let Some(track) = state.selected_track() {
        println!(
            "  track '{}': volume={:.3} pan={:+.3} mute={} solo={} sends={:?} clips={}/{}",
            track.name,
            track.volume,
            track.pan,
            track.mute,
            track.solo,
            track.sends,
            track.clips.iter().filter(|clip| clip.has_clip).count(),
            track.clips.len()
        );
    }
    for (index, device) in state.devices.iter().take(4).enumerate() {
        println!(
            "  device {index}: {} parameters={}",
            device.name,
            device.parameters.len()
        );
    }
}
