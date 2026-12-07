use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use mk3_config::Profile;
use tauri::AppHandle;

use crate::ableton_service::{self, AbletonCommand, AbletonSnapshot};
use crate::config::{self, AppPaths, AppSettings, LiveConfig};

pub struct AppState {
    pub paths: AppPaths,
    pub settings: Mutex<AppSettings>,
    pub live: Mutex<LiveConfig>,
    pub profile: Mutex<Profile>,
    pub ableton_status: Arc<Mutex<AbletonSnapshot>>,
    pub ableton_tx: Mutex<Sender<AbletonCommand>>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self> {
        let paths = AppPaths::discover()?;
        let settings = config::load_settings(&paths)?;
        let live = config::load_live(&paths)?;
        let profile = config::load_profile(&paths)?;
        let status = Arc::new(Mutex::new(AbletonSnapshot::disconnected(
            &settings,
            Some("Starting Ableton bridge…".to_string()),
        )));
        let tx = ableton_service::start(app.clone(), settings.clone(), status.clone());
        Ok(Self {
            paths,
            settings: Mutex::new(settings),
            live: Mutex::new(live),
            profile: Mutex::new(profile),
            ableton_status: status,
            ableton_tx: Mutex::new(tx),
        })
    }
}
