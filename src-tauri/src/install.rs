//! Locating and describing the LARPCITY runtime folder.

use crate::config::Config;
use crate::paths;
use std::path::{Path, PathBuf};

/// Best-effort version/channel label read from the package's `BUILD.txt`.
///
/// This is display-only context: the authoritative installed version is the one
/// stored in the launcher's own config, never inferred from `larp.exe`.
pub fn read_build_label(dir: &Path) -> Option<String> {
    let text = crate::sys::read_text(&dir.join("BUILD.txt"));
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        return None;
    }
    let token = first
        .split_whitespace()
        .find(|word| word.starts_with('v') && word.chars().nth(1).is_some_and(|c| c.is_ascii_digit()))?;
    Some(token.trim_end_matches(',').to_string())
}

/// The install the launcher will actually use: the configured one when it still
/// exists, otherwise the first complete candidate found by the scan.
pub fn resolve(config: &Config) -> Option<PathBuf> {
    let configured = config.install_dir.trim();
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        if path.is_dir() {
            return Some(path);
        }
    }
    let root = paths::scan_root(config);
    paths::scan_installs(&root)
        .into_iter()
        .find(|candidate| candidate.valid)
        .map(|candidate| PathBuf::from(candidate.path))
}

/// Path of the game executable the launcher passes to `larp.exe run`.
pub fn game_exe(game_dir: &Path) -> PathBuf {
    game_dir.join("game_scarlett_master.exe")
}
