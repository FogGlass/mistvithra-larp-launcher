//! Verifying, backing up and atomically replacing `bin\larp.exe`.
//!
//! Rules enforced here:
//! * the archive must match the SHA-256 published in the release notes;
//! * only `bin\` and the package's own scripts are written;
//! * `options.ini`, `settings.ini`, `controls.ini`, `game-dir.txt`,
//!   `data\`, `cache\`, `saves\`, `storage\`, `logs\` are never touched;
//! * the old `bin\larp.exe` is copied to `backup\<version>\` first;
//! * the new file is written beside the target and moved into place in one step.

use crate::sys;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Files inside an update package that must never be written.
const DENIED_NAMES: [&str; 6] = [
    "options.ini",
    "settings.ini",
    "controls.ini",
    "game-dir.txt",
    "launcher.ini",
    "menu_style.ini",
];

/// Top-level folders that hold user data and are read-only for updates.
const DENIED_DIRS: [&str; 6] = ["data", "cache", "saves", "storage", "logs", "backup"];

/// True when a member of the update package may be written over the install.
pub fn member_allowed(relative: &str) -> bool {
    let lower = relative.replace('\\', "/").to_ascii_lowercase();
    if lower.is_empty() || lower.ends_with('/') {
        return false;
    }
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    if DENIED_NAMES.contains(&file_name) {
        return false;
    }
    if DENIED_DIRS.iter().any(|dir| lower.starts_with(&format!("{dir}/"))) {
        return false;
    }
    if lower.starts_with("bin/") {
        return true;
    }
    matches!(
        lower.as_str(),
        "configure.cmd"
            | "series-s.cmd"
            | "series-x.cmd"
            | "buld.txt"
            | "build.txt"
            | "readme.txt"
            | "controls.example.ini"
    ) || lower.ends_with(".bat")
        || lower.ends_with(".cmd")
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub version: String,
    pub replaced: Vec<String>,
    pub warnings: Vec<String>,
    pub backup_dir: String,
}

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub version: String,
    pub path: String,
    pub size: u64,
    pub created: i64,
}

fn backup_root(install: &Path) -> PathBuf {
    install.join("backup")
}

/// Backs up `bin\larp.exe` into `backup\<old version>\` and prunes old backups.
fn backup_exe(install: &Path, old_version: &str, keep: u32) -> Result<PathBuf, String> {
    let source = install.join("bin").join("larp.exe");
    let name = if old_version.trim().is_empty() {
        "unknown".to_string()
    } else {
        old_version.trim().trim_start_matches('v').to_string()
    };
    let dir = backup_root(install).join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{e}"))?;
    if source.is_file() {
        let target = dir.join("larp.exe");
        std::fs::copy(&source, &target).map_err(|e| format!("备份 larp.exe 失败：{e}"))?;
        let meta = serde_json::json!({
            "version": old_version,
            "createdAt": chrono::Local::now().timestamp(),
        });
        let _ = std::fs::write(dir.join("backup.json"), meta.to_string());
    }
    prune_backups(install, keep);
    Ok(dir)
}

/// Keeps the newest `keep` backups (plus every folder already marked used).
fn prune_backups(install: &Path, keep: u32) {
    let mut versions = backups(install);
    if keep == 0 {
        return;
    }
    versions.sort_by_key(|info| super::github::version_key(&info.version));
    let excess = versions.len().saturating_sub(keep as usize);
    for info in versions.into_iter().take(excess) {
        let _ = std::fs::remove_dir_all(&info.path);
    }
}

/// Backups available for rollback, newest first.
pub fn backups(install: &Path) -> Vec<BackupInfo> {
    let root = backup_root(install);
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return found;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('_') {
            continue;
        }
        let exe = dir.join("larp.exe");
        if !exe.is_file() {
            continue;
        }
        let size = std::fs::metadata(&exe).map(|meta| meta.len()).unwrap_or(0);
        let created = std::fs::metadata(&exe)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(0);
        found.push(BackupInfo {
            version: name,
            path: dir.to_string_lossy().to_string(),
            size,
            created,
        });
    }
    found.sort_by(|a, b| {
        super::github::version_key(&b.version).cmp(&super::github::version_key(&a.version))
    });
    found
}

/// Strips a single shared top-level folder such as `Larp/` from archive members.
fn strip_root(names: &[String]) -> usize {
    let mut first: Option<&str> = None;
    for name in names {
        let Some((head, _)) = name.split_once('/') else {
            return 0;
        };
        match first {
            None => first = Some(head),
            Some(existing) if existing == head => {}
            _ => return 0,
        }
    }
    1
}

/// Applies an archive (or a bare `larp.exe`) to an install.
pub fn apply(
    install: &Path,
    archive: &Path,
    new_version: &str,
    old_version: &str,
    expected_sha: &str,
    keep_backups: u32,
    archive_is_exe: bool,
) -> Result<ApplyOutcome, String> {
    if crate::launcher::is_game_running() {
        return Err("游戏正在运行，不能替换 larp.exe。".into());
    }
    if expected_sha.trim().is_empty() {
        return Err("发布说明里没有该文件的 SHA-256，已中止替换。".into());
    }
    let actual = sys::sha256_file(archive)?;
    if !actual.eq_ignore_ascii_case(expected_sha.trim()) {
        return Err(format!(
            "SHA-256 校验失败，已中止替换。\n期望：{}\n实际：{}",
            expected_sha.trim().to_ascii_uppercase(),
            actual.to_ascii_uppercase()
        ));
    }

    let backup_dir = backup_exe(install, old_version, keep_backups)?;
    let bin = install.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| format!("创建 bin 目录失败：{e}"))?;
    let mut replaced: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    if archive_is_exe {
        replace_file(archive, &bin.join("larp.exe"))?;
        replaced.push("bin\\larp.exe".into());
        return Ok(ApplyOutcome {
            version: new_version.to_string(),
            replaced,
            warnings,
            backup_dir: backup_dir.to_string_lossy().to_string(),
        });
    }

    // Stage everything first so a broken archive cannot half-apply.
    let stamp = chrono::Local::now().format("%Y%m%d%H%M%S");
    let staging = install.join(format!(".update-{stamp}"));
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging).map_err(|e| format!("创建临时目录失败：{e}"))?;

    let result = extract_staged(archive, &staging);
    let staged = match result {
        Ok(map) => map,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }
    };

    let staged_exe = staging.join("bin").join("larp.exe");
    if !staged_exe.is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("更新包里没有 bin\\larp.exe，已中止替换。".into());
    }

    // 1. The executable, atomically.
    if let Err(error) = replace_file(&staged_exe, &bin.join("larp.exe")) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    replaced.push("bin\\larp.exe".into());

    // 2. The rest of the package's own files.
    for relative in &staged {
        if relative.eq_ignore_ascii_case("bin/larp.exe") {
            continue;
        }
        let source = staging.join(relative.replace('/', "\\"));
        let target = install.join(relative.replace('/', "\\"));
        if let Some(parent) = target.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                warnings.push(format!("{}: {error}", relative));
                continue;
            }
        }
        match replace_file(&source, &target) {
            Ok(()) => replaced.push(relative.clone()),
            Err(error) => warnings.push(format!("{relative}: {error}")),
        }
    }

    let _ = std::fs::remove_dir_all(&staging);

    Ok(ApplyOutcome {
        version: new_version.to_string(),
        replaced,
        warnings,
        backup_dir: backup_dir.to_string_lossy().to_string(),
    })
}

/// Extracts the allow-listed members into `staging`, returning their archive paths.
fn extract_staged(archive: &Path, staging: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("打开更新包失败：{e}"))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| format!("更新包不是有效的 zip：{e}"))?;
    let names: Vec<String> = (0..zip.len())
        .filter_map(|index| zip.by_index(index).ok().map(|entry| entry.name().to_string()))
        .collect();
    let skip = strip_root(&names);
    let mut written = Vec::new();
    for index in 0..zip.len() {
        let mut entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(error) => return Err(format!("读取更新包条目失败：{error}")),
        };
        if entry.is_dir() {
            continue;
        }
        let raw = entry.name().replace('\\', "/");
        let relative = if skip > 0 {
            raw.splitn(skip + 1, '/').nth(skip).unwrap_or("").to_string()
        } else {
            raw
        };
        if !member_allowed(&relative) {
            continue;
        }
        let target = staging.join(relative.replace('/', "\\"));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建临时目录失败：{e}"))?;
        }
        let mut buffer = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut buffer)
            .map_err(|e| format!("解压 {relative} 失败：{e}"))?;
        std::fs::write(&target, &buffer).map_err(|e| format!("写入 {relative} 失败：{e}"))?;
        written.push(relative);
    }
    Ok(written)
}

/// Writes `source` over `target` through a sibling temp file and an atomic rename.
fn replace_file(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let temp = PathBuf::from(format!("{}.new", target.display()));
    std::fs::copy(source, &temp).map_err(|e| format!("写入临时文件失败：{e}"))?;
    match sys::move_replace(&temp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(error)
        }
    }
}

/// Restores the newest backup and marks it as used so the next rollback goes further back.
pub fn rollback(install: &Path) -> Result<String, String> {
    if crate::launcher::is_game_running() {
        return Err("游戏正在运行，不能回滚 larp.exe。".into());
    }
    let list = backups(install);
    let Some(newest) = list.first() else {
        return Err("没有可用的备份。".into());
    };
    let source = PathBuf::from(&newest.path).join("larp.exe");
    if !source.is_file() {
        return Err("备份里没有 larp.exe。".into());
    }
    replace_file(&source, &install.join("bin").join("larp.exe"))?;
    let used = backup_root(install).join("_used");
    let _ = std::fs::create_dir_all(&used);
    let target = used.join(&newest.version);
    let _ = std::fs::remove_dir_all(&target);
    let _ = std::fs::rename(&newest.path, &target);
    Ok(newest.version.clone())
}
