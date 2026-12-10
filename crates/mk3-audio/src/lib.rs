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
pub const DEFAULT_SPECTRUM_BANDS: usize = 12;
pub const MIN_SPECTRUM_BANDS: usize = 12;
pub const MAX_SPECTRUM_BANDS: usize = 256;

/// Spectrum bands are even counts from 12 to 256 so the tap and the listener
/// always agree on a band plan.
pub fn valid_spectrum_bands(bands: usize) -> bool {
    (MIN_SPECTRUM_BANDS..=MAX_SPECTRUM_BANDS).contains(&bands) && bands % 2 == 0
}

pub fn normalize_spectrum_bands(bands: usize) -> usize {
    (bands.clamp(MIN_SPECTRUM_BANDS, MAX_SPECTRUM_BANDS) & !1).max(MIN_SPECTRUM_BANDS)
}

/// UDP port the tap listens on for `/mk3/tap/bands` control messages.
pub const TAP_CONTROL_PORT: u16 = 57133;

pub fn encode_tap_bands(bands: usize) -> Vec<u8> {
    mk3_osc::encode(
        "/mk3/tap/bands",
        &[mk3_osc::OscArg::Int(normalize_spectrum_bands(bands) as i32)],
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct AudioLevels {
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Loudness {
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub integrated_lufs: f32,
    pub range_lu: f32,
    pub sample_peak_dbfs: f32,
    pub true_peak_dbtp: f32,
}

impl Default for Loudness {
    fn default() -> Self {
        Self {
            momentary_lufs: -120.0,
            short_term_lufs: -120.0,
            integrated_lufs: -120.0,
            range_lu: 0.0,
            sample_peak_dbfs: -120.0,
            true_peak_dbtp: -120.0,
        }
    }
}

impl Loudness {
    pub fn apply(&mut self, message: &osc::OscMessage) -> bool {
        let Some(value) = message.floats.first().copied() else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        match message.address.as_str() {
            "/mk3/audio/lufsM" => self.momentary_lufs = value.clamp(-200.0, 20.0),
            "/mk3/audio/lufsS" => self.short_term_lufs = value.clamp(-200.0, 20.0),
            "/mk3/audio/lufsI" => self.integrated_lufs = value.clamp(-200.0, 20.0),
            "/mk3/audio/lra" => self.range_lu = value.clamp(0.0, 100.0),
            "/mk3/audio/peakDb" => self.sample_peak_dbfs = value.clamp(-200.0, 20.0),
            "/mk3/audio/truePeakDb" => self.true_peak_dbtp = value.clamp(-200.0, 20.0),
            _ => return false,
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spectrum {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Default for Spectrum {
    fn default() -> Self {
        Self::new(DEFAULT_SPECTRUM_BANDS)
    }
}

impl Spectrum {
    pub fn new(bands: usize) -> Self {
        let bands = normalize_spectrum_bands(bands);
        Self {
            left: vec![0.0; bands],
            right: vec![0.0; bands],
        }
    }

    pub fn bands(&self) -> usize {
        self.left.len()
    }

    pub fn resize(&mut self, bands: usize) {
        let bands = normalize_spectrum_bands(bands);
        self.left.resize(bands, 0.0);
        self.right.resize(bands, 0.0);
    }

    pub fn apply(&mut self, message: &osc::OscMessage) -> bool {
        let Some(value) = message.floats.first().copied() else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let Some(index) = message
            .address
            .strip_prefix("/mk3/audio/spec")
            .and_then(|rest| rest.get(1..))
            .and_then(|index| index.parse::<usize>().ok())
            .filter(|index| *index < self.bands() && *index < self.right.len())
        else {
            return false;
        };
        let value = value.clamp(0.0, 1.0);
        if message.address.starts_with("/mk3/audio/specL") {
            self.left[index] = value;
        } else if message.address.starts_with("/mk3/audio/specR") {
            self.right[index] = value;
        } else {
            return false;
        }
        true
    }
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
    pub loudness: Loudness,
    pub spectrum: Spectrum,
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
            momentary_lufs: self.loudness.momentary_lufs,
            short_term_lufs: self.loudness.short_term_lufs,
            integrated_lufs: self.loudness.integrated_lufs,
            range_lu: self.loudness.range_lu,
            sample_peak_dbfs: self.loudness.sample_peak_dbfs,
            true_peak_dbtp: self.loudness.true_peak_dbtp,
            spectrum_l: self.spectrum.left.clone(),
            spectrum_r: self.spectrum.right.clone(),
            spectrum_bands: self.spectrum.bands(),
            messages_per_second: 0.0,
            poll_micros: 0.0,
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
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub integrated_lufs: f32,
    pub range_lu: f32,
    pub sample_peak_dbfs: f32,
    pub true_peak_dbtp: f32,
    pub spectrum_l: Vec<f32>,
    pub spectrum_r: Vec<f32>,
    /// Temporary performance readouts for the band-count experiment.
    pub spectrum_bands: usize,
    pub messages_per_second: f32,
    pub poll_micros: f32,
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
    pub fn starting(port: u16, bands: usize) -> Self {
        Self {
            tap: AudioSnapshot::disconnected(
                port,
                Some("Starting audio tap listener".to_string()),
                bands,
            ),
            system: SystemSnapshot::disconnected(Some("Starting Windows system meter".to_string())),
        }
    }
}

impl AudioSnapshot {
    pub fn listening(port: u16, bands: usize) -> Self {
        let bands = normalize_spectrum_bands(bands);
        Self {
            listening: true,
            port,
            stale: true,
            packets: 0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            momentary_lufs: -120.0,
            short_term_lufs: -120.0,
            integrated_lufs: -120.0,
            range_lu: 0.0,
            sample_peak_dbfs: -120.0,
            true_peak_dbtp: -120.0,
            spectrum_l: vec![0.0; bands],
            spectrum_r: vec![0.0; bands],
            spectrum_bands: bands,
            messages_per_second: 0.0,
            poll_micros: 0.0,
            error: None,
        }
    }

    pub fn disconnected(port: u16, error: Option<String>, bands: usize) -> Self {
        let bands = normalize_spectrum_bands(bands);
        Self {
            listening: false,
            port,
            stale: true,
            packets: 0,
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            momentary_lufs: -120.0,
            short_term_lufs: -120.0,
            integrated_lufs: -120.0,
            range_lu: 0.0,
            sample_peak_dbfs: -120.0,
            true_peak_dbtp: -120.0,
            spectrum_l: vec![0.0; bands],
            spectrum_r: vec![0.0; bands],
            spectrum_bands: bands,
            messages_per_second: 0.0,
            poll_micros: 0.0,
            error,
        }
    }
}

pub struct AudioTap {
    socket: UdpSocket,
    levels: AudioLevels,
    loudness: Loudness,
    spectrum: Spectrum,
    last_packet: Option<Instant>,
    packets: u64,
    buffer: [u8; 2048],
}

impl AudioTap {
    pub fn bind(port: u16, bands: usize) -> Result<Self> {
        let socket = UdpSocket::bind(("127.0.0.1", port))
            .with_context(|| format!("failed to bind audio tap UDP port {port}"))?;
        socket
            .set_nonblocking(true)
            .context("failed to set audio tap socket non-blocking")?;
        Ok(Self {
            socket,
            levels: AudioLevels::default(),
            loudness: Loudness::default(),
            spectrum: Spectrum::new(bands),
            last_packet: None,
            packets: 0,
            buffer: [0u8; 2048],
        })
    }

    /// Apply a new band count without rebinding the socket. The listener
    /// ignores indices past the new count until the tap is rebuilt for it.
    pub fn set_bands(&mut self, bands: usize) {
        self.spectrum.resize(bands);
    }

    pub fn bands(&self) -> usize {
        self.spectrum.bands()
    }

    pub fn poll(&mut self) -> AudioUpdate {
        let mut received = false;
        let mut error = None;
        loop {
            match self.socket.recv_from(&mut self.buffer) {
                Ok((length, _)) => {
                    if let Some(message) = osc::parse(&self.buffer[..length]) {
                        received |= self.apply_osc(&message);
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
            loudness: self.loudness,
            spectrum: self.spectrum.clone(),
            stale,
            packets: self.packets,
            received,
            error,
        }
    }

    fn apply_osc(&mut self, message: &osc::OscMessage) -> bool {
        let accepted = self.levels.apply(message)
            | self.loudness.apply(message)
            | self.spectrum.apply(message);
        if accepted {
            self.last_packet = Some(Instant::now());
            self.packets += 1;
        }
        accepted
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
    fn applies_loudness_values() {
        let mut loudness = Loudness::default();
        assert!(loudness.apply(&osc::OscMessage {
            address: "/mk3/audio/lufsM".to_string(),
            floats: vec![-14.2],
        }));
        assert!((loudness.momentary_lufs + 14.2).abs() < 0.001);
        assert!(loudness.apply(&osc::OscMessage {
            address: "/mk3/audio/truePeakDb".to_string(),
            floats: vec![-1.0],
        }));
        assert!((loudness.true_peak_dbtp + 1.0).abs() < 0.001);
        assert!(!loudness.apply(&osc::OscMessage {
            address: "/mk3/audio/lufsM".to_string(),
            floats: vec![f32::NAN],
        }));
    }

    #[test]
    fn applies_spectrum_bands() {
        let mut spectrum = Spectrum::default();
        assert!(spectrum.apply(&osc::OscMessage {
            address: "/mk3/audio/specL3".to_string(),
            floats: vec![0.4],
        }));
        assert!((spectrum.left[3] - 0.4).abs() < 0.001);
        assert!(spectrum.apply(&osc::OscMessage {
            address: "/mk3/audio/specR11".to_string(),
            floats: vec![0.8],
        }));
        assert!((spectrum.right[11] - 0.8).abs() < 0.001);
        assert!(!spectrum.apply(&osc::OscMessage {
            address: "/mk3/audio/specR12".to_string(),
            floats: vec![0.5],
        }));
    }

    #[test]
    fn resizing_spectrum_keeps_existing_bands() {
        let mut spectrum = Spectrum::new(12);
        spectrum.left[11] = 0.7;
        spectrum.resize(16);
        assert_eq!(spectrum.bands(), 16);
        assert!((spectrum.left[11] - 0.7).abs() < 0.001);
        assert!(spectrum.apply(&osc::OscMessage {
            address: "/mk3/audio/specL15".to_string(),
            floats: vec![0.3],
        }));
        spectrum.resize(12);
        assert_eq!(spectrum.bands(), 12);
        assert!(!spectrum.apply(&osc::OscMessage {
            address: "/mk3/audio/specL15".to_string(),
            floats: vec![0.3],
        }));
    }

    #[test]
    fn normalizes_spectrum_band_counts() {
        assert!(valid_spectrum_bands(12));
        assert!(valid_spectrum_bands(64));
        assert!(valid_spectrum_bands(256));
        assert!(!valid_spectrum_bands(11));
        assert!(!valid_spectrum_bands(13));
        assert!(!valid_spectrum_bands(258));
        assert_eq!(normalize_spectrum_bands(13), 12);
        assert_eq!(normalize_spectrum_bands(65), 64);
        assert_eq!(normalize_spectrum_bands(257), 256);
        assert_eq!(normalize_spectrum_bands(1), 12);
    }

    #[test]
    fn encodes_tap_band_control_message() {
        let packet = encode_tap_bands(13);
        let message = mk3_osc::parse(&packet).expect("parse tap control message");
        assert_eq!(message.address, "/mk3/tap/bands");
        assert_eq!(message.values, vec![mk3_osc::OscValue::Int(12)]);
    }

    #[test]
    fn tap_applies_spectrum_messages() {
        let mut tap = AudioTap::bind(0, 12).expect("bind test audio tap");
        assert!(tap.apply_osc(&osc::OscMessage {
            address: "/mk3/audio/specL3".to_string(),
            floats: vec![0.4],
        }));
        assert!((tap.spectrum.left[3] - 0.4).abs() < 0.001);
        assert_eq!(tap.packets, 1);
        assert!(!tap.apply_osc(&osc::OscMessage {
            address: "/mk3/audio/specR12".to_string(),
            floats: vec![0.5],
        }));
        assert_eq!(tap.packets, 1);
    }

    #[test]
    fn tap_resizes_bands_live() {
        let mut tap = AudioTap::bind(0, 12).expect("bind test audio tap");
        tap.set_bands(16);
        assert_eq!(tap.bands(), 16);
        assert!(tap.apply_osc(&osc::OscMessage {
            address: "/mk3/audio/specL15".to_string(),
            floats: vec![0.6],
        }));
        tap.set_bands(12);
        assert_eq!(tap.bands(), 12);
        assert!(!tap.apply_osc(&osc::OscMessage {
            address: "/mk3/audio/specL15".to_string(),
            floats: vec![0.6],
        }));
    }

    #[test]
    fn tap_polls_spectrum_packets() {
        let mut tap = AudioTap::bind(0, 12).expect("bind test audio tap");
        let port = tap.socket.local_addr().expect("tap address").port();
        let sender = UdpSocket::bind(("127.0.0.1", 0)).expect("bind test sender");

        let mut packet = Vec::new();
        packet.extend_from_slice(b"/mk3/audio/specL4\0");
        while packet.len() % 4 != 0 {
            packet.push(0);
        }
        packet.extend_from_slice(b",f\0\0");
        packet.extend_from_slice(&0.25f32.to_be_bytes());
        sender
            .send_to(&packet, ("127.0.0.1", port))
            .expect("send spectrum packet");

        let mut spectrum = 0.0;
        for _ in 0..50 {
            spectrum = tap.poll().spectrum.left[4];
            if spectrum > 0.0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!((spectrum - 0.25).abs() < 0.001);
    }

    #[test]
    fn db_floor() {
        assert_eq!(db(0.0), -120.0);
        assert!((db(0.5) - -6.0206).abs() < 0.01);
    }
}
