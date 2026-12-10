//! Mistvithra LARPCITY Launcher — a Windows-only Tauri desktop launcher for the
//! LARPCITY compatibility layer (https://github.com/larpcity/larp).
//!
//! The launcher never ships, downloads or decrypts game files: it configures and
//! starts a LARPCITY runtime the user already has.

mod cache;
mod commands;
mod components;
mod config;
mod envs;
mod hardware;
mod ini;
mod install;
mod launcher;
mod logs;
mod nv;
mod paths;
mod setup;
mod state;
mod sys;
mod updater;
mod gpu;
mod version;

use config::Config;
use state::AppState;
use tauri::Manager;

pub fn run() {
    // Keep settings when upgrading from the folder name used before the rename.
    paths::migrate_legacy_app_dir();
    let config = Config::load(&paths::config_path());
    let http = reqwest::Client::builder()
        .user_agent(concat!("LARPCITY-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let state = AppState::new(config, http);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_config,
            commands::scan_installs,
            commands::choose_install,
            commands::set_game_dir,
            commands::set_scan_root,
            commands::refresh_hardware,
            commands::gpu_list,
            commands::nv_set,
            commands::nv_remove,
            commands::cache_stats,
            commands::cache_clear,
            commands::nvidia_cache_info,
            commands::nvidia_cache_clear,
            commands::components_status,
            commands::component_install,
            commands::component_from_dir,
            commands::component_set_dir,
            commands::open_path,
            commands::open_url,
            commands::space_info,
            commands::move_data_dir,
            commands::move_cache_dir,
            commands::reset_dir,
            commands::delete_old_dir,
            commands::launch_game,
            commands::stop_game,
            commands::game_status,
            commands::zip_logs,
            commands::log_tail,
            commands::probe_larp_config,
            commands::read_ini,
            commands::write_ini,
            commands::install_local_package,
            commands::update_check,
            commands::update_download,
            commands::update_apply,
            commands::update_rollback,
            commands::update_skip,
            commands::calibrate_version,
            commands::update_cancel,
            commands::update_prefs,
            commands::set_appearance,
            commands::set_language,
            commands::set_route,
            commands::consent_unverified_download,
            commands::open_download_dir,
            commands::set_sources,
            commands::set_prerelease,
            commands::set_update_rules,
            commands::select_asset,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            updater::restore(&handle);
            updater::spawn_scheduler(handle.clone());
            // Record every launcher start in the install's own log folder, so
            // `larp.exe zip-logs` always carries the launcher history.
            let state = handle.state::<AppState>();
            let snapshot = state.snapshot();
            let install = install::resolve(&snapshot);
            let label = |value: &str| {
                if value.is_empty() {
                    "default".to_string()
                } else {
                    value.to_string()
                }
            };
            logs::log_line(
                install.as_deref(),
                &format!(
                    "launcher {} started (data {}, cache {})",
                    env!("CARGO_PKG_VERSION"),
                    label(&snapshot.data_dir),
                    label(&snapshot.cache_dir)
                ),
            );
            if let Some(window) = app.get_webview_window("main") {
                clamp_to_monitor(app.handle(), &window);
                let _ = window.show();
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the launcher");
}

/// Shrinks the window when the configured size does not fit the monitor, so the
/// sticky launch bar is never pushed below the screen edge on small laptops.
fn clamp_to_monitor(app: &tauri::AppHandle, window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = app.primary_monitor() else {
        return;
    };
    let scale = monitor.scale_factor();
    let screen = monitor.size().to_logical::<f64>(scale);
    let Ok(outer) = window.outer_size() else {
        return;
    };
    let current = outer.to_logical::<f64>(scale);
    let max_width = (screen.width - 24.0).max(900.0);
    let max_height = (screen.height - 72.0).max(600.0);
    if current.width > max_width || current.height > max_height {
        let width = current.width.min(max_width);
        let height = current.height.min(max_height);
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
        let _ = window.center();
    }
}
