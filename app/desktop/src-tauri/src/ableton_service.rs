use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mk3_ableton::{AbletonClient, AbletonState};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::config::AppSettings;

#[derive(Debug, Clone, Serialize)]
pub struct AbletonSnapshot {
    pub connected: bool,
    pub control_port: u16,
    pub feedback_port: u16,
    pub error: Option<String>,
    pub state: Option<AbletonState>,
}

impl AbletonSnapshot {
    pub fn disconnected(settings: &AppSettings, error: Option<String>) -> Self {
        Self {
            connected: false,
            control_port: settings.ableton_control_port,
            feedback_port: settings.ableton_feedback_port,
            error,
            state: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AbletonCommand {
    Play,
    Stop,
    Record {
        enabled: Option<bool>,
    },
    SelectTrack {
        index: usize,
    },
    SetVolume {
        value: f64,
    },
    AdjustVolume {
        delta: f64,
    },
    SetPan {
        value: f64,
    },
    AdjustPan {
        delta: f64,
    },
    SetMute {
        value: bool,
    },
    SetSolo {
        value: bool,
    },
    SetSend {
        index: usize,
        value: f64,
    },
    AdjustSend {
        index: usize,
        delta: f64,
    },
    SetDeviceParameter {
        device: usize,
        parameter: usize,
        value: f64,
    },
    AdjustDeviceParameter {
        device: usize,
        parameter: usize,
        delta: f64,
    },
    SetDeviceOn {
        device: usize,
        enabled: bool,
    },
    LaunchClip {
        track: usize,
        slot: usize,
    },
    LaunchScene {
        scene: usize,
    },
    SetTempo {
        bpm: f64,
    },
    Refresh,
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

            loop {
                if client.is_none() && last_attempt.elapsed() >= Duration::from_secs(2) {
                    last_attempt = Instant::now();
                    match AbletonClient::new(
                        settings.ableton_control_port,
                        settings.ableton_feedback_port,
                    ) {
                        Ok(new_client) => {
                            client = Some(new_client);
                            let snapshot = AbletonSnapshot {
                                connected: true,
                                control_port: settings.ableton_control_port,
                                feedback_port: settings.ableton_feedback_port,
                                error: None,
                                state: None,
                            };
                            publish(&app, &status, snapshot);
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
                        && let Err(error) = apply(active, command)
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
                            },
                        );
                    }
                }

                if let Some(active) = client.as_ref() {
                    match active.recv_state(Duration::from_millis(150)) {
                        Ok(Some(state)) => {
                            publish(
                                &app,
                                &status,
                                AbletonSnapshot {
                                    connected: true,
                                    control_port: settings.ableton_control_port,
                                    feedback_port: settings.ableton_feedback_port,
                                    error: None,
                                    state: Some(state),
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

fn apply(client: &AbletonClient, command: AbletonCommand) -> anyhow::Result<()> {
    match command {
        AbletonCommand::Play => client.play(),
        AbletonCommand::Stop => client.stop(),
        AbletonCommand::Record { enabled } => client.record(enabled),
        AbletonCommand::SelectTrack { index } => client.select_track(index),
        AbletonCommand::SetVolume { value } => client.set_volume(value),
        AbletonCommand::AdjustVolume { delta } => client.adjust_volume(delta),
        AbletonCommand::SetPan { value } => client.set_pan(value),
        AbletonCommand::AdjustPan { delta } => client.adjust_pan(delta),
        AbletonCommand::SetMute { value } => client.set_mute(value),
        AbletonCommand::SetSolo { value } => client.set_solo(value),
        AbletonCommand::SetSend { index, value } => client.set_send(index, value),
        AbletonCommand::AdjustSend { index, delta } => client.adjust_send(index, delta),
        AbletonCommand::SetDeviceParameter {
            device,
            parameter,
            value,
        } => client.set_device_parameter(device, parameter, value),
        AbletonCommand::AdjustDeviceParameter {
            device,
            parameter,
            delta,
        } => client.adjust_device_parameter(device, parameter, delta),
        AbletonCommand::SetDeviceOn { device, enabled } => client.set_device_on(device, enabled),
        AbletonCommand::LaunchClip { track, slot } => client.launch_clip(track, slot),
        AbletonCommand::LaunchScene { scene } => client.launch_scene(scene),
        AbletonCommand::SetTempo { bpm } => client.set_tempo(bpm),
        AbletonCommand::Refresh => client.refresh(),
    }
}
