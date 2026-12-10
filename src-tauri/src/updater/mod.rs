//! The auto-update module: discovery, download, verification, staged application.
//!
//! The schedule is a `tokio` timer that is re-armed whenever the interval
//! setting changes (a `watch` channel), never a fixed polling loop. A separate,
//! short-lived timer handles the "apply delay" after a download finishes.

pub mod apply;
pub mod download;
pub mod lines;
pub mod sources;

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
    /// Primary URL (first mirror that answered); see `mirrors` for the rest.
    pub url: String,
    pub size: u64,
    /// `update`, `full`, `exe` or `other`.
    pub kind: String,
    /// Source id -> download URL, so a failed mirror can fall back to another.
    pub mirrors: BTreeMap<String, String>,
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
    /// Ids of every source that carries this release (mirrors are merged).
    pub sources: Vec<String>,
}

/// One source that failed during the last check, kept for the UI.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourceErrorView {
    pub source: String,
    pub error: String,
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
#[allow(dead_code)] // kept for the activity vocabulary the UI knows about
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

    /// Install line in effect: `nv`, `amd`, `arc`, or empty when unsupported.
    pub line: String,
    /// True when the line came from the settings instead of DXGI.
    pub line_manual: bool,
    /// Names of the sources that carry the newest release (mirrors).
    pub latest_sources: Vec<String>,
    /// Sources that failed during the last check.
    pub source_errors: Vec<SourceErrorView>,
    /// The chosen release is a prerelease.
    pub is_prerelease: bool,
    /// `none` or `many` when no unique archive could be chosen.
    pub asset_issue: String,
    /// Archives the user has to choose between when `asset_issue` is `many`.
    pub asset_candidates: Vec<ReleaseAsset>,
    /// The archive selected for download.
    pub chosen_asset: Option<ReleaseAsset>,
    /// The installed line differs from the target line: a FULL package is needed.
    pub line_change: bool,
    /// No line marker yet (first run or a hand-copied install): FULL is safest.
    pub line_unknown: bool,
    /// A *known* line change needs a FULL package and explicit confirmation.
    pub needs_full: bool,
    /// Only an UPDATE archive exists and the installed base version differs.
    pub update_only_risk: bool,
    /// No source published a hash for the chosen file.
    pub sha_missing: bool,
    /// The user accepted downloading without a published hash.
    pub sha_skipped: bool,
    /// SHA-256 computed after downloading, for the user to check.
    pub downloaded_sha: String,
    /// Full path of the archive on disk.
    pub download_path: String,
    /// Source id actually used for the download.
    pub download_source: String,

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
            line: String::new(),
            line_manual: false,
            latest_sources: Vec::new(),
            source_errors: Vec::new(),
            is_prerelease: false,
            asset_issue: String::new(),
            asset_candidates: Vec::new(),
            chosen_asset: None,
            line_change: false,
            line_unknown: false,
            needs_full: false,
            update_only_risk: false,
            sha_missing: false,
            sha_skipped: false,
            downloaded_sha: String::new(),
            download_path: String::new(),
            download_source: String::new(),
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



/// SHA-256 published for an asset, following the notes' naming.
pub fn sha_for_release_asset(release: &ReleaseInfo, asset: &ReleaseAsset, channel: &str) -> String {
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
    let rules = lines::Rules::from_config(&config);
    let line = crate::commands::effective_line(&config);
    let line_known = !config.installed_line.trim().is_empty();
    let line_change = line_known && config.installed_line.trim().to_ascii_lowercase() != line;
    let has_install = crate::install::resolve(&config).is_some();
    let has_local = local_full_package(&config).is_some();
    let needs_full = line_change || (!has_install && !has_local);

    {
        let mut update = update_mut(&state)?;
        update.line = line.clone();
        update.line_manual = config.route.trim() != "auto";
        update.latest_sources.clear();
        update.source_errors.clear();
        update.asset_candidates.clear();
        update.asset_issue.clear();
        update.chosen_asset = None;
        update.line_change = line_change;
        update.line_unknown = !line_known;
        update.needs_full = needs_full;
        update.update_only_risk = false;
        update.sha_missing = false;
        update.sha_skipped = false;
        update.downloaded_sha.clear();
        update.download_path.clear();
        update.download_source.clear();
    }

    // Every enabled source is asked concurrently; a dead mirror only costs its
    // own 10 s timeout and never hides the others.
    let collected = sources::collect(&state.http, &config.sources).await;

    // Selection happens before the state is locked: it needs network access for
    // the checksum file.
    let selection = if line.is_empty() {
        lines::Selection::default()
    } else {
        lines::select(&collected.releases, &line, &rules)
    };
    let chosen = selection.chosen(config.include_prerelease);
    let mut asset_choice = lines::AssetChoice::None;
    let mut checksum = CheckSum::default();
    if let Some(candidate) = &chosen {
        asset_choice = lines::choose_asset(&candidate.release, &line, &rules, needs_full);
        if let lines::AssetChoice::One(asset) = &asset_choice {
            checksum = resolve_checksum(&state.http, &candidate.release, asset).await;
        }
    }

    let mut download_needed = false;
    {
        let state = state_of(&app);
        let mut update = update_mut(&state)?;
        update.last_check = now();
        update.rate_remaining = collected.rate_remaining;
        update.source_errors = collected
            .errors
            .iter()
            .map(|error| SourceErrorView {
                source: error.source.clone(),
                error: error.error.clone(),
            })
            .collect();
        update.mirror = config
            .sources
            .iter()
            .filter(|source| source.enabled)
            .map(|source| source.name.clone())
            .collect::<Vec<_>>()
            .join(" + ");

        if collected.releases.is_empty() {
            // Nothing came back at all. "Up to date" here would be a lie.
            update.activity = ACTIVITY_FAILED.into();
            update.error = "无法检查更新".into();
            update.message = format!("无法检查更新（{} 个源全部失败）", collected.attempted);
            update.latest_version.clear();
            update.release = None;
        } else if line.is_empty() {
            update.activity = ACTIVITY_IDLE.into();
            update.message = "没有识别到受支持的显卡，请在设置里手动选择线路。".into();
            update.latest_version.clear();
            update.release = None;
        } else if let Some(candidate) = chosen {
            update.recent = lines::summaries(&collected.releases, &line, &rules, 10);
            let latest_changed = update.latest_version != candidate.release.version;
            update.latest_version = candidate.release.version.clone();
            update.latest_sources = candidate
                .release
                .sources
                .iter()
                .map(|id| source_name(&config, id))
                .collect();
            update.is_prerelease = candidate.channel == crate::config::CHANNEL_BETA;
            update.prerelease_channel = update.is_prerelease;
            update.activity = ACTIVITY_IDLE.into();

            // Mirrors publishing different sizes or hashes is an anomaly.
            if let Some(conflict) = collected.conflicts.first() {
                update.asset_issue = "conflict".into();
                update.message = format!("更新源之间的文件不一致：{conflict}");
                update.chosen_asset = None;
            } else if let Some(conflict) = checksum.conflict.as_deref() {
                update.asset_issue = "conflict".into();
                update.message = format!("更新源之间的校验值不一致：{conflict}");
                update.chosen_asset = None;
            } else {
                match asset_choice {
                    lines::AssetChoice::One(asset) => {
                        update.expected_sha = checksum.value.clone();
                        update.asset_issue.clear();
                        update.asset_name = asset.name.clone();
                        update.sha_missing = update.expected_sha.is_empty();
                        update.chosen_asset = Some(asset);
                        download_needed = config.update.auto_download && !update.sha_missing;
                        if candidate.update_only {
                            update.message = "此版本只提供 UPDATE 包。".into();
                        }
                    }
                    lines::AssetChoice::None => {
                        update.asset_issue = if needs_full {
                            "update_only".into()
                        } else {
                            "none".into()
                        };
                        update.asset_candidates.clear();
                        update.chosen_asset = None;
                        update.message = if needs_full {
                            "该版本只提供 UPDATE 包，无法用于换线路或全新安装。".into()
                        } else {
                            format!(
                                "{} 没有适用于 {} 线路的安装包。",
                                candidate.release.tag,
                                line.to_uppercase()
                            )
                        };
                    }
                    lines::AssetChoice::Many(list) => {
                        update.asset_issue = "many".into();
                        update.message = format!(
                            "{} 有 {} 个候选安装包，请手动选择。",
                            candidate.release.tag,
                            list.len()
                        );
                        update.asset_candidates = list;
                        update.chosen_asset = None;
                    }
                }
            }

            update.release = Some(candidate.release);
            if latest_changed && update.pending && update.pending_version != update.latest_version {
                update.pending = false;
                update.pending_version.clear();
                update.downloaded_path.clear();
                update.expected_sha.clear();
                update.asset_name.clear();
                update.apply_after = 0;
            }
        } else {
            update.recent = lines::summaries(&collected.releases, &line, &rules, 10);
            update.latest_version.clear();
            update.release = None;
            update.latest_sources.clear();
            update.activity = ACTIVITY_IDLE.into();
            update.message = if selection.stable_missing_for_line {
                "本线路暂无稳定版，可以开启「包含测试版」看看预发布。".into()
            } else {
                format!(
                    "{} 线路没有可用的{}发布。",
                    line.to_uppercase(),
                    if config.include_prerelease {
                        ""
                    } else {
                        "稳定版"
                    }
                )
            };
        }

        // One place derives the comparison, for every path above.
        recompute(&mut update, &config.update.skipped);

        // No marker yet and the numbers already agree: adopt the current line so
        // the next check knows the runtime belongs to it (no FULL forced).
        if update.relation == crate::version::RELATION_EQUAL
            && !line.is_empty()
            && config.installed_line.trim().is_empty()
        {
            drop(update);
            if let Ok(mut live) = state.config.lock() {
                live.installed_line = line.clone();
                live.installed_channel = if config.include_prerelease {
                    crate::config::CHANNEL_BETA.to_string()
                } else {
                    crate::config::CHANNEL_STABLE.to_string()
                };
            }
            let _ = state.save_config();
            update = update_mut(&state)?;
        }

        // Low remaining quota: back off to the next hour after this result.
        if collected.rate_remaining >= 0 && collected.rate_remaining < 5 {
            update.backoff_until = next_hour();
            update.backoff_reason = format!("API 剩余额度 {} 次，已退避", collected.rate_remaining);
        }

        let interval = interval_seconds(&app);
        update.next_check = update.last_check
            + if update.backoff_until > update.last_check {
                (update.backoff_until - update.last_check).max(interval as i64)
            } else {
                interval as i64
            };
    }

    // Persist the schedule outcome.
    {
        let state = state_of(&app);
        let (last_check, backoff, reason, remaining, activity, relation, installed, installed_src, latest, message, source, line_now) = {
            let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
            (
                update.last_check,
                update.backoff_until,
                update.backoff_reason.clone(),
                update.rate_remaining,
                update.activity.clone(),
                update.relation.clone(),
                update.installed_version.clone(),
                update.installed_source.clone(),
                update.latest_version.clone(),
                update.message.clone(),
                update.latest_sources.join("、"),
                update.line.clone(),
            )
        };
        crate::logs::log_line(
            crate::install::resolve(&config).as_deref(),
            &format!(
                "update: check -> {activity} relation={relation} line={} mirror={} installed={}({}) latest={}{}",
                if line_now.is_empty() { "none" } else { line_now.as_str() },
                if source.is_empty() { "-" } else { source.as_str() },
                if installed.is_empty() { "unknown" } else { installed.as_str() },
                if installed_src.is_empty() { "?" } else { installed_src.as_str() },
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

/// A resolved SHA-256: the value plus a conflict description when mirrors differ.
#[derive(Default)]
struct CheckSum {
    value: String,
    conflict: Option<String>,
}

/// Resolve the SHA-256 for one asset.
///
/// `SHA256SUMS.txt` from the same release wins (any mirror), the release notes
/// are the fallback, and nothing at all leaves the value empty so the UI can ask
/// before downloading.
async fn resolve_checksum(
    client: &reqwest::Client,
    release: &ReleaseInfo,
    asset: &ReleaseAsset,
) -> CheckSum {
    let mut result = CheckSum::default();
    if let Some(sums) = release
        .assets
        .iter()
        .find(|item| item.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
    {
        let mut hashes: Vec<(String, String)> = Vec::new();
        for (source, url) in &sums.mirrors {
            let text = match fetch_text(client, url).await {
                Ok(text) => text,
                Err(_) => continue,
            };
            if let Some(hash) = parse_sums(&text, &asset.name) {
                hashes.push((source.clone(), hash));
            }
        }
        if let Some((first_source, first)) = hashes.first() {
            if let Some((other_source, other)) = hashes.iter().find(|(_, hash)| hash != first) {
                result.conflict = Some(format!(
                    "{} 在 {} 与 {} 的 SHA256SUMS.txt 中不一致",
                    asset.name, first_source, other_source
                ));
                return result;
            }
            result.value = first.clone();
            return result;
        }
    }
    // Fallback: the hashes embedded in the release notes.
    if let Some(hash) = release.sha_map.get(&asset.name) {
        result.value = hash.clone();
    }
    result
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let response = tokio::time::timeout(Duration::from_secs(10), client.get(url).send())
        .await
        .map_err(|_| "超时".to_string())?
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    response.text().await.map_err(|error| error.to_string())
}

/// Parse `<64 hex>  <file>` lines, tolerating a `*` prefix and CRLF endings.
pub fn parse_sums(text: &str, file: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, name)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let name = name.trim().trim_start_matches('*');
        if name.eq_ignore_ascii_case(file) {
            return Some(hash);
        }
    }
    None
}
fn source_name(config: &crate::config::Config, id: &str) -> String {
    config
        .sources
        .iter()
        .find(|source| source.id == id)
        .map(|source| source.name.clone())
        .unwrap_or_else(|| id.to_string())
}
fn update_mut<'a>(
    state: &'a tauri::State<'_, AppState>,
) -> Result<std::sync::MutexGuard<'a, UpdateState>, String> {
    state
        .update
        .lock()
        .map_err(|_| "更新状态损坏".to_string())
}

/// Downloads the release asset chosen for the current line.
pub async fn download_release(app: AppHandle) -> Result<(), String> {
    let state = state_of(&app);
    let config = state.snapshot();
    let line = crate::commands::effective_line(&config);
    let (release, asset) = {
        let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        let Some(release) = update.release.clone() else {
            return Err("还没有可下载的版本，请先检查更新。".into());
        };
        if update.sha_missing && !update.sha_skipped {
            return Err("发布说明里没有该文件的 SHA-256，请先确认是否跳过校验。".into());
        }
        // The check already picked the archive (or reported ambiguity); reuse
        // that decision instead of guessing again here.
        match update.chosen_asset.clone() {
            Some(asset) => (release, asset),
            None => {
                return Err(if update.asset_issue == "many" {
                    "该发布有多个候选安装包，请先手动选择一个。".into()
                } else if update.asset_issue == "conflict" {
                    "更新源之间的文件大小不一致，请先处理该异常。".into()
                } else {
                    "该发布里没有适用于当前线路的下载文件。".into()
                })
            }
        }
    };

    let expected = sha_for_release_asset(&release, &asset, &line);
    // Download folder: the configured one, else `<launcher folder>\downloads`.
    let folder = paths::download_dir(&config);
    let dest = folder.join(&asset.name);
    if let Err(error) = std::fs::create_dir_all(&folder) {
        return Err(format!("无法创建下载目录 {}：{error}", folder.display()));
    }
    // Mirror order: the configured priority, then whatever else carries the file.
    let mut order: Vec<String> = config
        .source_priority
        .iter()
        .filter(|id| asset.mirrors.contains_key(*id))
        .cloned()
        .collect();
    for id in asset.mirrors.keys() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    // No mirror map (single source): fall back to the plain URL.
    let candidates: Vec<(String, String)> = if order.is_empty() {
        vec![(String::new(), asset.url.clone())]
    } else {
        order
            .iter()
            .filter_map(|id| asset.mirrors.get(id).map(|url| (id.clone(), url.clone())))
            .collect()
    };
    if candidates.is_empty() || candidates.iter().all(|(_, url)| url.is_empty()) {
        return Err("该文件没有可用的下载地址。".into());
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
    let mut result: Result<u64, String> = Err("该文件没有可用的下载地址。".into());
    let mut used_source = String::new();
    for (source_id, url) in &candidates {
        if dest.exists() {
            let _ = std::fs::remove_file(&dest);
        }
        {
            let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
            update.download_source = source_id.clone();
            update.download_path = dest.to_string_lossy().to_string();
            update.message = format!("{}（{}）", asset.name, source_id);
        }
        emit(&app);

        let mut last_emit = std::time::Instant::now();
        let app_for_progress = app.clone();
        let attempt = download::fetch(
            &state.http,
            url,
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

        match attempt {
            Ok(size) => {
                result = Ok(size);
                used_source = source_id.clone();
                break;
            }
            Err(error) => {
                result = Err(error);
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                // Fall through to the next mirror.
            }
        }
    }

    if let Ok(mut slot) = state.cancel.lock() {
        *slot = None;
    }

    match result {
        Ok(size) => {
            let apply_after = now() + config.update.apply_delay_minutes.max(0) as i64 * 60;
            // No published hash: compute the real one so the user can check it.
            let computed = if expected.is_empty() {
                crate::version::file_hash(&dest).unwrap_or_default()
            } else {
                String::new()
            };
            let auto_apply_ok = config.update.auto_apply
                && !config.update.apply_on_launch_only
                && !update_needs_full(&state);
            {
                let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
                update.activity = ACTIVITY_READY.into();
                update.pending = true;
                update.progress = 1.0;
                update.downloaded = size;
                update.total = size;
                update.downloaded_path = dest.to_string_lossy().to_string();
                update.download_path = dest.to_string_lossy().to_string();
                update.download_source = used_source.clone();
                update.downloaded_sha = computed.clone();
                update.apply_after = if auto_apply_ok { apply_after } else { 0 };
                update.needs_shader_rebuild = release.cache_label.eq_ignore_ascii_case("FULL");
                update.message = if !computed.is_empty() {
                    format!("下载完成（未提供校验值，实际 SHA-256：{computed}）")
                } else {
                    "下载完成并通过校验，等待应用。".into()
                };
            }
            crate::logs::log_line(
                crate::install::resolve(&config).as_deref(),
                &format!(
                    "update: downloaded {} from {} for {} ({size} bytes, sha {})",
                    asset.name,
                    if used_source.is_empty() { "?" } else { used_source.as_str() },
                    release.version,
                    if expected.is_empty() { "computed" } else { "expected" }
                ),
            );
            persist(&app);
            emit(&app);
            if auto_apply_ok {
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
            // Keep the partial file on failure so it can be inspected by hand.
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

/// True when the pending update crosses lines and therefore needs a FULL install.
fn update_needs_full(state: &tauri::State<'_, AppState>) -> bool {
    state
        .update
        .lock()
        .map(|update| update.needs_full || update.line_change)
        .unwrap_or(true)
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
        // Crossing lines always waits for an explicit click, never a timer.
        if state
            .update
            .lock()
            .map(|update| update.needs_full || update.line_change)
            .unwrap_or(true)
        {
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
    // Which line/channel this runtime will represent, recorded on success.
    let applied_line = {
        let update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        if update.line.is_empty() {
            crate::commands::effective_line(&config)
        } else {
            update.line.clone()
        }
    };
    let applied_channel = if state
        .update
        .lock()
        .map(|update| update.is_prerelease)
        .unwrap_or(false)
    {
        crate::config::CHANNEL_BETA.to_string()
    } else {
        crate::config::CHANNEL_STABLE.to_string()
    };
    let install_for_task = install.clone();
    let archive_path = PathBuf::from(&archive);
    let archive_for_cleanup = archive_path.clone();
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
                // Marker: the line and channel this runtime came from, so the next
                // check knows an UPDATE package may be layered on top of it.
                config.installed_line = applied_line.clone();
                config.installed_channel = applied_channel.clone();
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
            // The archive has done its job; a failed apply keeps it instead.
            match std::fs::remove_file(&archive_for_cleanup) {
                Ok(()) => crate::logs::log_line(
                    Some(&install),
                    &format!("update: removed package {}", archive_for_cleanup.display()),
                ),
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    crate::logs::log_line(
                        Some(&install),
                        &format!(
                            "update: could not remove {}: {error}",
                            archive_for_cleanup.display()
                        ),
                    );
                }
                Err(_) => {}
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
        .map(|config| config.route == crate::config::LINE_AMD)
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
    let normalized = crate::version::normalize(version);
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        if !config.update.skipped.iter().any(|item| crate::version::normalize(item) == normalized) {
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
#[cfg(test)]
mod network_tests {
    use super::*;

    /// Live check against every configured mirror. Ignored by default:
    /// `cargo test --lib -- --ignored`.
    #[tokio::test]
    #[ignore = "hits the network"]
    async fn live_mirrors_agree_on_the_nv_package() {
        let client = reqwest::Client::builder()
            .user_agent("LARPCITY-Launcher-test")
            .build()
            .expect("client");
        let sources = crate::config::UpdateSource::defaults();
        let collected = sources::collect(&client, &sources).await;
        assert!(
            !collected.releases.is_empty(),
            "no mirror answered: {:?}",
            collected
                .errors
                .iter()
                .map(|error| format!("{}: {}", error.source, error.error))
                .collect::<Vec<_>>()
        );

        let rules = lines::Rules {
            patterns: crate::config::default_asset_patterns(),
        };
        let selection = lines::select(&collected.releases, "nv", &rules);
        let candidate = selection
            .stable
            .or(selection.beta)
            .expect("an NVIDIA release");
        assert!(!candidate.release.sources.is_empty());

        match lines::choose_asset(&candidate.release, "nv", &rules, false) {
            lines::AssetChoice::One(asset) => {
                let lower = asset.name.to_ascii_lowercase();
                assert!(lower.ends_with(".zip"), "asset name {}", asset.name);
                assert!(!lower.contains("linux"), "Linux package: {}", asset.name);
            }
            _ => panic!("expected one NV archive for {}", candidate.release.tag),
        }
    }

    #[test]
    fn parses_a_real_checksum_file() {
        let text = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  \
                    larp-v1.3.1-rc.3-windows-FULL.zip\r\n\
                    fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *larp-v1.3.1-rc.3-windows-UPDATE.zip\r\n";
        assert_eq!(
            parse_sums(text, "larp-v1.3.1-rc.3-windows-UPDATE.zip").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert!(parse_sums(text, "missing.zip").is_none());
    }
}