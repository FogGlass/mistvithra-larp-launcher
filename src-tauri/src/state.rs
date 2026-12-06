//! Shared application state.

use crate::config::{Config, RunRecord};
use crate::hardware::HardwareInfo;
use crate::paths;
use crate::updater::UpdateState;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

#[derive(Default)]
pub struct Runtime {
    pub game_running: bool,
    pub pid: Option<u32>,
    pub started_at: i64,
    pub launching: bool,
    pub last_exit: Option<RunRecord>,
    pub last_error: String,
}

pub struct AppState {
    pub config: Mutex<Config>,
    pub config_path: PathBuf,
    pub runtime: Mutex<Runtime>,
    pub update: Mutex<UpdateState>,
    /// Cached hardware report, refreshed on demand.
    pub hardware: Mutex<HardwareInfo>,
    /// Set when a data/cache folder was just replaced, so "delete old" can only
    /// target the folder that was actually migrated away from.
    pub migrated_from: Mutex<Option<std::path::PathBuf>>,
    /// Bumped whenever update settings change, which resets the check timer.
    pub settings_gen: watch::Sender<u64>,
    pub http: reqwest::Client,
    /// Cancellation flag of the running download, if any.
    pub cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl AppState {
    pub fn new(config: Config, http: reqwest::Client) -> Self {
        let config_path = paths::config_path();
        let hardware = crate::hardware::detect();
        Self {
            config: Mutex::new(config),
            config_path,
            runtime: Mutex::new(Runtime::default()),
            update: Mutex::new(UpdateState::default()),
            hardware: Mutex::new(hardware),
            migrated_from: Mutex::new(None),
            settings_gen: watch::channel(0).0,
            http,
            cancel: Mutex::new(None),
        }
    }

    pub fn save_config(&self) -> Result<(), String> {
        let config = self.config.lock().map_err(|_| "配置状态损坏".to_string())?.clone();
        config.save(&self.config_path)
    }

    /// Resets the update timer after a settings change.
    pub fn bump_settings(&self) {
        self.settings_gen.send_modify(|gen| *gen += 1);
    }

    pub fn snapshot(&self) -> Config {
        self.config
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}
