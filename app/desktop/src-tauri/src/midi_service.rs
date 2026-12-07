use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use midir::{MidiOutput, MidiOutputConnection};
use mk3_ableton::AbletonState;
use mk3_config::Profile;
use mk3_hardware::{DeviceEvent, Mk3Hid, Mk3Lock};
use mk3_midi::{
    ControlTracker, MappingEngine, MidiMessage, pressure_to_velocity, validate_profile,
};
use mk3_protocol::{ControllerConfig, blank_button_leds, set_named_button_led};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::ableton_service::AbletonSnapshot;
use crate::config::AppSettings;

#[derive(Debug, Clone, Serialize)]
pub struct MidiStatus {
    pub running: bool,
    pub hardware_connected: bool,
    pub profile: String,
    pub output_port: Option<String>,
    pub messages: u64,
    pub error: Option<String>,
    pub keyboard_mode: bool,
    pub scale_active: bool,
    pub scale_label: Option<String>,
    pub scale_reason: Option<String>,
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
            keyboard_mode: false,
            scale_active: false,
            scale_label: None,
            scale_reason: None,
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
        ableton_status: Arc<Mutex<AbletonSnapshot>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let port = settings.midi_output_port.clone();
        let scale_pads = settings.scale_pads;

        let handle = thread::Builder::new()
            .name("openmachina-midi".to_string())
            .spawn(move || {
                let mut last_error = None;
                while !thread_stop.load(Ordering::Relaxed) {
                    match run_bridge(
                        &app,
                        &status,
                        &profile,
                        &port,
                        scale_pads,
                        &ableton_status,
                        &thread_stop,
                    ) {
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
    scale_pads: bool,
    ableton_status: &Arc<Mutex<AbletonSnapshot>>,
    stop: &Arc<AtomicBool>,
) -> Result<()> {
    let _lock = Mk3Lock::acquire()?;
    let config = ControllerConfig::load_embedded().context("failed to load MK3 config")?;
    validate_profile(profile, &config)?;
    let hid = Mk3Hid::open()?;
    let reader = hid.spawn_reader(config.clone(), stop.clone())?;
    let (mut output, output_name) = connect_output(port)?;
    let mut tracker = ControlTracker::new();
    let mut engine = MappingEngine::new(profile.clone());
    let mut messages = 0u64;
    let mut last_publish = Instant::now() - Duration::from_secs(1);
    let mut last_error = None;
    let mut keyboard_mode = false;
    let mut pad_notes: [Option<u8>; 16] = [None; 16];
    let _ = set_keyboard_led(&hid, &config, false);

    publish(
        app,
        status,
        status_snapshot(
            profile,
            &output_name,
            messages,
            None,
            keyboard_mode,
            scale_pads,
            ableton_status,
        ),
    );

    while !stop.load(Ordering::Relaxed) {
        match reader.events.recv_timeout(Duration::from_millis(500)) {
            Ok(DeviceEvent::Connected) => {}
            Ok(DeviceEvent::Controls(frame)) => {
                for event in tracker.update_controls(&frame) {
                    if scale_pads
                        && let mk3_midi::InputEvent::Button { name, pressed } = &event
                        && name == "keyboard"
                    {
                        if *pressed {
                            keyboard_mode = !keyboard_mode;
                            if !keyboard_mode {
                                release_pad_notes(&mut output, &mut pad_notes);
                            }
                            if let Err(error) = set_keyboard_led(&hid, &config, keyboard_mode) {
                                last_error = Some(format!("LED update failed: {error:#}"));
                            }
                            last_publish = Instant::now() - Duration::from_secs(1);
                        }
                        continue;
                    }
                    for message in engine.handle(&event) {
                        send(&mut output, message)?;
                        messages += 1;
                    }
                }
            }
            Ok(DeviceEvent::Pads(report)) => {
                for event in tracker.update_pads(&report) {
                    if let mk3_midi::InputEvent::Pad {
                        pad,
                        pressure,
                        pressed,
                    } = &event
                    {
                        let index = *pad as usize;
                        if index < pad_notes.len() {
                            if keyboard_mode
                                && scale_pads
                                && let Ok(scale) = current_keyboard_scale(ableton_status)
                            {
                                if *pressed {
                                    if pad_notes[index].is_none() {
                                        let note = scale_note_for_pad(*pad, &scale);
                                        pad_notes[index] = Some(note);
                                        send(
                                            &mut output,
                                            MidiMessage::note_on(
                                                1,
                                                note,
                                                pressure_to_velocity(*pressure),
                                            ),
                                        )?;
                                        messages += 1;
                                    }
                                } else if let Some(note) = pad_notes[index].take() {
                                    send(&mut output, MidiMessage::note_off(1, note))?;
                                    messages += 1;
                                }
                                continue;
                            }
                            if !*pressed && let Some(note) = pad_notes[index].take() {
                                send(&mut output, MidiMessage::note_off(1, note))?;
                                messages += 1;
                                continue;
                            }
                        }
                    }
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
                status_snapshot(
                    profile,
                    &output_name,
                    messages,
                    last_error.clone(),
                    keyboard_mode,
                    scale_pads,
                    ableton_status,
                ),
            );
            last_publish = Instant::now();
        }
    }

    release_pad_notes(&mut output, &mut pad_notes);
    all_notes_off(&mut output);
    let _ = set_keyboard_led(&hid, &config, false);
    Ok(())
}

fn status_snapshot(
    profile: &Profile,
    output_name: &str,
    messages: u64,
    error: Option<String>,
    keyboard_mode: bool,
    scale_pads: bool,
    ableton_status: &Arc<Mutex<AbletonSnapshot>>,
) -> MidiStatus {
    let (scale_active, scale_label, scale_reason) = if scale_pads {
        match current_keyboard_scale(ableton_status) {
            Ok(scale) => (true, Some(scale.label), None),
            Err(reason) => (false, None, Some(reason.to_string())),
        }
    } else {
        (
            false,
            None,
            Some("Scale pad mode is disabled in settings".to_string()),
        )
    };
    MidiStatus {
        running: true,
        hardware_connected: true,
        profile: profile.name.clone(),
        output_port: Some(output_name.to_string()),
        messages,
        error,
        keyboard_mode,
        scale_active,
        scale_label,
        scale_reason,
    }
}

#[derive(Debug, Clone)]
struct KeyboardScale {
    root: i32,
    intervals: Vec<i32>,
    label: String,
}

fn current_keyboard_scale(
    ableton_status: &Arc<Mutex<AbletonSnapshot>>,
) -> std::result::Result<KeyboardScale, &'static str> {
    let snapshot = ableton_status
        .lock()
        .map_err(|_| "Ableton state lock failed")?;
    let state = snapshot
        .state
        .as_ref()
        .ok_or("Ableton state is unavailable")?;
    keyboard_scale(state)
}

fn keyboard_scale(state: &AbletonState) -> std::result::Result<KeyboardScale, &'static str> {
    if !state.scale_mode {
        return Err("Live scale mode is off");
    }
    if state.scale_intervals.is_empty() {
        return Err("Live scale has no intervals");
    }
    if state.devices.iter().any(|device| device.can_have_drum_pads) {
        return Err("Drum Rack selected");
    }
    if !state.devices.iter().any(|device| device.device_type == 1) {
        return Err("No MIDI instrument selected");
    }
    Ok(KeyboardScale {
        root: state.root_note,
        intervals: state.scale_intervals.clone(),
        label: format!("{} {}", note_name(state.root_note), state.scale_name),
    })
}

fn note_name(root: i32) -> &'static str {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    NAMES[root.rem_euclid(12) as usize]
}

fn scale_note_for_pad(pad: u8, scale: &KeyboardScale) -> u8 {
    let degree = pad as usize % scale.intervals.len();
    let octave = pad as usize / scale.intervals.len();
    let note = 60 + scale.root + (octave as i32 * 12) + scale.intervals[degree];
    note.clamp(0, 127) as u8
}

fn release_pad_notes(output: &mut MidiOutputConnection, notes: &mut [Option<u8>; 16]) {
    for note in notes.iter_mut().filter_map(Option::take) {
        let _ = output.send(&MidiMessage::note_off(1, note).bytes);
    }
}

fn set_keyboard_led(hid: &Mk3Hid, config: &ControllerConfig, active: bool) -> Result<()> {
    let mut buttons = blank_button_leds();
    set_named_button_led(
        &mut buttons,
        config,
        "keyboard",
        if active { 63 } else { 0 },
    )?;
    hid.set_button_leds(&buttons)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use mk3_ableton::DeviceState;

    fn device(device_type: i32, drum_pads: bool) -> DeviceState {
        DeviceState {
            name: "Test".to_string(),
            class_name: "Test".to_string(),
            device_type,
            can_have_drum_pads: drum_pads,
            parameters: Vec::new(),
        }
    }

    fn state(scale_mode: bool, devices: Vec<DeviceState>) -> AbletonState {
        AbletonState {
            scale_mode,
            scale_name: "Major".to_string(),
            root_note: 0,
            scale_intervals: vec![0, 2, 4, 5, 7, 9, 11],
            devices,
            ..AbletonState::default()
        }
    }

    #[test]
    fn maps_pads_through_the_scale() {
        let scale = keyboard_scale(&state(true, vec![device(1, false)])).unwrap();
        assert_eq!(scale.label, "C Major");
        assert_eq!(scale_note_for_pad(0, &scale), 60);
        assert_eq!(scale_note_for_pad(7, &scale), 72);
        assert_eq!(scale_note_for_pad(15, &scale), 86);
    }

    #[test]
    fn drum_racks_are_excluded() {
        assert!(keyboard_scale(&state(true, vec![device(1, true)])).is_err());
    }

    #[test]
    fn scale_mode_off_is_excluded() {
        assert!(keyboard_scale(&state(false, vec![device(1, false)])).is_err());
    }
}
