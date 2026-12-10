use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mk3_ableton::{AbletonClient, AbletonCommand, AbletonPacket, AbletonState};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::config::AppSettings;

#[derive(Debug, Clone, Serialize)]
pub struct AbletonSnapshot {
    pub connected: bool,
    pub control_port: u16,
    pub feedback_port: u16,
    pub error: Option<String>,
    pub state: Option<AbletonState>,
    /// Monotonic counter for consumers that need each full state packet once.
    pub state_seq: u64,
    /// Unix milliseconds of the last state packet, for feedback freshness in the shell.
    pub last_state_ms: Option<u64>,
    /// Latest interleaved left/right meter values.
    pub meters: Vec<f32>,
    /// Monotonic counter for consumers that need each meter packet once.
    pub meter_seq: u64,
}

impl AbletonSnapshot {
    pub fn disconnected(settings: &AppSettings, error: Option<String>) -> Self {
        Self {
            connected: false,
            control_port: settings.ableton_control_port,
            feedback_port: settings.ableton_feedback_port,
            error,
            state: None,
            state_seq: 0,
            last_state_ms: None,
            meters: Vec::new(),
            meter_seq: 0,
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}

pub fn start(
    app: AppHandle,
    settings: AppSettings,
    status: Arc<Mutex<AbletonSnapshot>>,
) -> Sender<AbletonCommand> {
    let (tx, rx) = mpsc::channel::<AbletonCommand>();
    thread::Builder::new()
        .name("openmachina-ableton".to_string())
        .spawn(move || {
            let mut client: Option<AbletonClient> = None;
            let mut last_attempt = Instant::now() - Duration::from_secs(10);
            let mut state_seq = 0u64;
            let mut last_state_ms: Option<u64> = None;
            let mut meter_seq = 0u64;
            let mut latest_state: Option<AbletonState> = None;
            let mut latest_meters: Vec<f32> = Vec::new();
            let mut last_emit = Instant::now() - Duration::from_secs(1);

            loop {
                if client.is_none() && last_attempt.elapsed() >= Duration::from_secs(2) {
                    last_attempt = Instant::now();
                    match AbletonClient::new(
                        settings.ableton_control_port,
                        settings.ableton_feedback_port,
                    ) {
                        Ok(new_client) => {
                            client = Some(new_client);
                            latest_state = None;
                            latest_meters.clear();
                            last_state_ms = None;
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot {
                                    connected: true,
                                    control_port: settings.ableton_control_port,
                                    feedback_port: settings.ableton_feedback_port,
                                    error: None,
                                    state: None,
                                    state_seq,
                                    last_state_ms,
                                    meters: Vec::new(),
                                    meter_seq,
                                },
                                true,
                            );
                        }
                        Err(error) => {
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot::disconnected(
                                    &settings,
                                    Some(format!("{error:#}")),
                                ),
                                true,
                            );
                        }
                    }
                }

                while let Ok(command) = rx.try_recv() {
                    if let Some(active) = client.as_ref()
                        && let Err(error) = active.apply(&command)
                    {
                        client = None;
                        latest_state = None;
                        latest_meters.clear();
                        last_state_ms = None;
                        publish(
                            &app,
                            &status,
                            AbletonSnapshot {
                                connected: false,
                                control_port: settings.ableton_control_port,
                                feedback_port: settings.ableton_feedback_port,
                                error: Some(format!("{error:#}")),
                                state: None,
                                state_seq,
                                last_state_ms: None,
                                meters: Vec::new(),
                                meter_seq,
                            },
                            true,
                        );
                    }
                }

                if let Some(active) = client.as_ref() {
                    match active.recv_packet(Duration::from_millis(20)) {
                        Ok(Some(AbletonPacket::State(state))) => {
                            state_seq += 1;
                            last_state_ms = Some(now_ms());
                            latest_state = Some(state.clone());
                            latest_meters.clear();
                            last_emit = Instant::now();
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot {
                                    connected: true,
                                    control_port: settings.ableton_control_port,
                                    feedback_port: settings.ableton_feedback_port,
                                    error: None,
                                    state: Some(state),
                                    state_seq,
                                    last_state_ms,
                                    meters: Vec::new(),
                                    meter_seq,
                                },
                                true,
                            );
                        }
                        Ok(Some(AbletonPacket::Meters(values))) => {
                            let Some(state) = latest_state.as_mut() else {
                                continue;
                            };
                            if !state.apply_meters(&values) {
                                continue;
                            }
                            latest_meters = values;
                            meter_seq += 1;
                            let emit = last_emit.elapsed() >= Duration::from_millis(100);
                            if emit {
                                last_emit = Instant::now();
                            }
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot {
                                    connected: true,
                                    control_port: settings.ableton_control_port,
                                    feedback_port: settings.ableton_feedback_port,
                                    error: None,
                                    state: Some(state.clone()),
                                    state_seq,
                                    last_state_ms,
                                    meters: latest_meters.clone(),
                                    meter_seq,
                                },
                                emit,
                            );
                        }
                        Ok(None) => {}
                        Err(error) => {
                            client = None;
                            latest_state = None;
                            latest_meters.clear();
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot::disconnected(
                                    &settings,
                                    Some(format!("{error:#}")),
                                ),
                                true,
                            );
                        }
                    }
                } else {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        })
        .expect("failed to start Ableton service thread");
    tx
}

fn publish(
    app: &AppHandle,
    status: &Arc<Mutex<AbletonSnapshot>>,
    snapshot: AbletonSnapshot,
    emit: bool,
) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    if emit {
        let _ = app.emit("ableton-state", &snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk3_ableton::TrackState;

    #[test]
    fn merges_meter_packets_into_track_state() {
        let mut state = AbletonState {
            tracks: vec![TrackState::default(), TrackState::default()],
            ..AbletonState::default()
        };
        assert!(state.apply_meters(&[0.1, 0.2, 0.3, 0.4]));
        assert!((state.tracks[0].output_meter_left - 0.1).abs() < 1.0e-6);
        assert!((state.tracks[0].output_meter_right - 0.2).abs() < 1.0e-6);
        assert!((state.tracks[1].output_meter_left - 0.3).abs() < 1.0e-6);
        assert!((state.tracks[1].output_meter_right - 0.4).abs() < 1.0e-6);
    }

    #[test]
    fn ignores_short_or_unchanged_meter_packets() {
        let mut state = AbletonState {
            tracks: vec![TrackState::default()],
            ..AbletonState::default()
        };
        assert!(!state.apply_meters(&[]));
        assert!(!state.apply_meters(&[0.0]));
        assert!(state.apply_meters(&[1.5, -0.5]));
        assert!((state.tracks[0].output_meter_left - 1.0).abs() < 1.0e-6);
        assert_eq!(state.tracks[0].output_meter_right, 0.0);
        assert!(!state.apply_meters(&[1.0, 0.0]));
    }
}
