//! Audio-tap levels, system endpoint metering and OSC listener.

mod osc;

#[cfg(windows)]
mod system;

#[cfg(windows)]
pub use system::{SystemEndpoint, SystemMeter, SystemPeak, list_endpoints};

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;

pub const STALE_AFTER: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct AudioLevels {
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
}

impl AudioLevels {
    pub fn apply(&mut self, message: &osc::OscMessage) -> bool {
        let Some(value) = message.floats.first().copied() else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(0.0, 1.0);
        match message.address.as_str() {
            "/mk3/audio/peakL" => self.peak_l = value,
            "/mk3/audio/peakR" => self.peak_r = value,
            "/mk3/audio/rmsL" => self.rms_l = value,
            "/mk3/audio/rmsR" => self.rms_r = value,
            _ => return false,
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct AudioUpdate {
    pub levels: AudioLevels,
    pub stale: bool,
    pub packets: u64,
    pub received: bool,
    pub error: Option<String>,
}

impl AudioUpdate {
    pub fn snapshot(&self, port: u16, listening: bool) -> AudioSnapshot {
        AudioSnapshot {
            listening,
            port,
            stale: self.stale,
            packets: self.packets,
            peak_l: self.levels.peak_l,
            peak_r: self.levels.peak_r,
            rms_l: self.levels.rms_l,
            rms_r: self.levels.rms_r,
            error: self.error.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioSnapshot {
    pub listening: bool,
    pub port: u16,
    pub stale: bool,
    pub packets: u64,
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    pub listening: bool,
    pub endpoint: Option<String>,
    pub peak: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub error: Option<String>,
}

impl SystemSnapshot {
    pub fn listening(endpoint: String) -> Self {
        Self {
            listening: true,
            endpoint: Some(endpoint),
            peak: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            error: None,
        }
    }

    pub fn disconnected(error: Option<String>) -> Self {
        Self {
            listening: false,
            endpoint: None,
            peak: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            error,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioState {
    pub tap: AudioSnapshot,
    pub system: SystemSnapshot,
}

impl AudioState {
    pub fn starting(port: u16) -> Self {
        Self {
            tap: AudioSnapshot::disconnected(port, Some("Starting audio tap listener".to_string())),
            system: SystemSnapshot::disconnected(Some("Starting Windows system meter".to_string())),
        }
    }
}

impl AudioSnapshot {
    pub fn listening(port: u16) -> Self {
        Self {
            listening: true,
            port,
            stale: true,
            packets: 0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            error: None,
        }
    }

    pub fn disconnected(port: u16, error: Option<String>) -> Self {
        Self {
            listening: false,
            port,
            stale: true,
            packets: 0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            error,
        }
    }
}

pub struct AudioTap {
    socket: UdpSocket,
    levels: AudioLevels,
    last_packet: Option<Instant>,
    packets: u64,
    buffer: [u8; 2048],
}

impl AudioTap {
    pub fn bind(port: u16) -> Result<Self> {
        let socket = UdpSocket::bind(("127.0.0.1", port))
            .with_context(|| format!("failed to bind audio tap UDP port {port}"))?;
        socket
            .set_nonblocking(true)
            .context("failed to set audio tap socket non-blocking")?;
        Ok(Self {
            socket,
            levels: AudioLevels::default(),
            last_packet: None,
            packets: 0,
            buffer: [0u8; 2048],
        })
    }

    pub fn poll(&mut self) -> AudioUpdate {
        let mut received = false;
        let mut error = None;
        loop {
            match self.socket.recv_from(&mut self.buffer) {
                Ok((length, _)) => {
                    if let Some(message) = osc::parse(&self.buffer[..length])
                        && self.levels.apply(&message)
                    {
                        self.last_packet = Some(Instant::now());
                        self.packets += 1;
                        received = true;
                    }
                }
                Err(cause) if cause.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(cause) => {
                    error = Some(format!("audio tap receive error: {cause}"));
                    break;
                }
            }
        }

        let stale = self
            .last_packet
            .is_none_or(|last_packet| last_packet.elapsed() > STALE_AFTER);
        AudioUpdate {
            levels: self.levels,
            stale,
            packets: self.packets,
            received,
            error,
        }
    }
}

pub fn db(value: f32) -> f32 {
    if value <= 1.0e-6 {
        -120.0
    } else {
        20.0 * value.log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_known_levels() {
        let mut levels = AudioLevels::default();
        assert!(levels.apply(&osc::OscMessage {
            address: "/mk3/audio/peakL".to_string(),
            floats: vec![0.5],
        }));
        assert_eq!(levels.peak_l, 0.5);
        assert!(!levels.apply(&osc::OscMessage {
            address: "/mk3/audio/unknown".to_string(),
            floats: vec![0.5],
        }));
    }

    #[test]
    fn clamps_invalid_levels() {
        let mut levels = AudioLevels::default();
        levels.apply(&osc::OscMessage {
            address: "/mk3/audio/rmsR".to_string(),
            floats: vec![2.0],
        });
        assert_eq!(levels.rms_r, 1.0);
        assert!(!levels.apply(&osc::OscMessage {
            address: "/mk3/audio/rmsR".to_string(),
            floats: vec![f32::NAN],
        }));
        assert_eq!(levels.rms_r, 1.0);
    }

    #[test]
    fn db_floor() {
        assert_eq!(db(0.0), -120.0);
        assert!((db(0.5) - -6.0206).abs() < 0.01);
    }
}
