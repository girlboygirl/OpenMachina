use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use midir::{MidiOutput, MidiOutputConnection};
use mk3_config::Profile;
use mk3_hardware::{DeviceEvent, Mk3Hid, Mk3Lock};
use mk3_midi::{ControlTracker, MappingEngine, MidiMessage, validate_profile};
use mk3_protocol::ControllerConfig;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::config::AppSettings;

#[derive(Debug, Clone, Serialize)]
pub struct MidiStatus {
    pub running: bool,
    pub hardware_connected: bool,
    pub profile: String,
    pub output_port: Option<String>,
    pub messages: u64,
    pub error: Option<String>,
}

impl MidiStatus {
    pub fn stopped(error: Option<String>) -> Self {
        Self {
            running: false,
            hardware_connected: false,
            profile: String::new(),
            output_port: None,
            messages: 0,
            error,
        }
    }
}

pub struct MidiService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MidiService {
    pub fn idle() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        }
    }

    pub fn start(
        app: AppHandle,
        settings: &AppSettings,
        profile: Profile,
        status: Arc<Mutex<MidiStatus>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let port = settings.midi_output_port.clone();

        let handle = thread::Builder::new()
            .name("openmachina-midi".to_string())
            .spawn(move || {
                let mut last_error = None;
                while !thread_stop.load(Ordering::Relaxed) {
                    match run_bridge(&app, &status, &profile, &port, &thread_stop) {
                        Ok(()) => {
                            last_error = None;
                            break;
                        }
                        Err(error) => {
                            last_error = Some(format!("{error:#}"));
                            publish(&app, &status, MidiStatus::stopped(last_error.clone()));
                            for _ in 0..20 {
                                if thread_stop.load(Ordering::Relaxed) {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(100));
                            }
                        }
                    }
                }
                publish(&app, &status, MidiStatus::stopped(last_error));
            })
            .expect("failed to start MIDI bridge thread");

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

impl Drop for MidiService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_bridge(
    app: &AppHandle,
    status: &Arc<Mutex<MidiStatus>>,
    profile: &Profile,
    port: &str,
    stop: &Arc<AtomicBool>,
) -> Result<()> {
    let _lock = Mk3Lock::acquire()?;
    let device = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
    validate_profile(profile, &device)?;
    let hid = Mk3Hid::open()?;
    let reader = hid.spawn_reader(device, stop.clone())?;
    let (mut output, output_name) = connect_output(port)?;
    let mut tracker = ControlTracker::new();
    let mut engine = MappingEngine::new(profile.clone());
    let mut messages = 0u64;
    let mut last_publish = Instant::now() - Duration::from_secs(1);
    let mut last_error = None;

    publish(
        app,
        status,
        MidiStatus {
            running: true,
            hardware_connected: true,
            profile: profile.name.clone(),
            output_port: Some(output_name.clone()),
            messages,
            error: None,
        },
    );

    while !stop.load(Ordering::Relaxed) {
        match reader.events.recv_timeout(Duration::from_millis(500)) {
            Ok(DeviceEvent::Connected) => {}
            Ok(DeviceEvent::Controls(frame)) => {
                for event in tracker.update_controls(&frame) {
                    for message in engine.handle(&event) {
                        send(&mut output, message)?;
                        messages += 1;
                    }
                }
            }
            Ok(DeviceEvent::Pads(report)) => {
                for event in tracker.update_pads(&report) {
                    for message in engine.handle(&event) {
                        send(&mut output, message)?;
                        messages += 1;
                    }
                }
            }
            Ok(DeviceEvent::Disconnected(error)) => {
                all_notes_off(&mut output);
                return Err(anyhow!("MK3 HID disconnected: {error}"));
            }
            Ok(DeviceEvent::Error(error)) => {
                last_error = Some(format!("MK3 input decode error: {error}"));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                all_notes_off(&mut output);
                return Err(anyhow!("MK3 HID reader stopped"));
            }
        }

        if last_publish.elapsed() >= Duration::from_millis(200) {
            publish(
                app,
                status,
                MidiStatus {
                    running: true,
                    hardware_connected: true,
                    profile: profile.name.clone(),
                    output_port: Some(output_name.clone()),
                    messages,
                    error: last_error.clone(),
                },
            );
            last_publish = Instant::now();
        }
    }

    all_notes_off(&mut output);
    Ok(())
}

fn all_notes_off(output: &mut MidiOutputConnection) {
    for channel in 1..=16 {
        let _ = output.send(&MidiMessage::control_change(channel, 123, 0).bytes);
        let _ = output.send(&MidiMessage::control_change(channel, 120, 0).bytes);
    }
}

fn connect_output(name_fragment: &str) -> Result<(MidiOutputConnection, String)> {
    let output = MidiOutput::new("OpenMachina")?;
    let ports = output.ports();
    let selected = if name_fragment.trim().is_empty() {
        ports.first()
    } else {
        ports.iter().find(|port| {
            output
                .port_name(port)
                .map(|name| name.to_lowercase().contains(&name_fragment.to_lowercase()))
                .unwrap_or(false)
        })
    };
    let Some(port) = selected else {
        return Err(anyhow!("no MIDI output ports found"));
    };
    let port_name = output.port_name(port)?;
    let connection = output
        .connect(port, "OpenMachina MIDI")
        .map_err(|error| anyhow!("failed to connect to {port_name}: {error}"))?;
    Ok((connection, port_name))
}

fn send(output: &mut MidiOutputConnection, message: MidiMessage) -> Result<()> {
    output
        .send(&message.bytes)
        .map_err(|error| anyhow!("MIDI send failed: {error}"))
}

pub fn publish(app: &AppHandle, status: &Arc<Mutex<MidiStatus>>, snapshot: MidiStatus) {
    if let Ok(mut guard) = status.lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit("midi-state", &snapshot);
}
