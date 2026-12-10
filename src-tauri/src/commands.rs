//! The Tauri command surface: everything the React frontend can call.

use crate::cache::CacheStats;
use crate::components::{self, ComponentStatus};
use crate::config::{Config, RunRecord};
use crate::envs::{EnvSpec, ENV_SPECS};
use crate::hardware::{self, HardwareInfo};
use crate::ini::{self, IniDoc, IniUpdate};
use crate::install;
use crate::launcher;
use crate::logs::{self, ZipResult};
use crate::nv::{self, NvStatus};
use crate::paths::{self, InstallCandidate};
use crate::setup;
use crate::state::AppState;
use crate::sys;
use crate::updater::{self, UpdateState};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Recommendations {
    pub console: String,
    pub budget: String,
    pub heap_mb: u32,
    pub vram_mb: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstallInfo {
    pub path: String,
    pub valid: bool,
    pub missing: Vec<String>,
    pub build_label: String,
    pub data_dir: String,
    pub cache_dir: String,
    pub default_data_dir: String,
    pub default_cache_dir: String,
    pub data_custom: bool,
    pub cache_custom: bool,
    pub shaders_files: u64,
    pub shaders_ready: bool,
    pub logs_dir: String,
    pub saves_dir: String,
    pub saves_files: u64,
    pub saves_bytes: u64,
    pub data_files: u64,
    pub game_exe: String,
    pub game_exe_present: bool,
    pub options_path: String,
    pub settings_path: String,
    pub controls_path: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub config: Config,
    pub app_version: String,
    pub config_path: String,
    pub app_dir: String,
    pub scan_root: String,
    pub installs: Vec<InstallCandidate>,
    pub install: Option<InstallInfo>,
    pub hardware: HardwareInfo,
    pub recommendations: Recommendations,
    pub components: Vec<ComponentStatus>,
    pub cache: CacheStats,
    pub nv: NvStatus,
    pub last_run: Option<RunRecord>,
    pub game_running: bool,
    pub update: UpdateState,
    pub env_specs: Vec<EnvSpec>,
    pub local_package: String,
    pub logs_zip: String,
    pub platform: String,
    pub elevated: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchReport {
    pub pid: u32,
    pub console: String,
    pub budget: String,
    pub applied_update: bool,
    pub warning: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub running: bool,
    pub pid: Option<u32>,
    pub started_at: i64,
    pub last_run: Option<RunRecord>,
    /// Title of the game window, e.g. `LarpCity v1.2.3`, when it is visible.
    pub window_title: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpaceInfo {
    pub path: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub filesystem: String,
    pub kind: String,
    pub ntfs_ok: bool,
    pub message: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MigrateOutcome {
    pub ok: bool,
    pub message: String,
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub source_files: u64,
    pub source_bytes: u64,
    pub verified: bool,
    pub old_dir: String,
    pub can_delete_old: bool,
}

fn install_of(config: &Config) -> Option<PathBuf> {
    install::resolve(config)
}

fn install_info(config: &Config, _hardware: &HardwareInfo) -> Option<InstallInfo> {
    let dir = install_of(config)?;
    let missing = paths::missing_files(&dir);
    let data = paths::data_dir(config, &dir);
    let cache = paths::cache_dir(config, &dir);
    let saves_root = paths::saves_root(&data, &config.game_id);
    let (saves_files, saves_bytes) = sys::dir_usage(&saves_root);
    let (data_files, _) = sys::dir_usage(&data);
    let game = install::game_exe(Path::new(config.game_dir.trim()));
    Some(InstallInfo {
        path: dir.to_string_lossy().to_string(),
        valid: missing.is_empty(),
        missing,
        build_label: install::read_build_label(&dir).unwrap_or_default(),
        data_dir: data.to_string_lossy().to_string(),
        cache_dir: cache.to_string_lossy().to_string(),
        default_data_dir: paths::default_data_dir(&dir).to_string_lossy().to_string(),
        default_cache_dir: paths::default_cache_dir(&dir).to_string_lossy().to_string(),
        data_custom: !config.data_dir.trim().is_empty(),
        cache_custom: !config.cache_dir.trim().is_empty(),
        shaders_files: sys::dir_usage(&dir.join("bin").join("shader-replace")).0,
        shaders_ready: dir.join("bin").join("shader-replace").is_dir(),
        logs_dir: logs::logs_dir(&dir).to_string_lossy().to_string(),
        saves_dir: saves_root.to_string_lossy().to_string(),
        saves_files,
        saves_bytes,
        data_files,
        game_exe: game.to_string_lossy().to_string(),
        game_exe_present: game.is_file(),
        options_path: dir.join("options.ini").to_string_lossy().to_string(),
        settings_path: data
            .join(&config.game_id)
            .join("settings.ini")
            .to_string_lossy()
            .to_string(),
        controls_path: dir.join("controls.ini").to_string_lossy().to_string(),
    })
}

fn recommendations(config: &Config, hardware: &HardwareInfo) -> Recommendations {
    let vram = hardware.primary.as_ref().map(|gpu| gpu.vram_mb).unwrap_or(0);
    let _ = config;
    Recommendations {
        console: hardware::recommended_console(vram).to_string(),
        budget: hardware::recommended_stream_budget(vram).to_string(),
        heap_mb: hardware::recommended_heap_mb(vram),
        vram_mb: vram,
    }
}

fn local_package(config: &Config) -> String {
    let root = paths::scan_root(config);
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".zip") && name.contains("larp") && name.contains("full") {
                return entry.path().to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

fn newest_log_zip(install: Option<&Path>) -> String {
    let Some(install) = install else {
        return String::new();
    };
    let dir = logs::logs_dir(install);
    let mut best: Option<(String, std::time::SystemTime)> = None;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("larp-logs-") && name.ends_with(".zip") {
                let modified = entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if best.as_ref().is_none_or(|(_, current)| modified > *current) {
                    best = Some((entry.path().to_string_lossy().to_string(), modified));
                }
            }
        }
    }
    best.map(|(path, _)| path).unwrap_or_default()
}

fn bootstrap_payload(_app: &AppHandle, state: &State<'_, AppState>) -> Bootstrap {
    let config = state.snapshot();
    let hardware = state
        .hardware
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let install_path = install_of(&config);
    let install_info = install_info(&config, &hardware);
    let scan_root = paths::scan_root(&config);
    let installs = paths::scan_installs(&scan_root);
    let cache_path = paths::cache_dir(&config, install_path.as_deref().unwrap_or(Path::new(".")));
    let cache = crate::cache::stats(&cache_path);
    let nv_status = match install_path {
        Some(ref dir) => nv::query(dir),
        None => NvStatus::default(),
    };
    let components = components::all_status(&config, install_path.as_deref());
    let update = state.update.lock().map(|guard| guard.clone()).unwrap_or_default();
    let game_running = launcher::is_game_running();
    Bootstrap {
        app_version: APP_VERSION.to_string(),
        config_path: state.config_path.to_string_lossy().to_string(),
        app_dir: paths::app_dir().to_string_lossy().to_string(),
        scan_root: scan_root.to_string_lossy().to_string(),
        installs,
        install: install_info,
        recommendations: recommendations(&config, &hardware),
        components,
        cache,
        nv: nv_status,
        last_run: config.last_run.clone(),
        game_running,
        update,
        env_specs: ENV_SPECS.to_vec(),
        local_package: local_package(&config),
        logs_zip: newest_log_zip(install_path.as_deref()),
        platform: hardware.os.clone(),
        elevated: sys::is_elevated(),
        hardware,
        config,
    }
}

fn emit_bootstrap(app: &AppHandle) {
    // The frontend re-reads on demand; this only nudges windows that are idle.
    let _ = app.emit("bootstrap:stale", ());
}

/// Stores the run record for a launch that outlives this process.
fn record_early_exit(app: &AppHandle, record: RunRecord) {
    let state = app.state::<AppState>();
    if let Ok(mut config) = state.config.lock() {
        config.last_run = Some(record);
    }
    let _ = state.save_config();
}

/// The line the launcher should install for, honouring a manual override.
///
/// `auto` asks DXGI which adapter will render the game; a manual choice wins so
/// a user can pick a line the launcher cannot detect (e.g. an unsupported GPU).
pub fn effective_line(config: &Config) -> String {
    let route = config.route.trim().to_ascii_lowercase();
    if route == "nv" || route == "amd" || route == "arc" {
        return route;
    }
    crate::gpu::detect_line().unwrap_or_default().to_string()
}

/// Merges an exit code left behind by the detached watcher.
fn consume_pending_exit(config: &mut Config) -> bool {
    let marker = paths::app_dir().join("pending-exit.json");
    let Ok(text) = std::fs::read_to_string(&marker) else {
        return false;
    };
    let _ = std::fs::remove_file(&marker);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let Some(code) = value.get("exitCode").and_then(|v| v.as_i64()) else {
        return false;
    };
    let started = value.get("startedAt").and_then(|v| v.as_i64()).unwrap_or(0);
    let ended = value.get("endedAt").and_then(|v| v.as_i64()).unwrap_or_else(|| chrono::Local::now().timestamp());
    if config.last_run.as_ref().is_some_and(|run| run.started_at != started) {
        return false;
    }
    let game_id = config.game_id.clone();
    let data = install::resolve(config)
        .map(|dir| paths::data_dir(config, &dir))
        .unwrap_or_default();
    let crash_offset = logs::crash_offset(&data, &game_id);
    if let Some(run) = config.last_run.as_mut() {
        run.exit_code = code as i32;
        run.hex = format!("0x{:08X}", code as u32);
        run.ended_at = ended;
        run.closed_early = false;
        if !crash_offset.is_empty() {
            run.crash_offset = crash_offset;
        }
    }
    true
}

#[tauri::command]
pub fn bootstrap(app: AppHandle, state: State<'_, AppState>) -> Result<Bootstrap, String> {
    // Re-read bin\larp.exe first: a manual replacement must be visible in the
    // very payload this command returns.
    updater::sync_identity(&app);
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        let mut dirty = false;
        if consume_pending_exit(&mut config) {
            dirty = true;
        }
        if config.install_dir.trim().is_empty() {
            if let Some(dir) = install::resolve(&config) {
                config.install_dir = dir.to_string_lossy().to_string();
                dirty = true;
            }
        }
        if dirty {
            drop(config);
            let _ = state.save_config();
        }
    }
    let mut payload = bootstrap_payload(&app, &state);
    {
        let config = state.snapshot();
        payload.config = config;
    }
    Ok(payload)
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> Result<Bootstrap, String> {
    let mut next = config;
    next.schema_version = crate::config::SCHEMA_VERSION;
    {
        let mut hardware = state.hardware.lock().map_err(|_| "硬件状态损坏".to_string())?;
        *hardware = hardware::detect();
    }
    let settings_changed;
    {
        let mut current = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        settings_changed = current.update.interval_minutes != next.update.interval_minutes
            || current.update.check_on_startup != next.update.check_on_startup
            || current.update.apply_delay_minutes != next.update.apply_delay_minutes
            || current.update.auto_download != next.update.auto_download
            || current.update.auto_apply != next.update.auto_apply
            || current.update.mirror != next.update.mirror;
        // Preserved by the backend only.
        next.installed_version = current.installed_version.clone();
        // Hash records are written by the backend only.
        next.exe_records = current.exe_records.clone();
        next.update.etag = current.update.etag.clone();
        next.update.last_check = current.update.last_check;
        next.update.rate_remaining = current.update.rate_remaining;
        next.update.skipped = if next.update.skipped.is_empty() {
            current.update.skipped.clone()
        } else {
            next.update.skipped.clone()
        };
        next.last_run = current.last_run.clone();
        *current = next;
    }
    state.save_config()?;
    if settings_changed {
        state.bump_settings();
    }
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn scan_installs(state: State<'_, AppState>, root: Option<String>) -> Result<Vec<InstallCandidate>, String> {
    let config = state.snapshot();
    let dir = match root {
        Some(value) if !value.trim().is_empty() => PathBuf::from(value),
        _ => paths::scan_root(&config),
    };
    Ok(paths::scan_installs(&dir))
}

#[tauri::command]
pub fn choose_install(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Bootstrap, String> {
    let dir = PathBuf::from(path.trim());
    if !dir.is_dir() {
        return Err("所选目录不存在。".into());
    }
    let missing = paths::missing_files(&dir);
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.install_dir = dir.to_string_lossy().to_string();
        if !missing.is_empty() {
            // Keep it selected so the UI can show exactly what is missing.
            drop(config);
            state.save_config()?;
            emit_bootstrap(&app);
            return Ok(bootstrap_payload(&app, &state));
        }
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn set_game_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Bootstrap, String> {
    let dir = PathBuf::from(path.trim());
    if !dir.is_dir() {
        return Err("游戏目录不存在。".into());
    }
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.game_dir = dir.to_string_lossy().to_string();
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn set_scan_root(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Bootstrap, String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        let trimmed = path.trim();
        config.scan_root = if trimmed.is_empty() {
            String::new()
        } else {
            PathBuf::from(trimmed).to_string_lossy().to_string()
        };
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn refresh_hardware(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Bootstrap, String> {
    {
        let mut hardware = state.hardware.lock().map_err(|_| "硬件状态损坏".to_string())?;
        *hardware = hardware::detect();
    }
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn nv_set(app: AppHandle, state: State<'_, AppState>, mb: u32) -> Result<Bootstrap, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    nv::set_mb(&dir, mb)?;
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.nv_heap_mb = mb;
    }
    let _ = state.save_config();
    logs::log_line(Some(&dir), &format!("nv-profile --mb {mb}"));
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn nv_remove(app: AppHandle, state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    nv::remove(&dir)?;
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.nv_heap_mb = 0;
    }
    let _ = state.save_config();
    logs::log_line(Some(&dir), "nv-profile --remove");
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    Ok(crate::cache::stats(&paths::cache_dir(&config, &dir)))
}

#[tauri::command]
pub fn cache_clear(
    app: AppHandle,
    state: State<'_, AppState>,
    full: bool,
) -> Result<Bootstrap, String> {
    if launcher::is_game_running() {
        return Err("游戏正在运行，无法清理缓存。".into());
    }
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let cache = paths::cache_dir(&config, &dir);
    if full {
        crate::cache::clear_all(&cache)?;
    } else {
        crate::cache::clear_clearable(&cache)?;
    }
    logs::log_line(
        Some(&dir),
        &format!("cache cleared ({})", if full { "all" } else { "kept pipelines" }),
    );
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.needs_cache_clear = false;
    }
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Size of the NVIDIA driver's DX shader cache on the system drive.
#[tauri::command]
pub fn nvidia_cache_info() -> Result<crate::cache::CacheStats, String> {
    Ok(crate::cache::nvidia_dx_stats())
}

/// Empties the NVIDIA driver's DX shader cache; it rebuilds itself while playing.
#[tauri::command]
pub fn nvidia_cache_clear(state: State<'_, AppState>) -> Result<crate::cache::CacheStats, String> {
    if launcher::is_game_running() {
        return Err("游戏正在运行，无法清理缓存。".into());
    }
    let before = crate::cache::nvidia_dx_stats();
    let removed = crate::cache::clear_nvidia_dx_cache()?;
    let config = state.snapshot();
    logs::log_line(
        install_of(&config).as_deref(),
        &format!(
            "nvidia dx cache cleared: {removed} entries, {} files / {} bytes",
            before.total_files, before.total_bytes
        ),
    );
    Ok(crate::cache::nvidia_dx_stats())
}

#[tauri::command]
pub fn components_status(
    state: State<'_, AppState>,
) -> Result<Vec<ComponentStatus>, String> {
    let config = state.snapshot();
    Ok(components::all_status(&config, install_of(&config).as_deref()))
}

#[tauri::command]
pub async fn component_install(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
) -> Result<Bootstrap, String> {
    let spec = components::spec(&kind).ok_or("未知的组件。")?;
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let target = components::target_dir(&config, &dir, spec);
    let scratch = paths::scratch_dir().join("components");
    let handle = app.clone();
    let label = spec.title.to_string();
    let result = components::install(
        &state.http,
        spec,
        &target,
        &scratch,
        move |message, fraction| {
            let _ = handle.emit(
                "component:progress",
                serde_json::json!({ "kind": kind, "message": message, "progress": fraction }),
            );
        },
    )
    .await;
    match result {
        Ok(files) => {
            logs::log_line(Some(&dir), &format!("component {label}: installed {files:?}"));
            emit_bootstrap(&app);
            Ok(bootstrap_payload(&app, &state))
        }
        Err(error) => {
            logs::log_line(Some(&dir), &format!("component {label}: {error}"));
            Err(error)
        }
    }
}

#[tauri::command]
pub fn component_from_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    source: String,
) -> Result<Bootstrap, String> {
    let spec = components::spec(&kind).ok_or("未知的组件。")?;
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let target = components::target_dir(&config, &dir, spec);
    let files = components::install_from_dir(spec, &target, Path::new(source.trim()))?;
    logs::log_line(Some(&dir), &format!("component {}: copied {files:?}", spec.kind));
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn component_set_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    path: String,
) -> Result<Bootstrap, String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        if path.trim().is_empty() {
            config.component_dirs.remove(&kind);
        } else {
            config.component_dirs.insert(kind, path.trim().to_string());
        }
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    let target = path.trim();
    if target.is_empty() {
        return Err("路径为空。".into());
    }
    if !Path::new(target).exists() {
        return Err(format!("路径不存在：{target}"));
    }
    std::process::Command::new("explorer.exe")
        .arg(target)
        .spawn()
        .map_err(|e| format!("无法打开资源管理器：{e}"))?;
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("无法打开链接：{e}"))
}

#[tauri::command]
pub fn space_info(path: String) -> Result<SpaceInfo, String> {
    let dir = PathBuf::from(path.trim());
    let probe = if dir.exists() { dir.clone() } else { dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("C:\\")) };
    let (free, total) = sys::disk_space(&probe).unwrap_or((0, 0));
    let (filesystem, kind) = sys::volume_kind(&probe).unwrap_or_default();
    let ntfs_ok = sys::check_local_ntfs(&probe).is_ok();
    let message = match sys::check_local_ntfs(&probe) {
        Ok(()) => "目标卷可用于目录联接。".to_string(),
        Err(error) => error,
    };
    Ok(SpaceInfo {
        path: dir.to_string_lossy().to_string(),
        free_bytes: free,
        total_bytes: total,
        filesystem,
        kind,
        ntfs_ok,
        message,
    })
}

fn copy_tree(from: &Path, to: &Path) -> Result<(u64, u64), String> {
    if !from.is_dir() {
        return Ok((0, 0));
    }
    std::fs::create_dir_all(to).map_err(|e| format!("创建目标目录失败：{e}"))?;
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![from.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let relative = dir.strip_prefix(from).unwrap_or(Path::new(""));
        let target_dir = to.join(relative);
        std::fs::create_dir_all(&target_dir).map_err(|e| format!("创建目标目录失败：{e}"))?;
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("读取源目录失败：{e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if meta.is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else {
                let name = entry.file_name();
                let target = target_dir.join(&name);
                std::fs::copy(&path, &target).map_err(|e| format!("复制失败：{e}"))?;
                files += 1;
                bytes += meta.len();
            }
        }
    }
    Ok((files, bytes))
}

fn empty_or_missing(dir: &Path) -> bool {
    if !dir.exists() {
        return true;
    }
    std::fs::read_dir(dir)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
fn move_directory(
    state: &State<'_, AppState>,
    kind: &str,
    target: PathBuf,
    migrate: bool,
) -> Result<MigrateOutcome, String> {
    if launcher::is_game_running() {
        return Err("游戏正在运行，无法更换目录。请先退出游戏。".into());
    }
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let current = if kind == "data" {
        paths::data_dir(&config, &dir)
    } else {
        paths::cache_dir(&config, &dir)
    };
    if target == current {
        return Ok(MigrateOutcome {
            ok: true,
            message: "目录未改变。".into(),
            ..Default::default()
        });
    }
    sys::check_local_ntfs(&target)?;
    if !empty_or_missing(&target) {
        return Err("目标目录不为空。请选择一个空文件夹，以免与已有文件混在一起。".into());
    }
    let (source_files, source_bytes) = sys::dir_usage(&current);
    if migrate {
        let (free, _) = sys::disk_space(&target).ok_or("无法读取目标磁盘剩余空间。")?;
        if free < source_bytes + 64 * 1024 * 1024 {
            return Err(format!(
                "目标磁盘剩余空间不足：需要约 {}，可用 {}。",
                format_bytes(source_bytes + 64 * 1024 * 1024),
                format_bytes(free)
            ));
        }
    }

    let mut copied = (0u64, 0u64);
    let mut verified = true;
    if migrate {
        copied = copy_tree(&current, &target)?;
        let (target_files, target_bytes) = sys::dir_usage(&target);
        verified = target_files >= source_files && target_bytes >= source_bytes;
        if !verified {
            return Err(format!(
                "复制校验失败：源 {} 个文件 / {}，目标 {} 个文件 / {}。已保留原目录。",
                source_files,
                format_bytes(source_bytes),
                target_files,
                format_bytes(target_bytes)
            ));
        }
    }
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        if kind == "data" {
            config.data_dir = target.to_string_lossy().to_string();
        } else {
            config.cache_dir = target.to_string_lossy().to_string();
        }
    }
    state.save_config()?;
    if let Ok(mut slot) = state.migrated_from.lock() {
        *slot = Some(current.clone());
    }
    Ok(MigrateOutcome {
        ok: true,
        message: if migrate {
            "已迁移并校验通过。".into()
        } else {
            "已切换到新目录（未迁移旧文件）。".into()
        },
        copied_files: copied.0,
        copied_bytes: copied.1,
        source_files,
        source_bytes,
        verified,
        old_dir: current.to_string_lossy().to_string(),
        can_delete_old: migrate && current.exists(),
    })
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

#[tauri::command]
pub fn move_data_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    migrate: bool,
) -> Result<MigrateOutcome, String> {
    let outcome = move_directory(&state, "data", PathBuf::from(path.trim()), migrate)?;
    emit_bootstrap(&app);
    Ok(outcome)
}

#[tauri::command]
pub fn move_cache_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    migrate: bool,
) -> Result<MigrateOutcome, String> {
    let outcome = move_directory(&state, "cache", PathBuf::from(path.trim()), migrate)?;
    emit_bootstrap(&app);
    Ok(outcome)
}

#[tauri::command]
pub fn reset_dir(app: AppHandle, state: State<'_, AppState>, kind: String) -> Result<Bootstrap, String> {
    if launcher::is_game_running() {
        return Err("游戏正在运行，无法更换目录。".into());
    }
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        if kind == "data" {
            config.data_dir.clear();
        } else if kind == "cache" {
            config.cache_dir.clear();
        }
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn delete_old_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Bootstrap, String> {
    let requested = PathBuf::from(path.trim());
    let allowed = state
        .migrated_from
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    match allowed {
        Some(old) if old == requested => {}
        _ => return Err("只能删除刚刚迁移走的旧目录。".into()),
    }
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let data = paths::data_dir(&config, &dir);
    let cache = paths::cache_dir(&config, &dir);
    if requested == data || requested == cache {
        return Err("旧目录与当前目录相同，已跳过删除。".into());
    }
    std::fs::remove_dir_all(&requested).map_err(|e| format!("删除旧目录失败：{e}"))?;
    if let Ok(mut slot) = state.migrated_from.lock() {
        *slot = None;
    }
    logs::log_line(Some(&dir), &format!("removed old folder {}", requested.display()));
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LaunchReport, String> {
    if launcher::is_game_running() {
        return Err("游戏已经在运行。".into());
    }
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择有效且完整的 LARPCITY 运行目录。")?;
    let missing = paths::missing_files(&dir);
    if !missing.is_empty() {
        return Err(format!("运行目录缺少：{}", missing.join("、")));
    }
    if !install::game_exe(Path::new(config.game_dir.trim())).is_file() {
        return Err(format!(
            "游戏目录里找不到 game_scarlett_master.exe：{}",
            config.game_dir
        ));
    }

    let mut applied_update = false;
    let mut warning = String::new();
    let pending = state
        .update
        .lock()
        .map(|update| update.pending)
        .unwrap_or(false);
    if pending && config.update.apply_on_launch_only {
        match updater::apply_now(app.clone(), true).await {
            Ok(_) => applied_update = true,
            Err(error) => warning = format!("更新未应用：{error}"),
        }
    }
    if launcher::is_game_running() {
        return Err("游戏已经在运行。".into());
    }

    let hardware = state
        .hardware
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let vram = hardware.primary.as_ref().map(|gpu| gpu.vram_mb).unwrap_or(0);
    let plan = launcher::build_plan(&config, &dir, vram)?;
    let console = plan.console.clone();
    let budget = plan.budget.clone();
    let child = launcher::spawn(&plan)?;
    let pid = child.id();
    let started_at = chrono::Local::now().timestamp();
    {
        let mut runtime = state.runtime.lock().map_err(|_| "运行状态损坏".to_string())?;
        runtime.game_running = true;
        runtime.pid = Some(pid);
        runtime.started_at = started_at;
        runtime.launching = false;
        runtime.last_error.clear();
    }
    logs::log_line(
        Some(&dir),
        &format!(
            "launch: pid {pid}, console {console}, budget {budget}, data {}",
            paths::data_dir(&config, &dir).display()
        ),
    );
    let _ = app.emit(
        "game:state",
        GameStatus {
            running: true,
            pid: Some(pid),
            started_at,
            last_run: config.last_run.clone(),
            window_title: launcher::game_window_title().unwrap_or_default(),
        },
    );

    // Watcher thread: records the exit code and refreshes the UI.
    let handle = app.clone();
    let install_dir = dir.clone();
    let game_id = config.game_id.clone();
    let data_dir = paths::data_dir(&config, &dir);
    let version = state
        .update
        .lock()
        .ok()
        .map(|update| update.installed_version.clone())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| config.installed_version.clone());
    let thread_console = console.clone();
    let thread_log = plan.log.clone();
    std::thread::spawn(move || {
        let mut child = child;
        let code = child.wait().map(|status| status.code().unwrap_or(-1)).unwrap_or(-1);
        logs::fold_error_log(&install_dir);
        let record = launcher::run_record(
            code,
            started_at,
            &thread_console,
            &version,
            &data_dir,
            &game_id,
            &thread_log,
        );
        let state = handle.state::<AppState>();
        if let Ok(mut config) = state.config.lock() {
            config.last_run = Some(record.clone());
        }
        let _ = state.save_config();
        launcher::clear_game();
        if let Ok(mut runtime) = state.runtime.lock() {
            runtime.game_running = false;
            runtime.pid = None;
            runtime.last_exit = Some(record.clone());
        }
        logs::log_line(Some(&install_dir), &format!("exit {code} ({})", record.hex));
        let _ = handle.emit(
            "game:state",
            GameStatus {
                running: false,
                pid: None,
                started_at,
                last_run: Some(record),
                window_title: String::new(),
            },
        );
        // An update that was waiting for the game to end can now be applied.
        let pending = state
            .update
            .lock()
            .map(|update| update.pending)
            .unwrap_or(false);
        if pending {
            let auto = state
                .config
                .lock()
                .map(|config| config.update.auto_apply && !config.update.apply_on_launch_only)
                .unwrap_or(false);
            if auto {
                let app = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = updater::apply_now(app, false).await;
                });
            }
        }
    });

    {
        let state_ref = app.state::<AppState>();
        if let Ok(mut update) = state_ref.update.lock() {
            if update.activity == updater::ACTIVITY_DEFERRED {
                update.activity = updater::ACTIVITY_IDLE.into();
                update.message.clear();
            }
        };
    }

    if config.close_after_launch {
        let handle = app.clone();
        let stamp = paths::app_dir().join("pending-exit.json");
        // Record the run now: this process is about to exit before the game does.
        record_early_exit(
            &app,
            RunRecord {
                exit_code: 0,
                hex: String::new(),
                started_at,
                ended_at: 0,
                console: console.clone(),
                version: config.installed_version.clone(),
                crash_offset: String::new(),
                log_path: plan.log.to_string_lossy().to_string(),
                closed_early: true,
            },
        );
        launcher::spawn_exit_watcher(pid, &stamp, started_at);
        let install_for_log = dir.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            crate::logs::log_line(
                Some(&install_for_log),
                "launcher closed on request; exit-code watcher left running",
            );
            handle.exit(0);
        });
    }

    Ok(LaunchReport {
        pid,
        console,
        budget,
        applied_update,
        warning,
    })
}

#[tauri::command]
pub fn game_status(state: State<'_, AppState>) -> Result<GameStatus, String> {
    let config = state.snapshot();
    let runtime = state.runtime.lock().map_err(|_| "运行状态损坏".to_string())?;
    Ok(GameStatus {
        running: launcher::is_game_running(),
        pid: runtime.pid.or_else(launcher::tracked_game),
        started_at: runtime.started_at,
        last_run: runtime.last_exit.clone().or(config.last_run),
        window_title: launcher::game_window_title().unwrap_or_default(),
    })
}

/// Ends the running game: closes it politely, then force-kills if needed.
#[tauri::command]
pub fn stop_game(app: AppHandle, state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let outcome = launcher::stop_game()?;
    let config = state.snapshot();
    logs::log_line(
        install_of(&config).as_deref(),
        &format!("game stop requested ({outcome})"),
    );
    {
        let mut runtime = state.runtime.lock().map_err(|_| "运行状态损坏".to_string())?;
        runtime.game_running = false;
        runtime.pid = None;
    }
    let _ = app.emit(
        "game:state",
        GameStatus {
            running: launcher::is_game_running(),
            pid: launcher::tracked_game(),
            started_at: 0,
            last_run: config.last_run.clone(),
            window_title: launcher::game_window_title().unwrap_or_default(),
        },
    );
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn zip_logs(app: AppHandle, state: State<'_, AppState>) -> Result<ZipResult, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let result = logs::zip_logs(&dir)?;
    let _ = app;
    emit_bootstrap(&app);
    Ok(result)
}

#[tauri::command]
pub fn log_tail(state: State<'_, AppState>, kind: String) -> Result<String, String> {
    let config = state.snapshot();
    let Some(dir) = install_of(&config) else {
        return Ok(String::new());
    };
    let path = match kind.as_str() {
        "launcher" => paths::launcher_log(&dir),
        "crash" => logs::crashes_log(&paths::data_dir(&config, &dir), &config.game_id),
        _ => logs::logs_dir(&dir).join("play.log"),
    };
    Ok(logs::tail(&path, 120))
}

#[tauri::command]
pub fn probe_larp_config(state: State<'_, AppState>) -> Result<String, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let hardware = state.hardware.lock().map(|g| g.clone()).unwrap_or_default();
    let vram = hardware.primary.as_ref().map(|gpu| gpu.vram_mb).unwrap_or(0);
    let plan = launcher::build_plan(&config, &dir, vram)?;
    let exe = dir.join("bin").join("larp.exe");
    let args = vec!["config".to_string()];
    let (_, stdout, stderr) = sys::run_capture(&exe, &args, Some(&dir), &plan.env)?;
    Ok(format!("{stdout}{stderr}").trim().to_string())
}

#[tauri::command]
pub fn read_ini(state: State<'_, AppState>, kind: String) -> Result<IniDoc, String> {
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let data = paths::data_dir(&config, &dir);
    let path = match kind.as_str() {
        "settings" => data.join(&config.game_id).join("settings.ini"),
        "controls" => dir.join("controls.ini"),
        _ => dir.join("options.ini"),
    };
    Ok(ini::read_file(&path))
}

#[tauri::command]
pub fn write_ini(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    updates: Vec<IniUpdate>,
) -> Result<IniDoc, String> {
    if launcher::is_game_running() {
        return Err("游戏正在运行，无法修改配置文件。".into());
    }
    let config = state.snapshot();
    let dir = install_of(&config).ok_or("请先选择 LARPCITY 运行目录。")?;
    let data = paths::data_dir(&config, &dir);
    let path = match kind.as_str() {
        "settings" => data.join(&config.game_id).join("settings.ini"),
        "controls" => dir.join("controls.ini"),
        _ => dir.join("options.ini"),
    };
    let doc = ini::merge_write(&path, &updates)?;
    emit_bootstrap(&app);
    Ok(doc)
}

#[tauri::command]
pub fn install_local_package(
    app: AppHandle,
    state: State<'_, AppState>,
    archive: String,
    target: String,
) -> Result<Bootstrap, String> {
    let config = state.snapshot();
    let zip_path = if archive.trim().is_empty() {
        PathBuf::from(local_package(&config))
    } else {
        PathBuf::from(archive.trim())
    };
    if !zip_path.is_file() {
        return Err("没有找到本地 FULL 安装包。".into());
    }
    let target_dir = PathBuf::from(target.trim());
    if target_dir.as_os_str().is_empty() {
        return Err("请指定安装目标目录。".into());
    }
    let outcome = setup::install_from_archive(&zip_path, &target_dir)?;
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.install_dir = outcome.install_dir.clone();
    }
    state.save_config()?;
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<(), String> {
    updater::check(app).await
}

#[tauri::command]
pub async fn update_download(app: AppHandle) -> Result<(), String> {
    updater::download_release(app).await
}

#[tauri::command]
pub async fn update_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    manual: bool,
) -> Result<Bootstrap, String> {
    let _ = updater::apply_now(app.clone(), manual).await?;
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn update_rollback(app: AppHandle, state: State<'_, AppState>) -> Result<Bootstrap, String> {
    updater::rollback_now(&app)?;
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn update_skip(app: AppHandle, state: State<'_, AppState>, version: String) -> Result<Bootstrap, String> {
    updater::skip_version(&app, &version)?;
    Ok(bootstrap_payload(&app, &state))
}

/// Records the version the user picked for the executable that is on disk.
#[tauri::command]
pub fn calibrate_version(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<Bootstrap, String> {
    updater::calibrate_version(&app, &version)?;
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn update_cancel(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(slot) = state.cancel.lock() {
        if let Some(flag) = slot.as_ref() {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn update_prefs(
    app: AppHandle,
    state: State<'_, AppState>,
    prefs: crate::config::UpdatePrefs,
) -> Result<Bootstrap, String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        let mut next = prefs;
        // Backend-owned fields stay as they are.
        next.etag = config.update.etag.clone();
        next.last_check = config.update.last_check;
        next.rate_remaining = config.update.rate_remaining;
        next.backoff_until = config.update.backoff_until;
        next.backoff_reason = config.update.backoff_reason.clone();
        if next.skipped.is_empty() {
            next.skipped = config.update.skipped.clone();
        }
        config.update = next;
    }
    state.save_config()?;
    state.bump_settings();
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

#[tauri::command]
pub fn set_appearance(app: AppHandle, state: State<'_, AppState>, appearance: String) -> Result<(), String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.appearance = match appearance.as_str() {
            "dark" => crate::config::Appearance::Dark,
            "light" => crate::config::Appearance::Light,
            _ => crate::config::Appearance::Auto,
        };
    }
    state.save_config()?;
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn set_language(app: AppHandle, state: State<'_, AppState>, language: String) -> Result<(), String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.language = match language.as_str() {
            "en-US" => "en-US".to_string(),
            _ => "zh-CN".to_string(),
        };
    }
    state.save_config()?;
    let _ = app;
    Ok(())
}


/// Accepts downloading a file whose release notes carry no SHA-256.
#[tauri::command]
pub fn consent_unverified_download(
    app: AppHandle,
    state: State<'_, AppState>,
    accepted: bool,
) -> Result<Bootstrap, String> {
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        update.sha_skipped = accepted;
        update.message = if accepted {
            "已确认跳过校验，下载完成后会显示实际 SHA-256。".into()
        } else {
            String::new()
        };
    }
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Opens the folder archives are downloaded into.
#[tauri::command]
pub fn open_download_dir(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let config = state.snapshot();
    let dir = crate::paths::download_dir(&config);
    let _ = std::fs::create_dir_all(&dir);
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|error| format!("无法打开下载目录：{error}"))
}

/// Sets the install line: `auto`, `nv`, `amd` or `arc`.
#[tauri::command]
pub fn set_route(
    app: AppHandle,
    state: State<'_, AppState>,
    route: String,
) -> Result<Bootstrap, String> {
    let normalized = match route.trim().to_ascii_lowercase().as_str() {
        "nv" | "amd" | "arc" => route.trim().to_ascii_lowercase(),
        _ => "auto".to_string(),
    };
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.route = normalized.clone();
    }
    state.save_config()?;
    state.bump_settings();
    // Re-select the release for the new line instead of leaving a stale one.
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::updater::check(handle).await;
    });
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Turns prerelease candidates on or off, then re-checks.
#[tauri::command]
pub fn set_prerelease(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Bootstrap, String> {
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.include_prerelease = enabled;
    }
    state.save_config()?;
    state.bump_settings();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::updater::check(handle).await;
    });
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Replaces the source list, then re-checks against it.
#[tauri::command]
pub fn set_sources(
    app: AppHandle,
    state: State<'_, AppState>,
    sources: Vec<crate::config::UpdateSource>,
) -> Result<Bootstrap, String> {
    if sources.iter().all(|source| !source.enabled) {
        return Err("至少要启用一个更新源。".into());
    }
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.sources = sources
            .into_iter()
            .map(|mut source| {
                source.base = source.base.trim().trim_end_matches('/').to_string();
                source.kind = if source.kind == "forgejo" {
                    "forgejo".into()
                } else {
                    "github".into()
                };
                source
            })
            .collect();
    }
    state.save_config()?;
    state.bump_settings();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::updater::check(handle).await;
    });
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Replaces the line keywords and per-line asset regexes.
#[tauri::command]
pub fn set_update_rules(
    app: AppHandle,
    state: State<'_, AppState>,
    line_keywords: std::collections::BTreeMap<String, Vec<String>>,
    asset_patterns: std::collections::BTreeMap<String, String>,
) -> Result<Bootstrap, String> {
    // Reject a broken regex instead of silently matching nothing forever.
    for (line, pattern) in &asset_patterns {
        regex::Regex::new(pattern)
            .map_err(|error| format!("{line} 的匹配规则无法解析：{error}"))?;
    }
    {
        let mut config = state.config.lock().map_err(|_| "配置状态损坏".to_string())?;
        config.line_keywords = line_keywords;
        config.asset_patterns = asset_patterns;
    }
    state.save_config()?;
    state.bump_settings();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::updater::check(handle).await;
    });
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Picks one of the ambiguous assets listed by the last check.
#[tauri::command]
pub fn select_asset(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Bootstrap, String> {
    {
        let mut update = state.update.lock().map_err(|_| "更新状态损坏".to_string())?;
        let Some(asset) = update
            .asset_candidates
            .iter()
            .find(|asset| asset.name == name)
            .cloned()
        else {
            return Err("该文件不在候选列表里。".into());
        };
        let release = update.release.clone().ok_or("还没有选定的发布。")?;
        let line = update.line.clone();
        update.expected_sha = super::updater::sha_for_release_asset(&release, &asset, &line);
        update.asset_name = asset.name.clone();
        update.chosen_asset = Some(asset);
        update.asset_issue.clear();
        update.asset_candidates.clear();
        update.message.clear();
    }
    emit_bootstrap(&app);
    Ok(bootstrap_payload(&app, &state))
}

/// Exposes the hardware list so the overview page can show every adapter.
#[tauri::command]
pub fn gpu_list(state: State<'_, AppState>) -> Result<HardwareInfo, String> {
    Ok(state.hardware.lock().map(|g| g.clone()).unwrap_or_default())
}
