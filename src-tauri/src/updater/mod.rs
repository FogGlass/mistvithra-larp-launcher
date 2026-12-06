//! The auto-update module: discovery, download, verification, staged application.
//!
//! The schedule is a `tokio` timer that is re-armed whenever the interval
//! setting changes (a `watch` channel), never a fixed polling loop. A separate,
//! short-lived timer handles the "apply delay" after a download finishes.

pub mod apply;
pub mod download;
pub mod github;

use crate::launcher;
use crate::paths;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// `update`, `full`, `exe` or `other`.
    pub kind: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub title: String,
    pub notes: String,
    pub notes_truncated: bool,
    pub published_at: String,
    pub prerelease: bool,
    pub draft: bool,
    /// `nvidia`, `amd` or `linux`.
    pub channel: String,
    pub assets: Vec<ReleaseAsset>,
    pub html_url: String,
    /// Shader cache impact label from the notes: `NONE`, `PARTIAL` or `FULL`.
    pub cache_label: String,
    /// File name to SHA-256, as parsed from the release notes.
    pub sha_map: BTreeMap<String, String>,
}

/// Status values the UI understands.
pub const STATUS_IDLE: &str = "idle";
pub const STATUS_CHECKING: &str = "checking";
pub const STATUS_UP_TO_DATE: &str = "uptodate";
pub const STATUS_AVAILABLE: &str = "available";
pub const STATUS_DOWNLOADING: &str = "downloading";
pub const STATUS_READY: &str = "ready";
pub const STATUS_APPLYING: &str = "applying";
pub const STATUS_UPDATED: &str = "updated";
pub const STATUS_FAILED: &str = "failed";
pub const STATUS_SKIPPED: &str = "skipped";
pub const STATUS_DEFERRED: &str = "deferred";
pub const STATUS_BLOCKED: &str = "blocked";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub status: String,
    pub message: String,
    pub current_version: String,
    pub available_version: String,
    pub release: Option<ReleaseInfo>,
    /// 0.0 - 1.0
    pub progress: f64,
    pub downloaded: u64,
    pub total: u64,
    pub error: String,
    pub last_check: i64,
    pub next_check: i64,
    pub backoff_until: i64,
    pub backoff_reason: String,
    pub rate_remaining: i64,
    pub mirror: String,
    /// A verified archive is waiting to be applied.
    pub pending: bool,
    pub apply_after: i64,
    pub downloaded_path: String,
    pub expected_sha: String,
    pub asset_name: String,
    pub backups: Vec<apply::BackupInfo>,
    pub updated_to: String,
    /// AMD channel: offer to clear the cache after an update.
    pub needs_cache_clear: bool,
    /// The new build changes the shader translator: the first launch recompiles.
    pub needs_shader_rebuild: bool,
    pub skipped_version: String,
    pub channel: String,
    pub prerelease_channel: bool,
    pub install_present: bool,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: STATUS_IDLE.into(),
            message: String::new(),
            current_version: String::new(),
            available_version: String::new(),
            release: None,
            progress: 0.0,
            downloaded: 0,
            total: 0,
            error: String::new(),
            last_check: 0,
            next_check: 0,
            backoff_until: 0,
            backoff_reason: String::new(),
            rate_remaining: -1,
            mirror: "github".into(),
            pending: false,
            apply_after: 0,
            downloaded_path: String::new(),
            expected_sha: String::new(),
            asset_name: String::new(),
            backups: Vec::new(),
            updated_to: String::new(),
            needs_cache_clear: false,
            needs_shader_rebuild: false,
            skipped_version: String::new(),
            channel: "nvidia".into(),
            prerelease_channel: false,
            install_present: false,
        }
    }
}

/// The parts that must survive a restart.
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Persisted {
    etag: String,
    last_check: i64,
    backoff_until: i64,
    backoff_reason: String,
    rate_remaining: i64,
    pending_version: String,
    downloaded_path: String,
    expected_sha: String,
    asset_name: String,
    apply_after: i64,
    updated_to: String,
    needs_cache_clear: bool,
}

fn now() -> i64 {
    chrono::Local::now().timestamp()
}

/// The next whole hour, used when the API does not say when the window resets.
fn next_hour() -> i64 {
    (now() / 3600 + 1) * 3600
}

fn state_of(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

fn emit(app: &AppHandle) {
    let state = state_of(app);
    let snapshot = match state.update.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return,
    };
    let _ = app.emit("update:state", snapshot);
}

fn persist(app: &AppHandle) {
    let state = state_of(app);
    // Sequential locks: never hold both mutexes at once.
    let config = state.snapshot();
    let update = match state.update.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return,
    };
    let persisted = Persisted {
        etag: config.update.etag.clone(),
        last_check: update.last_check,
        backoff_until: update.backoff_until,
        backoff_reason: update.backoff_reason.clone(),
        rate_remaining: update.rate_remaining,
        pending_version: if update.pending {
            update.available_version.clone()
        } else {
            String::new()
        },
        downloaded_path: update.downloaded_path.clone(),
        expected_sha: update.expected_sha.clone(),
        asset_name: update.asset_name.clone(),
        apply_after: update.apply_after,
        updated_to: update.updated_to.clone(),
        needs_cache_clear: update.needs_cache_clear,
    };
    if let Ok(text) = serde_json::to_string_pretty(&persisted) {
        let path = paths::update_state_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, text);
    }
}

/// Restores persisted update state at startup.
pub fn restore(app: &AppHandle) {
    let state = state_of(app);
    let path = paths::update_state_path();
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(persisted) = serde_json::from_str::<Persisted>(&text) else {
        return;
    };
    let config = state.snapshot();
    if let Ok(mut update) = state.update.lock() {
        update.current_version = config.installed_version.clone();
        update.channel = config.channel.as_str().to_string();
        update.last_check = persisted.last_check;
        update.backoff_until = persisted.backoff_until;
        update.backoff_reason = persisted.backoff_reason.clone();
        update.rate_remaining = persisted.rate_remaining;
        update.updated_to = persisted.updated_to;
        update.needs_cache_clear = persisted.needs_cache_clear;
        if !persisted.pending_version.is_empty() && Path::new(&persisted.downloaded_path).is_file() {
            update.status = STATUS_READY.into();
            update.available_version = persisted.pending_version;
            update.downloaded_path = persisted.downloaded_path;
            update.expected_sha = persisted.expected_sha;
            update.asset_name = persisted.asset_name;
            update.apply_after = persisted.apply_after;
            update.pending = true;
        }
    }
    if let Ok(mut config) = state.config.lock() {
        config.update.etag = persisted.etag;
        config.update.last_check = persisted.last_check;
        config.update.backoff_until = persisted.backoff_until;
        config.update.backoff_reason = persisted.backoff_reason.clone();
        config.update.rate_remaining = persisted.rate_remaining;
    }
    emit(app);
}

/// True when the asset belongs to the given channel.
fn asset_matches_channel(name: &str, channel: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("linux") || lower.contains("proton") {
        return false;
    }
    match channel {
        "amd" => lower.contains("amd"),
        _ => lower.contains("nvidia"),
    }
}

/// Chooses the release asset to download.
///
/// Preference: the channel's UPDATE package, then a standalone `larp.exe`, and
/// only for a machine with no usable install and no local package, the FULL zip.
pub fn pick_asset(
    release: &ReleaseInfo,
    channel: &str,
    has_install: bool,
    has_local_package: bool,
) -> Option<ReleaseAsset> {
    let matching: Vec<&ReleaseAsset> = release
        .assets
        .iter()
        .filter(|asset| asset_matches_channel(&asset.name, channel))
        .collect();
    let by_kind = |kind: &str| matching.iter().find(|asset| asset.kind == kind).map(|a| (*a).clone());
    let exe = || {
        matching
            .iter()
            .find(|asset| {
                asset.name.to_ascii_lowercase().ends_with(".exe")
                    || asset.name.to_ascii_lowercase() == "larp.exe"
            })
            .map(|a| (*a).clone())
    };
    if let Some(asset) = by_kind("update") {
        return Some(asset);
    }
    if let Some(asset) = exe() {
        return Some(asset);
    }
    if !has_install && !has_local_package {
        if let Some(asset) = by_kind("full") {
            return Some(asset);
        }
    }
    // Last resort: any channel zip, still verified before use.
    by_kind("full").or_else(|| by_kind("archive"))
}

/// SHA-256 published for an asset, following the notes' naming.
fn sha_for_asset(release: &ReleaseInfo, asset: &ReleaseAsset, channel: &str) -> String {
    if let Some(hash) = release.sha_map.get(&asset.name) {
        return hash.clone();
    }
    let lower = asset.name.to_ascii_lowercase();
    if lower.ends_with(".exe") || lower == "larp.exe" {
        for key in [
            format!("larp.exe@{channel}"),
            "larp.exe".to_string(),
            asset.name.clone(),
        ] {
            if let Some(hash) = release.sha_map.get(&key) {
                return hash.clone();
            }
        }
    }
    String::new()
}

/// Interval in seconds, `0` when the schedule is off.
fn interval_seconds(app: &AppHandle) -> u64 {
    let config = state_of(app).snapshot();
    config.update.interval_minutes as u64 * 60
}

fn local_full_package(config: &crate::config::Config) -> Option<PathBuf> {
    let root = paths::scan_root(config);
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".zip") && name.contains("full") && name.contains("larp") {
            return Some(entry.path());
        }
    }
    None
}

/// Fetches the release list and decides whether an update is available.
pub async fn check(app: AppHandle) -> Result<(), String> {
    if launcher::is_game_running() {
        let state = state_of(&app);
        if let Ok(mut update) = state.update.lock() {
            update.status = STATUS_DEFERRED.into();
            update.message = "游戏正在运行，已暂停检查更新。".into();
        }
        emit(&app);
        return Ok(());
    }
    {
        let state = state_of(&app);
        let mut update = update_mut(&state)?;
        update.status = STATUS_CHECKING.into();
        update.error.clear();
        update.message.clear();
    }
    emit(&app);

    let state = state_of(&app);
    let config = state.snapshot();
    if let Ok(mut update) = state.update.lock() {
        update.current_version = config.installed_version.clone();
        update.channel = config.channel.as_str().to_string();
        update.mirror = config.update.mirror.clone();
    }

    let etag = config.update.etag.clone();
    let mirror = config.update.mirror.clone();
    let channel = config.channel.as_str().to_string();
    let listing = github::list_releases(&state.http, &etag, &mirror).await;

    let mut download_needed = false;
    let mut response_etag = String::new();
    {
        let state = state_of(&app);
        let mut update = update_mut(&state)?;
        update.last_check = now();
        match listing {
            Err(error) => {
                update.status = STATUS_FAILED.into();
                update.error = error.clone();
                update.message = error;
            }
            Ok(listing) => {
                response_etag = listing.etag.clone();
                update.rate_remaining = listing.rate_remaining;
                update.mirror = listing.source.clone();
                if listing.limited {
                    let until = if listing.retry_at > 0 {
                        listing.retry_at
                    } else {
                        next_hour()
                    };
                    update.status = STATUS_BLOCKED.into();
                    update.backoff_until = until;
                    update.backoff_reason = if listing.rate_remaining >= 0 {
                        format!("GitHub API 剩余额度 {} 次", listing.rate_remaining)
                    } else {
                        "GitHub 返回 403/429".into()
                    };
                    update.message = format!(
                        "已退避到 {}",
                        chrono::DateTime::from_timestamp(until, 0)
                            .map(|time| time.with_timezone(&chrono::Local).format("%H:%M").to_string())
                            .unwrap_or_default()
                    );
                } else if listing.not_modified {
                    update.status = STATUS_UP_TO_DATE.into();
                    update.message = "已是最新版本。".into();
                } else {
                    match github::pick_for_channel(&listing.releases, &channel) {
                        None => {
                            update.status = STATUS_UP_TO_DATE.into();
                            update.message = format!("{channel} 通道没有可用的发布。");
                        }
                        Some((release, prerelease_only)) => {
                            let newest = github::version_key(&release.version);
                            let current = github::version_key(&update.current_version);
                            let skipped = config.update.skipped.iter().any(|version| {
                                github::version_key(version) == newest
                            });
                            update.prerelease_channel = prerelease_only;
                            if newest <= current {
                                update.status = STATUS_UP_TO_DATE.into();
                                update.message = "已是最新版本。".into();
                                update.release = Some(release);
                            } else if skipped {
                                update.status = STATUS_SKIPPED.into();
                                update.skipped_version = release.tag.clone();
                                update.message = "该版本已被跳过。".into();
                            } else {
                                let has_install = crate::install::resolve(&config).is_some();
                                let has_local = local_full_package(&config).is_some();
                                update.status = STATUS_AVAILABLE.into();
                                update.available_version = release.version.clone();
                                update.prerelease_channel = prerelease_only;
                                update.message = if prerelease_only {
                                    "发现新版本（预发布通道）".into()
                                } else {
                                    "发现新版本".into()
                                };
                                let asset = pick_asset(&release, &channel, has_install, has_local);
                                if let Some(asset) = &asset {
                                    update.expected_sha = sha_for_asset(&release, asset, &channel);
                                }
                                update.release = Some(release);
                                download_needed = config.update.auto_download && asset.is_some();
                                if config.update.auto_download && asset.is_none() {
                                    update.message = "发现新版本，但发布里没有适用的下载文件。".into();
                                }
                            }
                        }
                    }
                }
                // Low remaining quota: back off to the next hour after this result.
                if listing.rate_remaining >= 0 && listing.rate_remaining < 5 {
                    update.backoff_until = next_hour();
                    update.backoff_reason = format!("GitHub API 剩余额度 {} 次，已退避", listing.rate_remaining);
                }
            }
        }
        let interval = interval_seconds(&app);
        update.next_check = update.last_check
            + if update.backoff_until > update.last_check {
                (update.backoff_until - update.last_check).max(interval as i64)
            } else {
                interval as i64
            };
    }

    // Persist the ETag and the schedule outcome.
    {
        let state = state_of(&app);
        let (last_check, backoff, reason, remaining, status, available, message) = {
            let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
            (
                update.last_check,
                update.backoff_until,
                update.backoff_reason.clone(),
                update.rate_remaining,
                update.status.clone(),
                update.available_version.clone(),
                update.message.clone(),
            )
        };
        crate::logs::log_line(
            crate::install::resolve(&config).as_deref(),
            &format!(
                "update: check -> {status}{}{}",
                if available.is_empty() {
                    String::new()
                } else {
                    format!(" v{available}")
                },
                if message.is_empty() {
                    String::new()
                } else {
                    format!(" ({message})")
                }
            ),
        );
        {
            let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
            if !response_etag.is_empty() {
                config.update.etag = response_etag;
            }
            config.update.last_check = last_check;
            config.update.backoff_until = backoff;
            config.update.backoff_reason = reason;
            config.update.rate_remaining = remaining;
        }
        state.save_config()?;
    }

    persist(&app);
    emit(&app);

    if download_needed {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = download_release(handle).await;
        });
    }
    Ok(())
}

fn update_mut<'a>(
    state: &'a tauri::State<'_, AppState>,
) -> Result<std::sync::MutexGuard<'a, UpdateState>, String> {
    state
        .update
        .lock()
        .map_err(|_| "更新状态损坏".to_string())
}

/// Downloads the release asset chosen for the current channel.
pub async fn download_release(app: AppHandle) -> Result<(), String> {
    let state = state_of(&app);
    let config = state.snapshot();
    let channel = config.channel.as_str().to_string();
    let (release, asset) = {
        let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        let Some(release) = update.release.clone() else {
            return Err("还没有可下载的版本，请先检查更新。".into());
        };
        let has_install = crate::install::resolve(&config).is_some();
        let has_local = local_full_package(&config).is_some();
        match pick_asset(&release, &channel, has_install, has_local) {
            Some(asset) => (release, asset),
            None => return Err("该发布里没有适用于当前通道的下载文件。".into()),
        }
    };

    let expected = sha_for_asset(&release, &asset, &channel);
    let dest = paths::scratch_dir().join(&asset.name);
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut slot) = state.cancel.lock() {
        *slot = Some(cancel.clone());
    }
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.status = STATUS_DOWNLOADING.into();
        update.progress = 0.0;
        update.downloaded = 0;
        update.total = asset.size;
        update.asset_name = asset.name.clone();
        update.expected_sha = expected.clone();
        update.message = asset.name.clone();
    }
    emit(&app);

    let started = std::time::Instant::now();
    let mut last_emit = std::time::Instant::now();
    let app_for_progress = app.clone();
    let result = download::fetch(
        &state.http,
        &asset.url,
        &dest,
        cancel.clone(),
        move |downloaded, total| {
            if last_emit.elapsed() < Duration::from_millis(220) {
                return;
            }
            last_emit = std::time::Instant::now();
            let handle = app_for_progress.clone();
            let progress = if total > 0 {
                (downloaded as f64 / total as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                if let Ok(mut update) = state.update.lock() {
                    update.progress = progress;
                    update.downloaded = downloaded;
                    if total > 0 {
                        update.total = total;
                    }
                }
                emit(&handle);
            });
        },
    )
    .await;

    if let Ok(mut slot) = state.cancel.lock() {
        *slot = None;
    }

    match result {
        Ok(size) => {
            let apply_after = now() + config.update.apply_delay_minutes.max(0) as i64 * 60;
            {
                let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
                update.status = STATUS_READY.into();
                update.pending = true;
                update.progress = 1.0;
                update.downloaded = size;
                update.total = size;
                update.downloaded_path = dest.to_string_lossy().to_string();
                update.apply_after = apply_after;
                update.needs_shader_rebuild = release.cache_label.eq_ignore_ascii_case("FULL");
                update.message = if expected.is_empty() {
                    "下载完成，但发布说明里缺少 SHA-256，无法自动替换。".into()
                } else {
                    "已下载并通过大小校验，等待应用。".into()
                };
            }
            crate::logs::log_line(
                crate::install::resolve(&config).as_deref(),
                &format!(
                    "update: downloaded {} for {} ({size} bytes, sha {})",
                    asset.name,
                    release.version,
                    if expected.is_empty() { "missing" } else { "expected" }
                ),
            );
            persist(&app);
            emit(&app);
            if config.update.auto_apply && !config.update.apply_on_launch_only {
                let handle = app.clone();
                let version = release.version.clone();
                let delay = config.update.apply_delay_minutes.max(0) as u64 * 60;
                arm_apply_timer(handle, version, delay);
            }
            let _ = started;
            Ok(())
        }
        Err(error) => {
            let cancelled = cancel.load(Ordering::Relaxed);
            let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
            update.status = if cancelled { STATUS_AVAILABLE } else { STATUS_FAILED }.into();
            update.error = error.clone();
            update.message = error.clone();
            drop(update);
            emit(&app);
            crate::logs::log_line(
                crate::install::resolve(&config).as_deref(),
                &format!("update: download failed: {error}"),
            );
            Err(error)
        }
    }
}

/// Sleeps for the apply delay, then applies if that version is still pending.
fn arm_apply_timer(app: AppHandle, version: String, delay: u64) {
    tauri::async_runtime::spawn(async move {
        if delay > 0 {
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        let state = app.state::<AppState>();
        let config = state.snapshot();
        if config.update.apply_on_launch_only || !config.update.auto_apply {
            return;
        }
        let still_pending = state
            .update
            .lock()
            .map(|update| update.pending && update.available_version == version)
            .unwrap_or(false);
        if still_pending {
            let _ = apply_now(app.clone(), false).await;
        }
    });
}

/// Applies the downloaded update. `manual` bypasses the delay and the
/// "only on launch" preference.
pub async fn apply_now(app: AppHandle, manual: bool) -> Result<apply::ApplyOutcome, String> {
    let state = state_of(&app);
    let config = state.snapshot();
    let (
        version,
        archive,
        expected,
        asset_name,
        pending,
        cache_label,
        _release_version,
    ) = {
        let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        (
            update.available_version.clone(),
            update.downloaded_path.clone(),
            update.expected_sha.clone(),
            update.asset_name.clone(),
            update.pending,
            update
                .release
                .as_ref()
                .map(|release| release.cache_label.clone())
                .unwrap_or_default(),
            update
                .release
                .as_ref()
                .map(|release| release.version.clone())
                .unwrap_or_default(),
        )
    };
    if !pending || archive.is_empty() {
        return Err("没有待应用的更新。".into());
    }
    if launcher::is_game_running() {
        if let Ok(mut update) = state.update.lock() {
            update.status = STATUS_READY.into();
            update.message = "更新待应用：游戏正在运行，退出后自动替换。".into();
        }
        emit(&app);
        return Err("游戏正在运行，更新待应用。".into());
    }
    if !manual && config.update.apply_on_launch_only {
        return Err("已设置为仅在启动游戏时应用。".into());
    }
    let Some(install) = crate::install::resolve(&config) else {
        return Err("没有可用的 Larp 运行目录，无法应用更新。".into());
    };

    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.status = STATUS_APPLYING.into();
        update.message = "正在替换 bin\\larp.exe".into();
    }
    emit(&app);

    let old_version = config.installed_version.clone();
    let install_for_task = install.clone();
    let archive_path = PathBuf::from(&archive);
    let version_for_task = version.clone();
    let expected_for_task = expected.clone();
    let keep = config.update.backup_keep.max(1);
    let is_exe = asset_name.to_ascii_lowercase().ends_with(".exe");
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        apply::apply(
            &install_for_task,
            &archive_path,
            &version_for_task,
            &old_version,
            &expected_for_task,
            keep,
            is_exe,
        )
    })
    .await
    .map_err(|error| format!("更新任务失败：{error}"))?;

    match outcome {
        Ok(outcome) => {
            {
                let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
                config.installed_version = format!("v{}", outcome.version);
            }
            let _ = state.save_config();
            {
                let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
                update.status = STATUS_UPDATED.into();
                update.updated_to = outcome.version.clone();
                update.pending = false;
                update.progress = 0.0;
                update.downloaded_path.clear();
                update.apply_after = 0;
                update.message = if outcome.warnings.is_empty() {
                    format!("已更新到 v{}", outcome.version)
                } else {
                    format!("已更新到 v{}（{} 个文件未替换）", outcome.version, outcome.warnings.len())
                };
                update.needs_cache_clear = config_channel_is_amd(&state);
                update.needs_shader_rebuild = cache_label.eq_ignore_ascii_case("FULL");
                update.backups = apply::backups(&install);
                update.release = None;
                update.available_version.clear();
            }
            persist(&app);
            emit(&app);
            crate::logs::log_line(
                Some(&install),
                &format!(
                    "update: applied v{} ({} files, backup {})",
                    outcome.version,
                    outcome.replaced.len(),
                    outcome.backup_dir
                ),
            );
            for warning in &outcome.warnings {
                crate::logs::log_line(Some(&install), &format!("update: warning: {warning}"));
            }
            Ok(outcome)
        }
        Err(error) => {
            {
                let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
                update.status = STATUS_FAILED.into();
                update.error = error.clone();
                update.message = error.clone();
            }
            emit(&app);
            crate::logs::log_line(Some(&install), &format!("update: apply failed: {error}"));
            Err(error)
        }
    }
}

fn config_channel_is_amd(state: &tauri::State<'_, AppState>) -> bool {
    state
        .config
        .lock()
        .map(|config| config.channel == crate::config::Channel::Amd)
        .unwrap_or(false)
}

/// Restores the newest backup and records the version it came from.
pub fn rollback_now(app: &AppHandle) -> Result<String, String> {
    let state = state_of(app);
    let config = state.snapshot();
    let install = crate::install::resolve(&config).ok_or("没有可用的 Larp 运行目录。")?;
    let version = apply::rollback(&install)?;
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.installed_version = format!("v{version}");
    }
    let _ = state.save_config();
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.status = STATUS_UPDATED.into();
        update.updated_to = version.clone();
        update.message = format!("已回滚到 v{version}");
        update.backups = apply::backups(&install);
        update.needs_shader_rebuild = true;
    }
    emit(app);
    crate::logs::log_line(Some(&install), &format!("update: rolled back to v{version}"));
    Ok(version)
}

/// Adds a version to the skip list so it is never offered again.
pub fn skip_version(app: &AppHandle, version: &str) -> Result<(), String> {
    let state = state_of(app);
    let normalized = github::normalize_version(version);
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        if !config.update.skipped.iter().any(|item| github::normalize_version(item) == normalized) {
            config.update.skipped.push(normalized.clone());
        }
    }
    state.save_config()?;
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.status = STATUS_SKIPPED.into();
        update.skipped_version = version.to_string();
        update.message = format!("已跳过 v{normalized}");
    }
    crate::logs::log_line(
        crate::install::resolve(&state.snapshot()).as_deref(),
        &format!("update: skipped v{normalized}"),
    );
    emit(app);
    Ok(())
}

/// Starts the recurring check.
///
/// The timer is recreated on every iteration so that a settings change can
/// reset it; nothing here polls on a fixed interval by design.
pub fn spawn_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut rx = state.settings_gen.subscribe();
        let config = state.snapshot();
        if config.update.check_on_startup {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            if !launcher::is_game_running() {
                let _ = check(app.clone()).await;
            }
        }
        loop {
            let interval = interval_seconds(&app);
            if interval == 0 {
                if rx.changed().await.is_err() {
                    return;
                }
                continue;
            }
            let (last_check, backoff_until) = {
                let update = match state.update.lock() {
                    Ok(update) => update,
                    Err(_) => return,
                };
                (update.last_check, update.backoff_until)
            };
            let base = if last_check == 0 { now() } else { last_check };
            let mut due = base + interval as i64;
            if backoff_until > due {
                due = backoff_until;
            }
            let wait = (due - now()).max(0) as u64;
            tokio::select! {
                result = rx.changed() => {
                    if result.is_err() { return; }
                    continue;
                }
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            }
            // Wait out a running game before touching the network.
            while launcher::is_game_running() {
                tokio::select! {
                    result = rx.changed() => {
                        if result.is_err() { return; }
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_secs(3)) => {}
                }
            }
            let _ = check(app.clone()).await;
        }
    });
}
