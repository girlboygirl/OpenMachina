//! OSC/UDP client for the OpenMachina Ableton Remote Script.

pub mod osc;

use std::net::UdpSocket;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub use osc::{OscArg, OscMessage, OscValue};

pub const DEFAULT_CONTROL_PORT: u16 = 57131;
pub const DEFAULT_FEEDBACK_PORT: u16 = 57132;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AbletonState {
    #[serde(default)]
    pub tempo: f64,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub recording: bool,
    #[serde(default)]
    pub metronome: bool,
    #[serde(default)]
    pub current_time: f64,
    #[serde(default)]
    pub selected_track: i32,
    #[serde(default)]
    pub selected_scene: i32,
    #[serde(default)]
    pub scale_mode: bool,
    #[serde(default)]
    pub scale_name: String,
    #[serde(default)]
    pub root_note: i32,
    #[serde(default)]
    pub scale_intervals: Vec<i32>,
    #[serde(default)]
    pub tracks: Vec<TrackState>,
    #[serde(default)]
    pub devices: Vec<DeviceState>,
}

impl AbletonState {
    pub fn selected_track(&self) -> Option<&TrackState> {
        let index = usize::try_from(self.selected_track).ok()?;
        self.tracks.get(index)
    }

    /// Merge interleaved left/right meter values into the track list.
    /// Returns whether anything changed.
    pub fn apply_meters(&mut self, values: &[f32]) -> bool {
        let mut changed = false;
        for (index, track) in self.tracks.iter_mut().enumerate() {
            let Some(left) = values.get(index * 2).copied() else {
                break;
            };
            let Some(right) = values.get(index * 2 + 1).copied() else {
                break;
            };
            let left = left.clamp(0.0, 1.0) as f64;
            let right = right.clamp(0.0, 1.0) as f64;
            if (track.output_meter_left - left).abs() > f64::EPSILON
                || (track.output_meter_right - right).abs() > f64::EPSILON
            {
                changed = true;
            }
            track.output_meter_left = left;
            track.output_meter_right = right;
            track.output_meter_level = left.max(right);
        }
        changed
    }
}

#[derive(Debug, Clone)]
pub enum AbletonPacket {
    State(AbletonState),
    Meters(Vec<f32>),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct TrackState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub volume: f64,
    #[serde(default)]
    pub pan: f64,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub sends: Vec<f64>,
    #[serde(default)]
    pub clips: Vec<ClipState>,
    #[serde(default)]
    pub output_meter_level: f64,
    #[serde(default)]
    pub output_meter_left: f64,
    #[serde(default)]
    pub output_meter_right: f64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ClipState {
    #[serde(default)]
    pub has_clip: bool,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default)]
    pub is_recording: bool,
    #[serde(default)]
    pub is_triggered: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct DeviceState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub device_type: i32,
    #[serde(default)]
    pub can_have_drum_pads: bool,
    #[serde(default)]
    pub parameters: Vec<ParameterState>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ParameterState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: f64,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
}

/// Commands understood by the OpenMachina Remote Script.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    AdjustTrackVolume {
        track: usize,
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

pub struct AbletonClient {
    control: UdpSocket,
    feedback: UdpSocket,
    buffer: Mutex<Vec<u8>>,
}

impl AbletonClient {
    pub fn new(control_port: u16, feedback_port: u16) -> Result<Self> {
        let control =
            UdpSocket::bind(("127.0.0.1", 0)).context("failed to bind Ableton control socket")?;
        control
            .connect(("127.0.0.1", control_port))
            .with_context(|| format!("failed to connect to Ableton control port {control_port}"))?;

        let feedback = UdpSocket::bind(("127.0.0.1", feedback_port))
            .with_context(|| format!("failed to bind Ableton feedback port {feedback_port}"))?;
        feedback
            .set_nonblocking(false)
            .context("failed to configure feedback socket")?;

        Ok(Self {
            control,
            feedback,
            buffer: Mutex::new(vec![0u8; 65_536]),
        })
    }

    pub fn send(&self, address: &str, args: &[OscArg]) -> Result<()> {
        let packet = osc::encode(address, args);
        self.control
            .send(&packet)
            .with_context(|| format!("failed to send {address}"))?;
        Ok(())
    }

    pub fn play(&self) -> Result<()> {
        self.send("/live/transport/play", &[])
    }

    pub fn stop(&self) -> Result<()> {
        self.send("/live/transport/stop", &[])
    }

    pub fn record(&self, enabled: Option<bool>) -> Result<()> {
        match enabled {
            Some(enabled) => {
                self.send("/live/transport/record", &[OscArg::Int(i32::from(enabled))])
            }
            None => self.send("/live/transport/record", &[]),
        }
    }

    pub fn set_tempo(&self, bpm: f64) -> Result<()> {
        self.send("/live/tempo", &[OscArg::Float(bpm as f32)])
    }

    pub fn select_track(&self, index: usize) -> Result<()> {
        self.send("/live/track/select", &[OscArg::Int(index as i32)])
    }

    pub fn set_volume(&self, value: f64) -> Result<()> {
        self.send(
            "/live/track/volume",
            &[OscArg::Float(value.clamp(0.0, 1.0) as f32)],
        )
    }

    pub fn adjust_volume(&self, delta: f64) -> Result<()> {
        self.send(
            "/live/track/volume/relative",
            &[OscArg::Float(delta as f32)],
        )
    }

    pub fn adjust_track_volume(&self, track: usize, delta: f64) -> Result<()> {
        self.send(
            "/live/track/volume/relative_at",
            &[OscArg::Int(track as i32), OscArg::Float(delta as f32)],
        )
    }

    pub fn set_pan(&self, value: f64) -> Result<()> {
        self.send(
            "/live/track/pan",
            &[OscArg::Float(value.clamp(-1.0, 1.0) as f32)],
        )
    }

    pub fn adjust_pan(&self, delta: f64) -> Result<()> {
        self.send("/live/track/pan/relative", &[OscArg::Float(delta as f32)])
    }

    pub fn set_mute(&self, muted: bool) -> Result<()> {
        self.send("/live/track/mute", &[OscArg::Int(i32::from(muted))])
    }

    pub fn set_solo(&self, solo: bool) -> Result<()> {
        self.send("/live/track/solo", &[OscArg::Int(i32::from(solo))])
    }

    pub fn set_send(&self, index: usize, value: f64) -> Result<()> {
        self.send(
            "/live/track/send",
            &[
                OscArg::Int(index as i32),
                OscArg::Float(value.clamp(0.0, 1.0) as f32),
            ],
        )
    }

    pub fn adjust_send(&self, index: usize, delta: f64) -> Result<()> {
        self.send(
            "/live/track/send/relative",
            &[OscArg::Int(index as i32), OscArg::Float(delta as f32)],
        )
    }

    pub fn set_device_parameter(&self, device: usize, parameter: usize, value: f64) -> Result<()> {
        self.send(
            "/live/device/param",
            &[
                OscArg::Int(device as i32),
                OscArg::Int(parameter as i32),
                OscArg::Float(value.clamp(0.0, 1.0) as f32),
            ],
        )
    }

    pub fn adjust_device_parameter(
        &self,
        device: usize,
        parameter: usize,
        delta: f64,
    ) -> Result<()> {
        self.send(
            "/live/device/param/relative",
            &[
                OscArg::Int(device as i32),
                OscArg::Int(parameter as i32),
                OscArg::Float(delta as f32),
            ],
        )
    }

    pub fn set_device_on(&self, device: usize, enabled: bool) -> Result<()> {
        self.send(
            "/live/device/on",
            &[OscArg::Int(device as i32), OscArg::Int(i32::from(enabled))],
        )
    }

    pub fn launch_clip(&self, track: usize, slot: usize) -> Result<()> {
        self.send(
            "/live/clip/launch",
            &[OscArg::Int(track as i32), OscArg::Int(slot as i32)],
        )
    }

    pub fn launch_scene(&self, scene: usize) -> Result<()> {
        self.send("/live/scene/launch", &[OscArg::Int(scene as i32)])
    }

    pub fn refresh(&self) -> Result<()> {
        self.send("/live/refresh", &[])
    }

    /// Apply a serializable command from a host or the live-surface engine.
    pub fn apply(&self, command: &AbletonCommand) -> Result<()> {
        match command {
            AbletonCommand::Play => self.play(),
            AbletonCommand::Stop => self.stop(),
            AbletonCommand::Record { enabled } => self.record(*enabled),
            AbletonCommand::SelectTrack { index } => self.select_track(*index),
            AbletonCommand::SetVolume { value } => self.set_volume(*value),
            AbletonCommand::AdjustVolume { delta } => self.adjust_volume(*delta),
            AbletonCommand::AdjustTrackVolume { track, delta } => {
                self.adjust_track_volume(*track, *delta)
            }
            AbletonCommand::SetPan { value } => self.set_pan(*value),
            AbletonCommand::AdjustPan { delta } => self.adjust_pan(*delta),
            AbletonCommand::SetMute { value } => self.set_mute(*value),
            AbletonCommand::SetSolo { value } => self.set_solo(*value),
            AbletonCommand::SetSend { index, value } => self.set_send(*index, *value),
            AbletonCommand::AdjustSend { index, delta } => self.adjust_send(*index, *delta),
            AbletonCommand::SetDeviceParameter {
                device,
                parameter,
                value,
            } => self.set_device_parameter(*device, *parameter, *value),
            AbletonCommand::AdjustDeviceParameter {
                device,
                parameter,
                delta,
            } => self.adjust_device_parameter(*device, *parameter, *delta),
            AbletonCommand::SetDeviceOn { device, enabled } => {
                self.set_device_on(*device, *enabled)
            }
            AbletonCommand::LaunchClip { track, slot } => self.launch_clip(*track, *slot),
            AbletonCommand::LaunchScene { scene } => self.launch_scene(*scene),
            AbletonCommand::SetTempo { bpm } => self.set_tempo(*bpm),
            AbletonCommand::Refresh => self.refresh(),
        }
    }

    /// Wait for the next packet from the Remote Script.
    pub fn recv_packet(&self, timeout: Duration) -> Result<Option<AbletonPacket>> {
        self.feedback
            .set_read_timeout(Some(timeout))
            .context("failed to set feedback timeout")?;
        let mut buffer = self
            .buffer
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match self.feedback.recv_from(buffer.as_mut_slice()) {
            Ok((length, _)) => parse_packet(&buffer[..length]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error).context("failed to receive Ableton packet"),
        }
    }

    /// Wait for the next `/live/state` message and decode its JSON payload.
    pub fn recv_state(&self, timeout: Duration) -> Result<Option<AbletonState>> {
        let started = Instant::now();
        loop {
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Ok(None);
            }
            match self.recv_packet(remaining)? {
                Some(AbletonPacket::State(state)) => return Ok(Some(state)),
                Some(AbletonPacket::Meters(_)) => {}
                None => return Ok(None),
            }
        }
    }

    /// Non-blocking packet poll.
    pub fn try_recv_packet(&self) -> Result<Option<AbletonPacket>> {
        self.feedback
            .set_nonblocking(true)
            .context("failed to set feedback socket non-blocking")?;
        let mut buffer = self
            .buffer
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match self.feedback.recv_from(buffer.as_mut_slice()) {
            Ok((length, _)) => parse_packet(&buffer[..length]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error).context("failed to poll Ableton packet"),
        }
    }

    /// Non-blocking state poll.
    pub fn try_recv_state(&self) -> Result<Option<AbletonState>> {
        match self.try_recv_packet()? {
            Some(AbletonPacket::State(state)) => Ok(Some(state)),
            Some(AbletonPacket::Meters(_)) | None => Ok(None),
        }
    }
}

fn parse_packet(packet: &[u8]) -> Result<Option<AbletonPacket>> {
    let Some(message) = osc::parse(packet) else {
        return Ok(None);
    };
    match message.address.as_str() {
        "/live/state" => {
            let Some(json) = message.first_string() else {
                bail!("Ableton state message did not contain a JSON string");
            };
            let state = serde_json::from_str(json).context("failed to parse Ableton state JSON")?;
            Ok(Some(AbletonPacket::State(state)))
        }
        "/live/meters" => {
            let mut values = Vec::with_capacity(message.values.len());
            for value in message.values {
                if let OscValue::Float(value) = value
                    && value.is_finite()
                {
                    values.push(value.clamp(0.0, 1.0));
                }
            }
            if values.is_empty() {
                Ok(None)
            } else {
                values.truncate(64);
                Ok(Some(AbletonPacket::Meters(values)))
            }
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_state_json() {
        let json = r#"{
            "tempo": 120.0,
            "playing": true,
            "recording": false,
            "metronome": false,
            "current_time": 12.5,
            "selected_track": 1,
            "tracks": [
                {"name": "One", "volume": 0.5, "pan": -0.2, "mute": false, "solo": false, "sends": [0.1], "clips": []},
                {"name": "Two", "volume": 0.8, "pan": 0.1, "mute": true, "solo": false, "sends": [], "clips": [{"has_clip": true, "is_playing": false, "is_recording": false, "is_triggered": false}]}
            ],
            "devices": [{"name": "Operator", "parameters": [{"name": "Volume", "value": 0.7, "min": 0.0, "max": 1.0}]}]
        }"#;
        let state: AbletonState = serde_json::from_str(json).unwrap();
        assert_eq!(state.selected_track().unwrap().name, "Two");
        assert_eq!(state.devices[0].parameters[0].name, "Volume");
    }

    #[test]
    fn state_packet_round_trip() {
        let json = r#"{"tempo": 100.0, "tracks": [], "devices": []}"#;
        let packet = osc::encode("/live/state", &[OscArg::Str(json.to_string())]);
        let Some(AbletonPacket::State(state)) = parse_packet(&packet).unwrap() else {
            panic!("expected state packet");
        };
        assert_eq!(state.tempo, 100.0);
    }

    #[test]
    fn meter_packet_round_trip() {
        let packet = osc::encode(
            "/live/meters",
            &[
                OscArg::Float(0.1),
                OscArg::Float(0.2),
                OscArg::Float(0.3),
                OscArg::Float(0.4),
            ],
        );
        let Some(AbletonPacket::Meters(values)) = parse_packet(&packet).unwrap() else {
            panic!("expected meter packet");
        };
        assert_eq!(values, vec![0.1, 0.2, 0.3, 0.4]);
    }
}
