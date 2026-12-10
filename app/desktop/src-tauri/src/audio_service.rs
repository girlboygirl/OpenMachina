use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(windows)]
use mk3_audio::SystemMeter;
use mk3_audio::{
    AudioSnapshot, AudioState, AudioTap, SystemSnapshot, TAP_CONTROL_PORT, encode_tap_bands,
    normalize_spectrum_bands,
};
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
        status: Arc<Mutex<AudioState>>,
        bands: Arc<AtomicUsize>,
    ) -> Self {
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
                    bands.load(Ordering::Relaxed),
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
                let mut last_emit = Instant::now() - Duration::from_secs(1);
                let mut rate_window = Instant::now();
                let mut rate_packets = 0u64;
                let mut messages_per_second = 0.0f32;
                let mut poll_micros = 0.0f32;
                let control = UdpSocket::bind(("127.0.0.1", 0)).ok();
                let mut last_bands_sent = None;
                let mut last_bands_send = Instant::now() - Duration::from_secs(10);

                while !thread_stop.load(Ordering::Relaxed) {
                    let desired_bands = normalize_spectrum_bands(bands.load(Ordering::Relaxed));

                    // Tell the tap which bank size to run. Re-send periodically so
                    // a device loaded after the app starts still picks it up.
                    if let Some(socket) = control.as_ref() {
                        if last_bands_sent != Some(desired_bands)
                            || last_bands_send.elapsed() >= Duration::from_secs(2)
                        {
                            let _ = socket.send_to(
                                &encode_tap_bands(desired_bands),
                                ("127.0.0.1", TAP_CONTROL_PORT),
                            );
                            last_bands_sent = Some(desired_bands);
                            last_bands_send = Instant::now();
                        }
                    }

                    if tap.is_none() && last_tap_attempt.elapsed() >= Duration::from_secs(2) {
                        last_tap_attempt = Instant::now();
                        match AudioTap::bind(port, desired_bands) {
                            Ok(new_tap) => {
                                tap = Some(new_tap);
                                tap_snapshot = AudioSnapshot::listening(port, desired_bands);
                                rate_window = Instant::now();
                                rate_packets = 0;
                                messages_per_second = 0.0;
                                last_emit = Instant::now();
                            }
                            Err(error) => {
                                tap_snapshot = AudioSnapshot::disconnected(
                                    port,
                                    Some(format!("{error:#}")),
                                    desired_bands,
                                );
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
                                last_emit = Instant::now();
                            }
                            Err(error) => {
                                system_snapshot =
                                    SystemSnapshot::disconnected(Some(format!("{error:#}")));
                            }
                        }
                    }

                    if let Some(active) = tap.as_mut() {
                        if active.bands() != desired_bands {
                            active.set_bands(desired_bands);
                        }
                        let poll_started = Instant::now();
                        let update = active.poll();
                        let poll_elapsed = poll_started.elapsed().as_secs_f32() * 1.0e6;
                        poll_micros = poll_micros * 0.9 + poll_elapsed * 0.1;
                        let failed = update.error.is_some();
                        let mut snapshot = update.snapshot(port, !failed);
                        let elapsed = rate_window.elapsed();
                        if elapsed >= Duration::from_secs(1) {
                            let packets = update.packets.saturating_sub(rate_packets);
                            messages_per_second = packets as f32 / elapsed.as_secs_f32();
                            rate_packets = update.packets;
                            rate_window = Instant::now();
                        }
                        snapshot.messages_per_second = messages_per_second;
                        snapshot.poll_micros = poll_micros;
                        tap_snapshot = snapshot;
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

                    let snapshot = AudioState {
                        tap: tap_snapshot.clone(),
                        system: system_snapshot.clone(),
                    };
                    if let Ok(mut guard) = status.lock() {
                        *guard = snapshot.clone();
                    }
                    if last_emit.elapsed() >= Duration::from_millis(100) {
                        let _ = app.emit("audio-levels", &snapshot);
                        last_emit = Instant::now();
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
