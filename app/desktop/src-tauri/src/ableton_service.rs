use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mk3_ableton::{AbletonClient, AbletonCommand, AbletonState};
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
    /// Monotonic counter for consumers that need each state packet once.
    pub state_seq: u64,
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
        }
    }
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

            loop {
                if client.is_none() && last_attempt.elapsed() >= Duration::from_secs(2) {
                    last_attempt = Instant::now();
                    match AbletonClient::new(
                        settings.ableton_control_port,
                        settings.ableton_feedback_port,
                    ) {
                        Ok(new_client) => {
                            client = Some(new_client);
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot {
                                    connected: true,
                                    control_port: settings.ableton_control_port,
                                    feedback_port: settings.ableton_feedback_port,
                                    error: None,
                                    state: None,
                                    state_seq: 0,
                                },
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
                            );
                        }
                    }
                }

                while let Ok(command) = rx.try_recv() {
                    if let Some(active) = client.as_ref()
                        && let Err(error) = active.apply(&command)
                    {
                        publish(
                            &app,
                            &status,
                            AbletonSnapshot {
                                connected: false,
                                control_port: settings.ableton_control_port,
                                feedback_port: settings.ableton_feedback_port,
                                error: Some(format!("{error:#}")),
                                state: None,
                                state_seq: 0,
                            },
                        );
                    }
                }

                if let Some(active) = client.as_ref() {
                    match active.recv_state(Duration::from_millis(150)) {
                        Ok(Some(state)) => {
                            state_seq += 1;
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
                                },
                            );
                        }
                        Ok(None) => {}
                        Err(error) => {
                            client = None;
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot::disconnected(
                                    &settings,
                                    Some(format!("{error:#}")),
                                ),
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

fn publish(app: &AppHandle, status: &Arc<Mutex<AbletonSnapshot>>, snapshot: AbletonSnapshot) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit("ableton-state", &snapshot);
}
