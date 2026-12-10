//! `mk3-lab live` — CLI wrapper around the reusable live-surface engine.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use mk3_ableton::{
    AbletonClient, AbletonCommand, AbletonState, DEFAULT_CONTROL_PORT, DEFAULT_FEEDBACK_PORT,
};
use mk3_live::{AbletonBridge, DisplayFont, LedColors, LiveConfig, LiveStatusSink, RunOptions};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, default_value_t = DEFAULT_CONTROL_PORT)]
    pub control_port: u16,
    #[arg(long, default_value_t = DEFAULT_FEEDBACK_PORT)]
    pub feedback_port: u16,
    /// Do not open the MK3 display interface.
    #[arg(long)]
    pub no_display: bool,
    /// Display refresh rate.
    #[arg(long, default_value_t = 30)]
    pub fps: u32,
    /// Live layout JSON; defaults to `%APPDATA%\OpenMachina\live.json` when present.
    #[arg(long)]
    pub live_config: Option<PathBuf>,
    /// Custom TrueType/OpenType display font; defaults to embedded IBM Plex Mono.
    #[arg(long)]
    pub font: Option<PathBuf>,
    /// Send keyboard-mode notes to this MIDI output (name fragment).
    #[arg(long)]
    pub keyboard_output: Option<String>,
    /// Stop after this many seconds (default: run until Ctrl+C).
    #[arg(long)]
    pub seconds: Option<u64>,
}

struct ClientBridge {
    client: AbletonClient,
}

impl AbletonBridge for ClientBridge {
    fn send(&self, command: AbletonCommand) -> Result<()> {
        self.client.apply(&command)
    }

    fn take_state(&self) -> Option<AbletonState> {
        self.client.try_recv_state().ok().flatten()
    }
}

pub fn run(args: Args) -> Result<()> {
    let client = AbletonClient::new(args.control_port, args.feedback_port)
        .context("failed to create Ableton client")?;
    let live = load_config(args.live_config)?;
    let font_bytes = args
        .font
        .as_ref()
        .map(|path| {
            fs::read(path).with_context(|| format!("failed to read font {}", path.display()))
        })
        .transpose()?;
    let last = Arc::new(Mutex::new(String::new()));
    let printer: LiveStatusSink = Arc::new(move |snapshot| {
        let line = format!("[LIVE] {}", snapshot.summary());
        let Ok(mut previous) = last.lock() else {
            return;
        };
        if *previous != line {
            println!("{line}");
            *previous = line;
        }
    });

    mk3_live::run(
        Arc::new(ClientBridge { client }),
        live,
        RunOptions {
            fps: args.fps,
            no_display: args.no_display,
            font: font_bytes.map(|bytes| DisplayFont::new(Some(bytes))),
            stop: Arc::new(AtomicBool::new(false)),
            max_duration: args.seconds.map(Duration::from_secs),
            audio_state: None,
            led_colors: Arc::new(Mutex::new(LedColors::default())),
            on_status: Some(printer),
            keyboard_output: args.keyboard_output,
            keyboard_prefs: None,
        },
    )
}

fn load_config(path: Option<PathBuf>) -> Result<LiveConfig> {
    let Some(path) = path.or_else(default_config_path) else {
        return Ok(LiveConfig::default());
    };
    if !path.exists() {
        return Ok(LiveConfig::default());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let config: LiveConfig = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    config.validate()?;
    Ok(config)
}

fn default_config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("OpenMachina").join("live.json"))
}
