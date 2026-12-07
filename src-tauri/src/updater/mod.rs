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
/// What the updater is *doing*. This never expresses the version comparison:
/// that is derived from the numbers in `UpdateState::relation` on every change,
/// so a stale status string can no longer contradict the versions on screen.
pub const ACTIVITY_IDLE: &str = "idle";
pub const ACTIVITY_CHECKING: &str = "checking";
pub const ACTIVITY_DOWNLOADING: &str = "downloading";
pub const ACTIVITY_READY: &str = "ready";
pub const ACTIVITY_APPLYING: &str = "applying";
pub const ACTIVITY_UPDATED: &str = "updated";
pub const ACTIVITY_FAILED: &str = "failed";
pub const ACTIVITY_DEFERRED: &str = "deferred";
pub const ACTIVITY_BLOCKED: &str = "blocked";

/// One entry of the recent-release list used by the version calibration sheet.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseSummary {
    pub version: String,
    pub tag: String,
    pub title: String,
    pub prerelease: bool,
    pub published_at: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    /// Transfer/check phase only: idle, checking, downloading, ready, applying,
    /// updated, failed, deferred, blocked.
    pub activity: String,
    pub message: String,
    pub error: String,

    // ---- version comparison, always derived from the two numbers below -----
    /// Installed release version, empty when it could not be established.
    pub installed_version: String,
    /// `version-info` | `manifest` | `record` | `cli` | `config` | `unknown`.
    pub installed_source: String,
    pub installed_hash: String,
    /// `bin\larp.exe` was replaced outside the launcher.
    pub modified_externally: bool,
    /// The version label may no longer describe the current executable.
    pub version_uncertain: bool,
    /// `newer` | `equal` | `older` | `unknown`, from a numeric SemVer compare.
    pub relation: String,
    /// Newest release for the selected channel.
    pub latest_version: String,
    /// The user asked not to be prompted about `latest_version`; this never
    /// changes the comparison text.
    pub skipped: bool,
    /// Newest releases for the channel, for the calibration sheet.
    pub recent: Vec<ReleaseSummary>,

    pub release: Option<ReleaseInfo>,
    /// 0.0 - 1.0
    pub progress: f64,
    pub downloaded: u64,
    pub total: u64,
    pub last_check: i64,
    pub next_check: i64,
    pub backoff_until: i64,
    pub backoff_reason: String,
    pub rate_remaining: i64,
    pub mirror: String,
    /// A verified archive is waiting to be applied.
    pub pending: bool,
    /// Version the pending archive installs.
    pub pending_version: String,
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
    pub channel: String,
    pub prerelease_channel: bool,
    pub install_present: bool,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            activity: ACTIVITY_IDLE.into(),
            message: String::new(),
            error: String::new(),
            installed_version: String::new(),
            installed_source: crate::version::SOURCE_UNKNOWN.into(),
            installed_hash: String::new(),
            modified_externally: false,
            version_uncertain: false,
            relation: crate::version::RELATION_UNKNOWN.into(),
            latest_version: String::new(),
            skipped: false,
            recent: Vec::new(),
            release: None,
            progress: 0.0,
            downloaded: 0,
            total: 0,
            last_check: 0,
            next_check: 0,
            backoff_until: 0,
            backoff_reason: String::new(),
            rate_remaining: -1,
            mirror: "github".into(),
            pending: false,
            pending_version: String::new(),
            apply_after: 0,
            downloaded_path: String::new(),
            expected_sha: String::new(),
            asset_name: String::new(),
            backups: Vec::new(),
            updated_to: String::new(),
            needs_cache_clear: false,
            needs_shader_rebuild: false,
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

/// Re-derives everything that depends on the two version numbers.
///
/// This is the only place that decides `relation` and `skipped`. Nothing may set
/// either by hand, which is exactly what let a stored status contradict the
/// versions shown next to it.
pub fn recompute(state: &mut UpdateState, skipped_versions: &[String]) {
    state.skipped = !state.latest_version.is_empty()
        && skipped_versions.iter().any(|candidate| {
            crate::version::compare(candidate, &state.latest_version)
                .is_some_and(|order| order == std::cmp::Ordering::Equal)
        });
    state.relation = crate::version::relation(&state.installed_version, &state.latest_version).to_string();
}

/// Reads the installed runtime identity into `state`.
pub fn detect_installed(state: &mut UpdateState, config: &crate::config::Config) {
    match crate::install::resolve(config) {
        Some(install) => {
            let found =
                crate::version::detect(&install, &config.exe_records, &config.installed_version);
            state.installed_version = found.version;
            state.installed_source = found.source;
            state.installed_hash = found.hash;
            state.modified_externally = found.modified;
            state.version_uncertain = found.uncertain;
            state.install_present = true;
        }
        None => {
            state.installed_version.clear();
            state.installed_source = crate::version::SOURCE_UNKNOWN.into();
            state.installed_hash.clear();
            state.modified_externally = false;
            state.version_uncertain = false;
            state.install_present = false;
        }
    }
}

/// Re-detects the installed version and persists it, plus the hash record, when
/// it moved. Returns true when the config was written.
pub fn sync_identity(app: &AppHandle) -> bool {
    let state = state_of(app);
    let mut config = state.snapshot();
    let (version, hash) = {
        let mut update = match state.update.lock() {
            Ok(update) => update,
            Err(_) => return false,
        };
        detect_installed(&mut update, &config);
        recompute(&mut update, &config.update.skipped);
        (update.installed_version.clone(), update.installed_hash.clone())
    };
    if version.is_empty() || hash.is_empty() {
        return false;
    }
    let mut changed = false;
    if config.exe_records.get(&hash).is_none() {
        crate::version::record(&mut config.exe_records, &version, &hash);
        changed = true;
    }
    if config.installed_version != version {
        config.installed_version = version;
        changed = true;
    }
    if changed {
        if let Ok(mut guard) = state.config.lock() {
            *guard = config;
        }
        let _ = state.save_config();
    }
    changed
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
            update.pending_version.clone()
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
        update.installed_version = config.installed_version.clone();
        update.channel = config.channel.as_str().to_string();
        update.last_check = persisted.last_check;
        update.backoff_until = persisted.backoff_until;
        update.backoff_reason = persisted.backoff_reason.clone();
        update.rate_remaining = persisted.rate_remaining;
        update.updated_to = persisted.updated_to;
        update.needs_cache_clear = persisted.needs_cache_clear;
        if !persisted.pending_version.is_empty() && Path::new(&persisted.downloaded_path).is_file() {
            update.activity = ACTIVITY_READY.into();
            update.pending_version = persisted.pending_version;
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
        .filter(|asset| github::asset_matches_channel(&asset.name, channel))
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
            update.activity = ACTIVITY_DEFERRED.into();
            update.message = "游戏正在运行，已暂停检查更新。".into();
        }
        emit(&app);
        return Ok(());
    }
    {
        let state = state_of(&app);
        let mut update = update_mut(&state)?;
        update.activity = ACTIVITY_CHECKING.into();
        update.error.clear();
        update.message.clear();
    }
    emit(&app);

    // Re-read the installed version first: replacing bin\larp.exe by hand has to
    // be reflected by the comparison below, not discovered a restart later.
    sync_identity(&app);

    let state = state_of(&app);
    let config = state.snapshot();
    if let Ok(mut update) = state.update.lock() {
        update.channel = config.channel.as_str().to_string();
        update.mirror = config.update.mirror.clone();
    }

    let etag = config.update.etag.clone();
    let mirror = config.update.mirror.clone();
    let channel = config.channel.as_str().to_string();
    let have_latest = state
        .update
        .lock()
        .map(|update| !update.latest_version.is_empty())
        .unwrap_or(false);
    let mut listing = github::list_releases(&state.http, &etag, &mirror).await;
    if !have_latest && listing.as_ref().is_ok_and(|listing| listing.not_modified) {
        // A 304 with nothing cached locally would leave the comparison without a
        // right-hand side, so ask again without the validator to get the list.
        listing = github::list_releases(&state.http, "", &mirror).await;
    }

    let mut download_needed = false;
    let mut asset_missing = false;
    let mut response_etag = String::new();

    {
        let state = state_of(&app);
        let mut update = update_mut(&state)?;
        update.last_check = now();
        match listing {
            Err(error) => {
                update.activity = ACTIVITY_FAILED.into();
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
                    update.activity = ACTIVITY_BLOCKED.into();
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
                    // Nothing changed upstream. Keep the release already known
                    // and only re-derive the comparison: a 304 must never paint
                    // "up to date" over a newer release that is already known.
                    update.activity = ACTIVITY_IDLE.into();
                } else {
                    update.recent = github::summaries_for_channel(&listing.releases, &channel, 10);
                    match github::pick_for_channel(&listing.releases, &channel) {
                        None => {
                            update.latest_version.clear();
                            update.release = None;
                            update.activity = ACTIVITY_IDLE.into();
                            update.message = format!("{channel} 通道没有可用的发布。");
                        }
                        Some((release, prerelease_only)) => {
                            let latest_changed = update.latest_version != release.version;
                            update.prerelease_channel = prerelease_only;
                            update.latest_version = release.version.clone();
                            update.release = Some(release);
                            update.activity = ACTIVITY_IDLE.into();
                            if latest_changed && update.pending
                                && update.pending_version != update.latest_version
                            {
                                // A newer release appeared while one was waiting:
                                // only the newest is processed.
                                update.pending = false;
                                update.pending_version.clear();
                                update.downloaded_path.clear();
                                update.expected_sha.clear();
                                update.asset_name.clear();
                                update.apply_after = 0;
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

        // One place derives the comparison, for every path above.
        recompute(&mut update, &config.update.skipped);

        if update.relation == crate::version::RELATION_NEWER && !update.skipped {
            if let Some(release) = update.release.clone() {
                let has_install = crate::install::resolve(&config).is_some();
                let has_local = local_full_package(&config).is_some();
                match pick_asset(&release, &channel, has_install, has_local) {
                    Some(asset) => {
                        update.expected_sha = sha_for_asset(&release, &asset, &channel);
                        download_needed = config.update.auto_download;
                    }
                    None => asset_missing = true,
                }
            }
        }
        if asset_missing {
            update.message = "发现新版本，但发布里没有适用于当前通道的下载文件。".into();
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
        let (last_check, backoff, reason, remaining, activity, relation, installed, latest, message) = {
            let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
            (
                update.last_check,
                update.backoff_until,
                update.backoff_reason.clone(),
                update.rate_remaining,
                update.activity.clone(),
                update.relation.clone(),
                update.installed_version.clone(),
                update.latest_version.clone(),
                update.message.clone(),
            )
        };
        crate::logs::log_line(
            crate::install::resolve(&config).as_deref(),
            &format!(
                "update: check -> {activity} relation={relation} installed={} latest={}{}",
                if installed.is_empty() { "unknown" } else { installed.as_str() },
                if latest.is_empty() { "unknown" } else { latest.as_str() },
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
        update.activity = ACTIVITY_DOWNLOADING.into();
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
                update.activity = ACTIVITY_READY.into();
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
            update.activity = if cancelled { ACTIVITY_IDLE } else { ACTIVITY_FAILED }.into();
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
            .map(|update| update.pending && update.pending_version == version)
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
            update.pending_version.clone(),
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
            update.activity = ACTIVITY_READY.into();
            update.message = "更新待应用：游戏正在运行，退出后自动替换。".into();
        }
        emit(&app);
        return Err("游戏正在运行，更新待应用。".into());
    }
    if !manual && config.update.apply_on_launch_only {
        return Err("已设置为仅在启动游戏时应用。".into());
    }
    let Some(install) = crate::install::resolve(&config) else {
        return Err("没有可用的 LARPCITY 运行目录，无法应用更新。".into());
    };

    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.activity = ACTIVITY_APPLYING.into();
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
            // The executable on disk changed, so remember which version this hash
            // is and let the comparison re-derive itself from the numbers.
            let hash = crate::version::exe_hash(&install);
            let amd = config_channel_is_amd(&state);
            let skipped = state
                .config
                .lock()
                .map(|config| config.update.skipped.clone())
                .unwrap_or_default();
            {
                let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
                config.installed_version = crate::version::SemVer::parse(&outcome.version)
                    .map(|parsed| parsed.as_tag())
                    .unwrap_or_else(|| format!("v{}", outcome.version));
                crate::version::record(&mut config.exe_records, &outcome.version, &hash);
            }
            let _ = state.save_config();
            {
                let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
                update.activity = ACTIVITY_UPDATED.into();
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
                update.needs_cache_clear = amd;
                update.needs_shader_rebuild = cache_label.eq_ignore_ascii_case("FULL");
                update.backups = apply::backups(&install);
                update.release = None;
                update.pending_version.clear();
                update.installed_version = crate::version::SemVer::parse(&outcome.version)
                    .map(|parsed| parsed.as_tag())
                    .unwrap_or_default();
                update.installed_source = crate::version::SOURCE_RECORD.into();
                update.installed_hash = hash;
                update.modified_externally = false;
                update.version_uncertain = false;
                recompute(&mut update, &skipped);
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
                update.activity = ACTIVITY_FAILED.into();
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
    let install = crate::install::resolve(&config).ok_or("没有可用的 LARPCITY 运行目录。")?;
    let version = apply::rollback(&install)?;
    let hash = crate::version::exe_hash(&install);
    let normalized = crate::version::SemVer::parse(&version)
        .map(|parsed| parsed.as_tag())
        .unwrap_or_else(|| format!("v{version}"));
    let skipped = state
        .config
        .lock()
        .map(|config| config.update.skipped.clone())
        .unwrap_or_default();
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.installed_version = normalized.clone();
        crate::version::record(&mut config.exe_records, &normalized, &hash);
    }
    let _ = state.save_config();
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.activity = ACTIVITY_UPDATED.into();
        update.updated_to = version.clone();
        update.message = format!("已回滚到 {normalized}");
        update.backups = apply::backups(&install);
        update.needs_shader_rebuild = true;
        update.installed_version = normalized.clone();
        update.installed_source = crate::version::SOURCE_RECORD.into();
        update.installed_hash = hash;
        update.modified_externally = false;
        update.version_uncertain = false;
        recompute(&mut update, &skipped);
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
        // Skipping only silences the prompt; the comparison text is untouched.
        update.skipped = true;
        update.message = format!("已跳过 v{normalized}（仅不再提示，状态仍按版本号比较）");
    }
    crate::logs::log_line(
        crate::install::resolve(&state.snapshot()).as_deref(),
        &format!("update: skipped v{normalized}"),
    );
    emit(app);
    Ok(())
}

/// Records the version the user picked for the executable that is on disk.
///
/// This is the recovery path for the case the hash check flags: `bin\larp.exe`
/// was replaced and nothing on disk says which release it came from.
pub fn calibrate_version(app: &AppHandle, version: &str) -> Result<(), String> {
    let state = state_of(app);
    let config = state.snapshot();
    let install = crate::install::resolve(&config).ok_or("没有可用的 LARPCITY 运行目录。")?;
    let Some(parsed) = crate::version::SemVer::parse(version) else {
        return Err(format!("不是有效的版本号：{version}"));
    };
    let normalized = parsed.as_tag();
    let hash = crate::version::exe_hash(&install);
    if hash.is_empty() {
        return Err("找不到 bin\\larp.exe，无法校准。".into());
    }
    let skipped = config.update.skipped.clone();
    {
        let mut guard = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        guard.installed_version = normalized.clone();
        crate::version::record(&mut guard.exe_records, &normalized, &hash);
    }
    state.save_config()?;
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.installed_version = normalized.clone();
        update.installed_source = crate::version::SOURCE_RECORD.into();
        update.installed_hash = hash;
        update.modified_externally = false;
        update.version_uncertain = false;
        update.message = format!("已校准为 {normalized}");
        recompute(&mut update, &skipped);
    }
    emit(app);
    crate::logs::log_line(
        Some(&install),
        &format!("update: calibrated installed version to {normalized}"),
    );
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

#[cfg(test)]
mod state_tests {
    use super::*;
    use crate::version::{RELATION_EQUAL, RELATION_NEWER, RELATION_OLDER, RELATION_UNKNOWN};

    fn state(installed: &str, latest: &str) -> UpdateState {
        let mut state = UpdateState::default();
        state.installed_version = installed.to_string();
        state.latest_version = latest.to_string();
        state
    }

    /// The updater applied v1.2.2 itself: config, hash record and state all say
    /// v1.2.2, so the comparison is equality — never a stored "up to date" flag.
    #[test]
    fn after_auto_apply_the_comparison_is_equal() {
        let mut state = state("v1.2.2", "v1.2.2");
        state.installed_source = crate::version::SOURCE_RECORD.into();
        recompute(&mut state, &[]);
        assert_eq!(state.relation, RELATION_EQUAL);
        assert!(!state.skipped);
    }

    /// The user replaced bin\larp.exe by hand: BUILD.txt caught up to v1.2.2, the
    /// hash moved, but the version is still known, so this is not "unknown".
    #[test]
    fn after_a_manual_update_the_version_is_known_and_equal() {
        let mut state = state("v1.2.2", "v1.2.2");
        state.installed_source = crate::version::SOURCE_MANIFEST.into();
        state.modified_externally = true;
        state.version_uncertain = false;
        recompute(&mut state, &[]);
        assert_eq!(state.relation, RELATION_EQUAL);
        assert!(!state.version_uncertain);
    }

    /// Skipping a version silences the prompt but must not change the text: the
    /// numbers still say a newer release exists.
    #[test]
    fn skipping_keeps_the_newer_relation() {
        let mut state = state("v1.1.12", "v1.2.2");
        recompute(&mut state, &["v1.2.2".to_string()]);
        assert_eq!(state.relation, RELATION_NEWER);
        assert!(state.skipped);
        // The same numbers without the skip entry produce the same relation.
        let mut reference = state.clone();
        recompute(&mut reference, &[]);
        assert_eq!(reference.relation, RELATION_NEWER);
        assert!(!reference.skipped);
    }

    #[test]
    fn an_unreadable_install_is_unknown() {
        let mut state = state("", "v1.2.2");
        state.version_uncertain = true;
        recompute(&mut state, &[]);
        assert_eq!(state.relation, RELATION_UNKNOWN);
    }

    #[test]
    fn a_local_build_ahead_of_the_release_is_older_relation() {
        let mut state = state("v1.10.0", "v1.9.0");
        recompute(&mut state, &[]);
        assert_eq!(state.relation, RELATION_OLDER);
    }

    #[test]
    fn skip_entries_compare_numerically() {
        let mut state = state("v1.1.12", "v1.2.2");
        recompute(&mut state, &["v1.2".to_string()]);
        // 1.2 != 1.2.2, so the entry does not match this release.
        assert!(!state.skipped);
        recompute(&mut state, &["v1.2.2".to_string()]);
        assert!(state.skipped);
    }
}
#[cfg(test)]
mod network_tests {
    use super::*;

    /// Live check against api.github.com. Ignored by default:
    /// `cargo test --lib -- --ignored`.
    #[tokio::test]
    #[ignore = "hits the network"]
    async fn live_list_selects_the_renamed_windows_asset() {
        let client = reqwest::Client::builder()
            .user_agent("Mistvithra-LARPCITY-Launcher-test")
            .build()
            .expect("client");
        let listing = github::list_releases(&client, "", "github")
            .await
            .expect("release listing");

        let (release, prerelease_only) =
            github::pick_for_channel(&listing.releases, "nvidia").expect("nvidia release");
        assert!(!prerelease_only, "the NVIDIA channel must resolve to a stable release");

        // v1.2.0 renamed the packages from `-windows-nvidia-` to plain `-windows-`;
        // the channel filter has to keep working after that.
        let order = crate::version::compare(&release.version, "1.2.0").expect("comparable");
        assert_ne!(order, std::cmp::Ordering::Less, "unexpected newest {}", release.version);

        let asset = pick_asset(&release, "nvidia", true, true).expect("nvidia asset");
        let lower = asset.name.to_ascii_lowercase();
        assert!(lower.contains("windows"), "asset name {}", asset.name);
        assert!(!lower.contains("amd"), "AMD asset picked for the NVIDIA channel: {}", asset.name);
        assert!(!lower.contains("linux"), "Linux asset picked for Windows: {}", asset.name);
        assert!(
            lower.contains("update") || lower.ends_with(".exe"),
            "expected the UPDATE package or an exe, got {}",
            asset.name
        );

        let summaries = github::summaries_for_channel(&listing.releases, "nvidia", 10);
        assert!(!summaries.is_empty(), "calibration list is empty");
        assert_eq!(summaries[0].version, release.version);

        // The exact state from the bug report: installed equals the newest release.
        let mut state = UpdateState::default();
        state.installed_version = release.version.clone();
        state.latest_version = release.version.clone();
        recompute(&mut state, &[]);
        assert_eq!(state.relation, crate::version::RELATION_EQUAL);
        assert!(!state.skipped);
    }
}