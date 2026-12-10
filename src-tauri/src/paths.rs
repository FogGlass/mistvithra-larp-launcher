//! Folder layout: the launcher's own data, the scanned install candidates and
//! the effective data/cache directories.

use crate::config::{Config, DEFAULT_SCAN_SUBDIR};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// `%APPDATA%\Mistvithra-LARPCITY-Launcher`
pub const APP_DIR_NAME: &str = "Mistvithra-LARPCITY-Launcher";
/// The folder this launcher used before it was renamed to LARPCITY.
const LEGACY_APP_DIR_NAME: &str = "Mistvithra-LARP-Launcher";

pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(APP_DIR_NAME)
}

/// Copies settings out of the pre-rename folder once, so an upgrade keeps them.
pub fn migrate_legacy_app_dir() {
    let target = app_dir();
    if target.join("config.json").is_file() {
        return;
    }
    let Some(base) = target.parent() else {
        return;
    };
    let legacy = base.join(LEGACY_APP_DIR_NAME);
    if !legacy.is_dir() {
        return;
    }
    let _ = std::fs::create_dir_all(&target);
    for name in ["config.json", "update-state.json", "launcher.log"] {
        let from = legacy.join(name);
        let to = target.join(name);
        if from.is_file() && !to.exists() {
            let _ = std::fs::copy(&from, &to);
        }
    }
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

pub fn update_state_path() -> PathBuf {
    app_dir().join("update-state.json")
}

/// Fallback download folder: next to the launcher, which the user can move.
pub fn default_download_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .map(|dir| dir.join("downloads"))
        .unwrap_or_else(|| app_dir().join("downloads"))
}

/// Where archives are downloaded, honouring the configured folder.
pub fn download_dir(config: &Config) -> PathBuf {
    let custom = config.download_dir.trim();
    if custom.is_empty() {
        default_download_dir()
    } else {
        PathBuf::from(custom)
    }
}

pub fn scratch_dir() -> PathBuf {
    app_dir().join("downloads")
}

/// The launcher's own log file. It is kept inside the LARPCITY install's `logs\`
/// folder so `larp.exe zip-logs` packs it together with the game logs.
pub fn launcher_log(install: &Path) -> PathBuf {
    install.join("logs").join("launcher.log")
}

pub fn app_log() -> PathBuf {
    app_dir().join("launcher.log")
}

/// Folder scanned for install candidates.
pub fn scan_root(config: &Config) -> PathBuf {
    if !config.scan_root.trim().is_empty() {
        return PathBuf::from(config.scan_root.trim());
    }
    PathBuf::from(config.game_dir.trim()).join(DEFAULT_SCAN_SUBDIR)
}

/// Folders that must never be offered as an install: this launcher's own
/// folders (current and pre-rename name) and its source checkout.
const EXCLUDED: [&str; 3] = [
    "Mistvithra-LARPCITY-Launcher",
    "Mistvithra-LARP-Launcher",
    "larp-launcher",
];

pub fn is_excluded(name: &str) -> bool {
    EXCLUDED.iter().any(|e| e.eq_ignore_ascii_case(name))
}

/// Files a folder must contain to count as a complete LARPCITY runtime.
pub const REQUIRED: [&str; 4] = ["configure.cmd", "series-s.cmd", "series-x.cmd", "bin\\larp.exe"];

/// Returns the required entries missing from `dir`.
pub fn missing_files(dir: &Path) -> Vec<String> {
    REQUIRED
        .iter()
        .filter(|entry| {
            let target = if let Some(rest) = entry.strip_prefix("bin\\") {
                dir.join("bin").join(rest)
            } else {
                dir.join(entry)
            };
            !target.is_file()
        })
        .map(|entry| entry.to_string())
        .collect()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InstallCandidate {
    pub path: String,
    pub name: String,
    /// True only when every required file exists.
    pub valid: bool,
    pub missing: Vec<String>,
    pub has_data: bool,
    pub has_cache: bool,
    pub has_options: bool,
    pub version: String,
}

fn candidate(dir: &Path) -> Option<InstallCandidate> {
    let name = dir.file_name()?.to_string_lossy().to_string();
    if is_excluded(&name) {
        return None;
    }
    let looks_like_install = dir.join("bin").join("larp.exe").is_file()
        || dir.join("larp.exe").is_file()
        || dir.join("configure.cmd").is_file()
        || dir.join("series-x.cmd").is_file()
        || dir.join("bin").is_dir();
    if !looks_like_install {
        return None;
    }
    let missing = missing_files(dir);
    Some(InstallCandidate {
        path: dir.to_string_lossy().to_string(),
        name,
        valid: missing.is_empty(),
        missing,
        has_data: dir.join("data").is_dir(),
        has_cache: dir.join("cache").is_dir(),
        has_options: dir.join("options.ini").is_file(),
        version: crate::install::read_build_label(dir).unwrap_or_default(),
    })
}

/// Lists the install candidates directly under `root`, plus `root` itself.
pub fn scan_installs(root: &Path) -> Vec<InstallCandidate> {
    let mut found = Vec::new();
    if let Some(item) = candidate(root) {
        found.push(item);
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if is_excluded(&name) {
                continue;
            }
            if let Some(item) = candidate(&dir) {
                found.push(item);
            }
        }
    }
    found.sort_by(|a, b| b.valid.cmp(&a.valid).then(a.name.cmp(&b.name)));
    found
}

/// `<install>\data` when the user has not redirected it.
pub fn default_data_dir(install: &Path) -> PathBuf {
    install.join("data")
}

/// `<install>\cache` when the user has not redirected it.
pub fn default_cache_dir(install: &Path) -> PathBuf {
    install.join("cache")
}

pub fn data_dir(config: &Config, install: &Path) -> PathBuf {
    let custom = config.data_dir.trim();
    if custom.is_empty() {
        default_data_dir(install)
    } else {
        PathBuf::from(custom)
    }
}

pub fn cache_dir(config: &Config, install: &Path) -> PathBuf {
    let custom = config.cache_dir.trim();
    if custom.is_empty() {
        default_cache_dir(install)
    } else {
        PathBuf::from(custom)
    }
}

/// Where the game's saves live: `<data>\<game id>`.
pub fn saves_root(data: &Path, game_id: &str) -> PathBuf {
    data.join(game_id)
}
