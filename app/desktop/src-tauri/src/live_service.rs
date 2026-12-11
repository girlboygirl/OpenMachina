use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use mk3_ableton::{AbletonCommand, AbletonState};
use mk3_audio::AudioState;
use mk3_live::{
    AbletonBridge, DisplayFont, KeyboardPrefsSink, LedColors, LiveConfig, LiveSnapshot,
    LiveStatusSink, RunOptions,
};
use tauri::{AppHandle, Emitter};

use crate::ableton_service::AbletonSnapshot;
use crate::config::AppSettings;

struct ServiceBridge {
    commands: Sender<AbletonCommand>,
    status: Arc<Mutex<AbletonSnapshot>>,
    seen_state: AtomicU64,
    seen_meters: AtomicU64,
}

impl ServiceBridge {
    fn new(commands: Sender<AbletonCommand>, status: Arc<Mutex<AbletonSnapshot>>) -> Self {
        Self {
            commands,
            status,
            seen_state: AtomicU64::new(0),
            seen_meters: AtomicU64::new(0),
        }
    }
}

impl AbletonBridge for ServiceBridge {
    fn send(&self, command: AbletonCommand) -> Result<()> {
        self.commands
            .send(command)
            .map_err(|_| anyhow!("Ableton service is not running"))
    }

    fn take_state(&self) -> Option<AbletonState> {
        let snapshot = self.status.lock().ok()?;
        if snapshot.state_seq <= self.seen_state.load(Ordering::Relaxed) {
            return None;
        }
        self.seen_state.store(snapshot.state_seq, Ordering::Relaxed);
        snapshot.state.clone()
    }

    fn take_meters(&self) -> Option<Vec<f32>> {
        let snapshot = self.status.lock().ok()?;
        if snapshot.meter_seq <= self.seen_meters.load(Ordering::Relaxed) {
            return None;
        }
        self.seen_meters
            .store(snapshot.meter_seq, Ordering::Relaxed);
        Some(snapshot.meters.clone())
    }
}

pub struct LiveService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    font: Option<Arc<DisplayFont>>,
}

pub struct LiveInputs {
    pub ableton_status: Arc<Mutex<AbletonSnapshot>>,
    pub audio_status: Arc<Mutex<AudioState>>,
    pub led_colors: Arc<Mutex<LedColors>>,
    pub live_status: Arc<Mutex<LiveSnapshot>>,
}

impl LiveService {
    pub fn idle() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
            font: None,
        }
    }

    pub fn start(
        app: AppHandle,
        settings: &AppSettings,
        live: LiveConfig,
        ableton_commands: Sender<AbletonCommand>,
        inputs: LiveInputs,
        live_path: PathBuf,
    ) -> Self {
        let LiveInputs {
            ableton_status,
            audio_status,
            led_colors,
            live_status: status,
        } = inputs;
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let ableton_ready = ableton_status.clone();
        let bridge = Arc::new(ServiceBridge::new(ableton_commands, ableton_status));
        let fps = settings.display_fps;
        let keyboard_output = settings.keyboard_output_port.clone();
        let keyboard_prefs: KeyboardPrefsSink = {
            let live = live.clone();
            Arc::new(move |keyboard| {
                let mut config = live.clone();
                config.keyboard = keyboard;
                crate::config::save_json(&live_path, &config)
            })
        };
        let font_bytes = match load_font(&settings.display_font) {
            Ok(font_bytes) => font_bytes,
            Err(error) => {
                let mut snapshot = LiveSnapshot::stopped();
                snapshot.error = Some(format!("{error:#}"));
                publish(&app, &status, snapshot);
                return Self {
                    stop,
                    handle: None,
                    font: None,
                };
            }
        };
        let font = DisplayFont::new(font_bytes);
        let thread_font = font.clone();

        let handle = thread::Builder::new()
            .name("openmachina-live".to_string())
            .spawn(move || {
                let sink: LiveStatusSink = Arc::new({
                    let app = app.clone();
                    let status = status.clone();
                    move |snapshot| publish(&app, &status, snapshot)
                });

                let mut last_error = None;
                while !thread_stop.load(Ordering::Relaxed) {
                    let ready = ableton_ready
                        .lock()
                        .map(|snapshot| snapshot.connected)
                        .unwrap_or(false);
                    if !ready {
                        let mut snapshot = LiveSnapshot::stopped();
                        snapshot.error = Some("Waiting for the Ableton OSC bridge".to_string());
                        sink(snapshot);
                        for _ in 0..5 {
                            if thread_stop.load(Ordering::Relaxed) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(100));
                        }
                        continue;
                    }
                    let options = RunOptions {
                        fps,
                        no_display: false,
                        font: Some(thread_font.clone()),
                        stop: thread_stop.clone(),
                        max_duration: None,
                        audio_state: Some(audio_status.clone()),
                        led_colors: led_colors.clone(),
                        on_status: Some(sink.clone()),
                        keyboard_output: Some(keyboard_output.clone()),
                        keyboard_prefs: Some(keyboard_prefs.clone()),
                    };
                    match mk3_live::run(bridge.clone(), live.clone(), options) {
                        Ok(()) => {
                            last_error = None;
                            break;
                        }
                        Err(error) => {
                            last_error = Some(format!("{error:#}"));
                            let mut snapshot = LiveSnapshot::stopped();
                            snapshot.error = last_error.clone();
                            sink(snapshot);
                            for _ in 0..20 {
                                if thread_stop.load(Ordering::Relaxed) {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(100));
                            }
                        }
                    }
                }

                let mut snapshot = LiveSnapshot::stopped();
                snapshot.error = last_error;
                sink(snapshot);
            })
            .expect("failed to start live-surface thread");

        Self {
            stop,
            handle: Some(handle),
            font: Some(font),
        }
    }

    pub fn set_font(&self, bytes: Option<Vec<u8>>) {
        if let Some(font) = &self.font {
            font.set(bytes);
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let Some(handle) = self.handle.take() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while !handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
        // A live thread blocked in a USB call is left to exit on its own; the
        // next surface start reports the lock until it does.
    }
}

impl Drop for LiveService {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn publish(app: &AppHandle, status: &Arc<Mutex<LiveSnapshot>>, snapshot: LiveSnapshot) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit("live-state", &snapshot);
}

pub fn load_font(display_font: &str) -> Result<Option<Vec<u8>>> {
    let value = display_font.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("IBM Plex Mono (embedded)") {
        return Ok(None);
    }
    let path = PathBuf::from(value);
    let bytes = fs::read(&path)
        .with_context(|| format!("failed to read display font {}", path.display()))?;
    mk3_display::validate_font(&bytes)
        .map_err(|_| anyhow!("invalid display font {}", path.display()))?;
    Ok(Some(bytes))
}
