use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use mk3_audio::{AudioSnapshot, AudioTap};
use tauri::{AppHandle, Emitter};

use crate::config::AppSettings;

pub struct AudioService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AudioService {
    pub fn start(
        app: AppHandle,
        settings: &AppSettings,
        status: Arc<Mutex<AudioSnapshot>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let port = settings.audio_tap_port;

        let handle = thread::Builder::new()
            .name("openmachina-audio".to_string())
            .spawn(move || {
                let mut tap: Option<AudioTap> = None;
                let mut last_attempt = Instant::now() - Duration::from_secs(10);
                let mut last_publish = Instant::now() - Duration::from_secs(1);

                while !thread_stop.load(Ordering::Relaxed) {
                    if tap.is_none() && last_attempt.elapsed() >= Duration::from_secs(2) {
                        last_attempt = Instant::now();
                        match AudioTap::bind(port) {
                            Ok(new_tap) => {
                                tap = Some(new_tap);
                                publish(&app, &status, AudioSnapshot::listening(port));
                                last_publish = Instant::now();
                            }
                            Err(error) => {
                                publish(
                                    &app,
                                    &status,
                                    AudioSnapshot::disconnected(port, Some(format!("{error:#}"))),
                                );
                            }
                        }
                    }

                    if let Some(active) = tap.as_mut() {
                        let update = active.poll();
                        let failed = update.error.is_some();
                        if last_publish.elapsed() >= Duration::from_millis(100) {
                            publish(&app, &status, update.snapshot(port, !failed));
                            last_publish = Instant::now();
                        }
                        if failed {
                            tap = None;
                            last_attempt = Instant::now();
                        }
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

pub fn publish(app: &AppHandle, status: &Arc<Mutex<AudioSnapshot>>, snapshot: AudioSnapshot) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit("audio-levels", &snapshot);
}
