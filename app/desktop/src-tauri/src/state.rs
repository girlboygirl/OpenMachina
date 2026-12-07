use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use mk3_ableton::AbletonCommand;
use mk3_audio::AudioSnapshot;
use mk3_config::Profile;
use mk3_live::{LiveConfig, LiveSnapshot};
use tauri::AppHandle;

use crate::ableton_service::{self, AbletonSnapshot};
use crate::audio_service::AudioService;
use crate::config::{self, AppPaths, AppSettings};
use crate::live_service::{self, LiveService};

pub struct AppState {
    pub paths: AppPaths,
    pub settings: Mutex<AppSettings>,
    pub live: Mutex<LiveConfig>,
    pub profile: Mutex<Profile>,
    pub ableton_status: Arc<Mutex<AbletonSnapshot>>,
    pub ableton_tx: Mutex<Sender<AbletonCommand>>,
    pub live_status: Arc<Mutex<LiveSnapshot>>,
    pub live_service: Mutex<LiveService>,
    pub audio_status: Arc<Mutex<AudioSnapshot>>,
    pub audio_service: Mutex<AudioService>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self> {
        let paths = AppPaths::discover()?;
        let settings = config::load_settings(&paths)?;
        let live = config::load_live(&paths)?;
        let profile = config::load_profile(&paths)?;
        let status = Arc::new(Mutex::new(AbletonSnapshot::disconnected(
            &settings,
            Some("Starting Ableton bridge".to_string()),
        )));
        let ableton_tx = ableton_service::start(app.clone(), settings.clone(), status.clone());
        let live_status = Arc::new(Mutex::new(LiveSnapshot::stopped()));
        let live_service = LiveService::start(
            app.clone(),
            &settings,
            live.clone(),
            ableton_tx.clone(),
            status.clone(),
            live_status.clone(),
        );
        let audio_status = Arc::new(Mutex::new(AudioSnapshot::disconnected(
            settings.audio_tap_port,
            Some("Starting audio tap listener".to_string()),
        )));
        let audio_service = AudioService::start(app.clone(), &settings, audio_status.clone());
        Ok(Self {
            paths,
            settings: Mutex::new(settings),
            live: Mutex::new(live),
            profile: Mutex::new(profile),
            ableton_status: status,
            ableton_tx: Mutex::new(ableton_tx),
            live_status,
            live_service: Mutex::new(live_service),
            audio_status,
            audio_service: Mutex::new(audio_service),
        })
    }

    pub fn restart_live(&self, app: &AppHandle) -> Result<()> {
        let settings = self
            .settings
            .lock()
            .map_err(|_| anyhow!("settings lock poisoned"))?
            .clone();
        let live = self
            .live
            .lock()
            .map_err(|_| anyhow!("live lock poisoned"))?
            .clone();
        let commands = self
            .ableton_tx
            .lock()
            .map_err(|_| anyhow!("Ableton channel lock poisoned"))?
            .clone();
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
            self.ableton_status.clone(),
            self.live_status.clone(),
        );
        let snapshot = self
            .live_status
            .lock()
            .map_err(|_| anyhow!("live status lock poisoned"))?
            .clone();
        live_service::publish(app, &self.live_status, snapshot);
        Ok(())
    }

    pub fn restart_audio(&self, app: &AppHandle) -> Result<()> {
        let settings = self
            .settings
            .lock()
            .map_err(|_| anyhow!("settings lock poisoned"))?
            .clone();
        let mut service = self
            .audio_service
            .lock()
            .map_err(|_| anyhow!("audio service lock poisoned"))?;
        service.stop();
        *service = AudioService::start(app.clone(), &settings, self.audio_status.clone());
        Ok(())
    }

    pub fn stop_live(&self, app: &AppHandle) -> Result<()> {
        let mut service = self
            .live_service
            .lock()
            .map_err(|_| anyhow!("live service lock poisoned"))?;
        service.stop();
        live_service::publish(app, &self.live_status, LiveSnapshot::stopped());
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Ok(mut service) = self.live_service.lock() {
            service.stop();
        }
        if let Ok(mut service) = self.audio_service.lock() {
            service.stop();
        }
    }
}
