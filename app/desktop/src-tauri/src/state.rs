use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use mk3_ableton::AbletonCommand;
use mk3_audio::AudioState;
use mk3_config::Profile;
use mk3_live::{LedColors, LiveConfig, LiveSnapshot};
use tauri::AppHandle;

use crate::ableton_service::{self, AbletonSnapshot};
use crate::audio_service::AudioService;
use crate::config::{self, AppPaths, AppSettings, SurfaceMode};
use crate::live_service::{self, LiveService};
use crate::midi_service::{self, MidiService, MidiStatus};

pub struct AppState {
    pub paths: AppPaths,
    pub settings: Mutex<AppSettings>,
    pub live: Mutex<LiveConfig>,
    pub profile: Mutex<Profile>,
    pub ableton_status: Arc<Mutex<AbletonSnapshot>>,
    pub ableton_tx: Mutex<Sender<AbletonCommand>>,
    pub live_status: Arc<Mutex<LiveSnapshot>>,
    pub live_service: Mutex<LiveService>,
    pub midi_status: Arc<Mutex<MidiStatus>>,
    pub midi_service: Mutex<MidiService>,
    pub audio_status: Arc<Mutex<AudioState>>,
    pub audio_bands: Arc<AtomicUsize>,
    pub audio_service: Mutex<AudioService>,
    pub led_colors: Arc<Mutex<LedColors>>,
    pub startup_warnings: Vec<String>,
}

fn recover<T>(
    path: &Path,
    label: &str,
    load: impl FnOnce() -> Result<T>,
    fallback: impl FnOnce() -> T,
    warnings: &mut Vec<String>,
) -> T {
    match load() {
        Ok(value) => value,
        Err(error) => {
            let backup = path.with_extension("bad");
            let moved = fs::rename(path, &backup).is_ok();
            let location = if moved {
                backup.display().to_string()
            } else {
                path.display().to_string()
            };
            warnings.push(format!(
                "{label} could not be loaded ({error:#}); using defaults. Bad file: {location}"
            ));
            fallback()
        }
    }
}

fn default_profile() -> Profile {
    mk3_config::embedded_default().unwrap_or_else(|_| Profile {
        name: "Default".to_string(),
        controls: Default::default(),
    })
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self> {
        let paths = AppPaths::discover()?;
        let mut startup_warnings = Vec::new();
        let settings = recover(
            &paths.settings,
            "Settings",
            || config::load_settings(&paths),
            AppSettings::default,
            &mut startup_warnings,
        );
        let live = recover(
            &paths.live,
            "Live layout",
            || config::load_live(&paths),
            LiveConfig::default,
            &mut startup_warnings,
        );
        let profile = recover(
            &paths.profile,
            "MIDI profile",
            || config::load_profile(&paths),
            default_profile,
            &mut startup_warnings,
        );
        let led_colors = Arc::new(Mutex::new(
            config::led_colors(&settings).unwrap_or_default(),
        ));
        let status = Arc::new(Mutex::new(AbletonSnapshot::disconnected(
            &settings,
            Some("Starting Ableton bridge".to_string()),
        )));
        let ableton_tx = ableton_service::start(app.clone(), settings.clone(), status.clone());
        let audio_bands = Arc::new(AtomicUsize::new(settings.spectrum_bands));
        let audio_status = Arc::new(Mutex::new(AudioState::starting(
            settings.audio_tap_port,
            settings.spectrum_bands,
        )));
        let audio_service = AudioService::start(
            app.clone(),
            &settings,
            audio_status.clone(),
            audio_bands.clone(),
        );
        let live_status = Arc::new(Mutex::new(LiveSnapshot::stopped()));
        let midi_status = Arc::new(Mutex::new(MidiStatus::stopped(Some(
            "MIDI bridge inactive".to_string(),
        ))));
        let live_service = if settings.surface_mode == SurfaceMode::Live {
            LiveService::start(
                app.clone(),
                &settings,
                live.clone(),
                ableton_tx.clone(),
                live_service::LiveInputs {
                    ableton_status: status.clone(),
                    audio_status: audio_status.clone(),
                    led_colors: led_colors.clone(),
                    live_status: live_status.clone(),
                },
                paths.live.clone(),
            )
        } else {
            LiveService::idle()
        };
        let midi_service = if settings.surface_mode == SurfaceMode::Midi {
            MidiService::start(
                app.clone(),
                &settings,
                profile.clone(),
                midi_status.clone(),
                status.clone(),
            )
        } else {
            MidiService::idle()
        };
        Ok(Self {
            paths,
            settings: Mutex::new(settings),
            live: Mutex::new(live),
            profile: Mutex::new(profile),
            ableton_status: status,
            ableton_tx: Mutex::new(ableton_tx),
            live_status,
            live_service: Mutex::new(live_service),
            midi_status,
            midi_service: Mutex::new(midi_service),
            audio_status,
            audio_bands,
            audio_service: Mutex::new(audio_service),
            led_colors,
            startup_warnings,
        })
    }

    fn settings_snapshot(&self) -> Result<AppSettings> {
        self.settings
            .lock()
            .map_err(|_| anyhow!("settings lock poisoned"))
            .map(|settings| settings.clone())
    }

    fn live_snapshot(&self) -> Result<LiveConfig> {
        self.live
            .lock()
            .map_err(|_| anyhow!("live lock poisoned"))
            .map(|live| live.clone())
    }

    fn profile_snapshot(&self) -> Result<Profile> {
        self.profile
            .lock()
            .map_err(|_| anyhow!("profile lock poisoned"))
            .map(|profile| profile.clone())
    }

    fn ableton_commands(&self) -> Result<Sender<AbletonCommand>> {
        self.ableton_tx
            .lock()
            .map_err(|_| anyhow!("Ableton channel lock poisoned"))
            .map(|commands| commands.clone())
    }

    pub fn surface_mode(&self) -> Result<SurfaceMode> {
        self.settings
            .lock()
            .map_err(|_| anyhow!("settings lock poisoned"))
            .map(|settings| settings.surface_mode)
    }

    pub fn set_surface_mode(&self, app: &AppHandle, mode: SurfaceMode) -> Result<()> {
        {
            let mut settings = self
                .settings
                .lock()
                .map_err(|_| anyhow!("settings lock poisoned"))?;
            settings.surface_mode = mode;
            config::save_json(&self.paths.settings, &*settings)?;
        }
        self.stop_services();
        match mode {
            SurfaceMode::Live => {
                self.publish_midi_stopped(app, "MIDI bridge inactive");
                self.start_live_service(app)?;
            }
            SurfaceMode::Midi => {
                self.publish_live_stopped(app, "Live surface inactive");
                self.start_midi_service(app)?;
            }
        }
        Ok(())
    }

    pub fn restart_live(&self, app: &AppHandle) -> Result<()> {
        if self.surface_mode()? != SurfaceMode::Live {
            return Ok(());
        }
        self.start_live_service(app)
    }

    pub fn update_display_font(&self, bytes: Option<Vec<u8>>) {
        if let Ok(service) = self.live_service.lock() {
            service.set_font(bytes);
        }
    }

    pub fn reconnect_hardware(&self, app: &AppHandle) -> Result<()> {
        self.stop_services();
        let reset = crate::hardware::reset_device();
        match self.surface_mode()? {
            SurfaceMode::Live => self.start_live_service(app)?,
            SurfaceMode::Midi => self.start_midi_service(app)?,
        }
        reset?;
        Ok(())
    }

    fn start_live_service(&self, app: &AppHandle) -> Result<()> {
        let settings = self.settings_snapshot()?;
        let live = self.live_snapshot()?;
        let commands = self.ableton_commands()?;
        let mut service = self
            .live_service
            .lock()
            .map_err(|_| anyhow!("live service lock poisoned"))?;
        service.stop();
        *service = LiveService::start(
            app.clone(),
            &settings,
            live,
            commands,
            live_service::LiveInputs {
                ableton_status: self.ableton_status.clone(),
                audio_status: self.audio_status.clone(),
                led_colors: self.led_colors.clone(),
                live_status: self.live_status.clone(),
            },
            self.paths.live.clone(),
        );
        let snapshot = self
            .live_status
            .lock()
            .map_err(|_| anyhow!("live status lock poisoned"))?
            .clone();
        live_service::publish(app, &self.live_status, snapshot);
        Ok(())
    }

    pub fn restart_midi(&self, app: &AppHandle) -> Result<()> {
        if self.surface_mode()? != SurfaceMode::Midi {
            return Ok(());
        }
        self.start_midi_service(app)
    }

    fn start_midi_service(&self, app: &AppHandle) -> Result<()> {
        let settings = self.settings_snapshot()?;
        let profile = self.profile_snapshot()?;
        let mut service = self
            .midi_service
            .lock()
            .map_err(|_| anyhow!("MIDI service lock poisoned"))?;
        service.stop();
        *service = MidiService::start(
            app.clone(),
            &settings,
            profile,
            self.midi_status.clone(),
            self.ableton_status.clone(),
        );
        let snapshot = self
            .midi_status
            .lock()
            .map_err(|_| anyhow!("MIDI status lock poisoned"))?
            .clone();
        midi_service::publish(app, &self.midi_status, snapshot);
        Ok(())
    }

    pub fn restart_audio(&self, app: &AppHandle) -> Result<()> {
        let settings = self.settings_snapshot()?;
        let mut service = self
            .audio_service
            .lock()
            .map_err(|_| anyhow!("audio service lock poisoned"))?;
        service.stop();
        *service = AudioService::start(
            app.clone(),
            &settings,
            self.audio_status.clone(),
            self.audio_bands.clone(),
        );
        Ok(())
    }

    pub fn stop_live(&self, app: &AppHandle) -> Result<()> {
        let mut service = self
            .live_service
            .lock()
            .map_err(|_| anyhow!("live service lock poisoned"))?;
        service.stop();
        self.publish_live_stopped(app, "Live surface stopped");
        Ok(())
    }

    pub fn stop_midi(&self, app: &AppHandle) -> Result<()> {
        let mut service = self
            .midi_service
            .lock()
            .map_err(|_| anyhow!("MIDI service lock poisoned"))?;
        service.stop();
        self.publish_midi_stopped(app, "MIDI bridge stopped");
        Ok(())
    }

    fn publish_live_stopped(&self, app: &AppHandle, reason: &str) {
        let mut snapshot = LiveSnapshot::stopped();
        snapshot.error = Some(reason.to_string());
        live_service::publish(app, &self.live_status, snapshot);
    }

    fn publish_midi_stopped(&self, app: &AppHandle, reason: &str) {
        midi_service::publish(
            app,
            &self.midi_status,
            MidiStatus::stopped(Some(reason.to_string())),
        );
    }

    fn stop_services(&self) {
        if let Ok(mut service) = self.live_service.lock() {
            service.stop();
        }
        if let Ok(mut service) = self.midi_service.lock() {
            service.stop();
        }
    }

    pub fn shutdown(&self) {
        self.stop_services();
        if let Ok(mut service) = self.audio_service.lock() {
            service.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recover_moves_bad_file_and_uses_fallback() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "openmachina-recover-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, b"{bad").unwrap();

        let mut warnings = Vec::new();
        let loader = || -> Result<u32> { Err(anyhow!("bad json")) };
        let value = recover(&path, "Test", loader, || 7, &mut warnings);

        assert_eq!(value, 7);
        assert_eq!(warnings.len(), 1);
        assert!(!path.exists());
        assert!(path.with_extension("bad").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
