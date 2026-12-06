//! Log handling: `zip-logs`, the crash log offset reader and log tails.
//!
//! The launcher appends its own lines to `<install>\logs\launcher.log`, which is
//! inside the folder `larp.exe zip-logs` packs, so launcher logs travel with the
//! game logs in one archive.

use crate::sys;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ZipResult {
    pub zip_path: String,
    pub output: String,
}

pub fn logs_dir(install: &Path) -> PathBuf {
    install.join("logs")
}

pub fn crashes_log(data: &Path, game_id: &str) -> PathBuf {
    data.join(game_id).join("crashes.log")
}

/// Appends one line to the launcher log, mirroring it under `%APPDATA%`.
pub fn log_line(install: Option<&Path>, message: &str) {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{stamp}] {message}\n");
    let mut targets = vec![crate::paths::app_log()];
    if let Some(install) = install {
        targets.insert(0, crate::paths::launcher_log(install));
    }
    for target in targets {
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&target)
        {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

/// Runs `larp.exe zip-logs` and returns the newest archive it produced.
pub fn zip_logs(install: &Path) -> Result<ZipResult, String> {
    let exe = install.join("bin").join("larp.exe");
    if !exe.is_file() {
        return Err("找不到 bin\\larp.exe，无法打包日志。".into());
    }
    let before = newest_archive(install);
    let args = vec!["zip-logs".to_string()];
    let (code, stdout, stderr) = sys::run_capture(&exe, &args, Some(install), &[])?;
    let output = format!("{stdout}{stderr}").trim().to_string();
    log_line(Some(install), &format!("zip-logs 退出码 {code}"));
    if code != 0 {
        return Err(format!("zip-logs 执行失败（退出码 {code}）。{output}"));
    }
    let after = newest_archive(install);
    let zip_path = match (after, before) {
        (Some((path, _)), Some((old, _))) if path == old => {
            // No new archive appeared; report the newest existing one anyway.
            path
        }
        (Some((path, _)), _) => path,
        (None, _) => {
            return Err(format!(
                "zip-logs 没有生成日志包。{}",
                if output.is_empty() {
                    String::new()
                } else {
                    output
                }
            ))
        }
    };
    Ok(ZipResult {
        zip_path,
        output,
    })
}

fn newest_archive(install: &Path) -> Option<(String, std::time::SystemTime)> {
    let dir = logs_dir(install);
    let mut best: Option<(String, std::time::SystemTime)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("larp-logs-") || !name.ends_with(".zip") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(_, current)| modified > *current) {
            best = Some((entry.path().to_string_lossy().to_string(), modified));
        }
    }
    best
}

/// `+0x...` offset of the last `#0` crash frame in `crashes.log`.
pub fn crash_offset(data: &Path, game_id: &str) -> String {
    let text = sys::read_text(&crashes_log(data, game_id));
    if text.is_empty() {
        return String::new();
    }
    let mut found = String::new();
    for line in text.lines() {
        if let Some(index) = line.find("dll+0x") {
            let rest = &line[index + 6..];
            let digits: String = rest
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            if !digits.is_empty() {
                found = format!("0x{digits}");
            }
        }
    }
    found
}

/// Last `count` lines of a text file, or an empty string when it is missing.
pub fn tail(path: &Path, count: usize) -> String {
    let text = sys::read_text(path);
    if text.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

/// Removes the launcher's own `play.log.err` sidecar after a run.
pub fn fold_error_log(install: &Path) {
    let log = logs_dir(install).join("play.log");
    let err = logs_dir(install).join("play.log.err");
    if !err.is_file() {
        return;
    }
    if let Ok(text) = std::fs::read_to_string(&err) {
        if !text.trim().is_empty() {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
                let _ = file.write_all(text.as_bytes());
            }
        }
    }
    let _ = std::fs::remove_file(&err);
}
