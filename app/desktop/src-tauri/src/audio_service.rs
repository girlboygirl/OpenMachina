use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(windows)]
use mk3_audio::SystemMeter;
use mk3_audio::{AudioSnapshot, AudioState, AudioTap, SystemSnapshot};
use tauri::{AppHandle, Emitter};

use crate::config::AppSettings;

pub struct AudioService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AudioService {
    pub fn start(app: AppHandle, settings: &AppSettings, status: Arc<Mutex<AudioState>>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let port = settings.audio_tap_port;

        let handle = thread::Builder::new()
            .name("openmachina-audio".to_string())
            .spawn(move || {
                let mut tap: Option<AudioTap> = None;
                #[cfg(windows)]
                let mut system: Option<SystemMeter> = None;
                let mut tap_snapshot = AudioSnapshot::disconnected(
                    port,
                    Some("Starting audio tap listener".to_string()),
                );
                #[cfg(not(windows))]
                let mut system_snapshot = SystemSnapshot::disconnected(Some(
                    "System metering is Windows-only".to_string(),
                ));
                #[cfg(windows)]
                let mut system_snapshot =
                    SystemSnapshot::disconnected(Some("Starting Windows system meter".to_string()));
                let mut last_tap_attempt = Instant::now() - Duration::from_secs(10);
                #[cfg(windows)]
                let mut last_system_attempt = Instant::now() - Duration::from_secs(10);
                let mut last_publish = Instant::now() - Duration::from_secs(1);

                while !thread_stop.load(Ordering::Relaxed) {
                    if tap.is_none() && last_tap_attempt.elapsed() >= Duration::from_secs(2) {
                        last_tap_attempt = Instant::now();
                        match AudioTap::bind(port) {
                            Ok(new_tap) => {
                                tap = Some(new_tap);
                                tap_snapshot = AudioSnapshot::listening(port);
                                last_publish = Instant::now();
                            }
                            Err(error) => {
                                tap_snapshot =
                                    AudioSnapshot::disconnected(port, Some(format!("{error:#}")));
                            }
                        }
                    }

                    #[cfg(windows)]
                    if system.is_none() && last_system_attempt.elapsed() >= Duration::from_secs(2) {
                        last_system_attempt = Instant::now();
                        match SystemMeter::connect_default() {
                            Ok(new_meter) => {
                                system_snapshot =
                                    SystemSnapshot::listening(new_meter.name().to_string());
                                system = Some(new_meter);
                                last_publish = Instant::now();
                            }
                            Err(error) => {
                                system_snapshot =
                                    SystemSnapshot::disconnected(Some(format!("{error:#}")));
                            }
                        }
                    }

                    if let Some(active) = tap.as_mut() {
                        let update = active.poll();
                        let failed = update.error.is_some();
                        tap_snapshot = update.snapshot(port, !failed);
                        if failed {
                            tap = None;
                            last_tap_attempt = Instant::now();
                        }
                    }

                    #[cfg(windows)]
                    if let Some(active) = system.as_ref() {
                        system_snapshot = active.snapshot();
                        if !system_snapshot.listening {
                            system = None;
                            last_system_attempt = Instant::now();
                        }
                    }

                    if last_publish.elapsed() >= Duration::from_millis(100) {
                        publish(
                            &app,
                            &status,
                            AudioState {
                                tap: tap_snapshot.clone(),
                                system: system_snapshot.clone(),
                            },
                        );
                        last_publish = Instant::now();
                    }

                    thread::sleep(Duration::from_millis(20));
                }
            })
            .expect("failed to start audio tap thread");

        Self {
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioService {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn publish(app: &AppHandle, status: &Arc<Mutex<AudioState>>, snapshot: AudioState) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit("audio-levels", &snapshot);
}
