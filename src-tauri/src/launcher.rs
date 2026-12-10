//! Building the launch command line and environment, and starting the title.
//!
//! The stock `series-x.cmd` / `series-s.cmd` wrappers run `bin\launch.ps1`, which
//! wipes every inherited `LARP_*` variable and then hard-codes `cache\` and
//! `data\` next to the package. This module reproduces exactly what that script
//! ends up executing, but keeps the launcher's configured directories and
//! settings, which is what makes redirected data/cache folders work.

use crate::config::{Config, RunRecord};
use crate::hardware;
use crate::ini;
use crate::paths;
use crate::sys;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub struct LaunchPlan {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub log: PathBuf,
    pub console: String,
    pub budget: String,
}

/// `series-x` or `series-s`, resolving `auto` against the detected VRAM.
pub fn resolve_console(config: &Config, vram_mb: u64) -> String {
    match config.console_preset.as_str() {
        "series-x" | "series-s" => config.console_preset.clone(),
        _ => hardware::recommended_console(vram_mb).to_string(),
    }
}

/// Stream budget in MB, or `default` for "no limit / keep the title's own".
pub fn resolve_budget(config: &Config, vram_mb: u64) -> String {
    match config.stream_budget.trim() {
        "" | "auto" => hardware::recommended_stream_budget(vram_mb).to_string(),
        other => other.to_string(),
    }
}

/// LARPCITY's UI language tag for the launcher's language setting.
pub fn larp_language(app_language: &str) -> &'static str {
    match app_language {
        "en-US" | "en" => "en",
        _ => "zh-CN",
    }
}

/// Reads the frame-rate cap from `options.ini`, defaulting to 60 as shipped.
pub fn frame_rate(install: &Path) -> String {
    let doc = ini::read_file(&install.join("options.ini"));
    let value = doc
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("frame_rate"))
        .map(|entry| entry.value.clone())
        .unwrap_or_else(|| "60".into());
    match value.as_str() {
        "30" | "40" | "60" => value,
        _ => "60".into(),
    }
}

/// Assembles everything needed to start the title, and syncs `options.ini`.
pub fn build_plan(
    config: &Config,
    install: &Path,
    vram_mb: u64,
) -> Result<LaunchPlan, String> {
    let exe = install.join("bin").join("larp.exe");
    if !exe.is_file() {
        return Err("找不到 bin\\larp.exe，请重新选择 LARPCITY 运行目录。".into());
    }
    let game_dir = PathBuf::from(config.game_dir.trim());
    let title = install_text(&game_dir.join("game_scarlett_master.exe"));
    if !game_dir.join("game_scarlett_master.exe").is_file() {
        return Err(format!(
            "游戏目录里没有 game_scarlett_master.exe：{}",
            game_dir.display()
        ));
    }

    let console = resolve_console(config, vram_mb);
    let budget = resolve_budget(config, vram_mb);
    let frame_rate = frame_rate(install);
    let wait = config.pipeline_wait_ms;

    // Keep options.ini in step so series-x.cmd / series-s.cmd behave the same.
    let _ = ini::write_options(
        &install.join("options.ini"),
        &frame_rate,
        &budget,
        &wait.to_string(),
    );

    let mut args: Vec<String> = vec!["run".into(), title, "--execute".into()];
    if console == "series-s" {
        args.push("--console".into());
        args.push("series-s".into());
    }
    if budget != "default" {
        args.push("--stream-budget".into());
        args.push(budget.clone());
    }
    if config.skip_intro {
        args.push("--".into());
        args.push("-skipToIIS".into());
    }

    let data = paths::data_dir(config, install);
    let cache = paths::cache_dir(config, install);
    let _ = std::fs::create_dir_all(paths::data_dir(config, install));
    let _ = std::fs::create_dir_all(paths::cache_dir(config, install));
    let _ = std::fs::create_dir_all(crate::logs::logs_dir(install));

    let mut env: Vec<(String, String)> = vec![
        ("LARP_GAME_DIR".into(), game_dir.to_string_lossy().to_string()),
        ("LARP_CACHE_DIR".into(), cache.to_string_lossy().to_string()),
        ("LARP_DATA_DIR".into(), data.to_string_lossy().to_string()),
        ("LARP_FRAME_RATE".into(), frame_rate),
        ("LARP_LANGUAGE".into(), larp_language(&config.language).into()),
        // The defaults the stock launch.ps1 applies; `extraEnv` can override them.
        ("LARP_DS_TRIGGERS".into(), "1".into()),
        ("LARP_PROMPTS".into(), "auto".into()),
        ("LARP_TRAINER".into(), "1".into()),
    ];
    if wait > 0 {
        env.push(("LARP_PIPELINE_WAIT_MS".into(), wait.to_string()));
    }
    if install.join("bin").join("dlss").is_dir() {
        env.push((
            "LARP_DLSS_PATH".into(),
            install.join("bin").join("dlss").to_string_lossy().to_string(),
        ));
    }
    if install.join("bin").join("fsr").is_dir() {
        env.push((
            "LARP_FSR_PATH".into(),
            install.join("bin").join("fsr").to_string_lossy().to_string(),
        ));
    }
    for (key, value) in &config.extra_env {
        if !key.starts_with("LARP_") || value.trim().is_empty() {
            continue;
        }
        let value = value.trim().to_string();
        if let Some(slot) = env.iter_mut().find(|(name, _)| name == key) {
            slot.1 = value;
        } else {
            env.push((key.clone(), value));
        }
    }

    Ok(LaunchPlan {
        exe,
        args,
        cwd: install.to_path_buf(),
        env,
        log: crate::logs::logs_dir(install).join("play.log"),
        console,
        budget,
    })
}

/// Path as a plain string safe to hand to a command line.
fn install_text(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// Starts the title. Output is redirected to `logs\play.log` like the stock script.
pub fn spawn(plan: &LaunchPlan) -> Result<Child, String> {
    let stdout = std::fs::File::create(&plan.log)
        .map_err(|e| format!("无法写入日志文件 {}：{e}", plan.log.display()))?;
    let stderr_path = plan.log.with_extension("log.err");
    let stderr = std::fs::File::create(&stderr_path)
        .map_err(|e| format!("无法写入日志文件 {}：{e}", stderr_path.display()))?;

    let mut command = Command::new(&plan.exe);
    command
        .args(&plan.args)
        .current_dir(&plan.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .creation_flags(sys::CREATE_NO_WINDOW);
    // Inherited LARP_* variables would leak into the run: the stock launcher
    // clears them, and so do we.
    let inherited: Vec<String> = std::env::vars()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with("LARP_"))
        .collect();
    for key in inherited {
        command.env_remove(key);
    }
    for (key, value) in &plan.env {
        command.env(key, value);
    }
    let child = command
        .spawn()
        .map_err(|e| format!("启动 larp.exe 失败：{e}"))?;
    track_game(child.id());
    Ok(child)
}

/// PID of the game host this launcher started, 0 when unknown.
static GAME_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn track_game(pid: u32) {
    GAME_PID.store(pid, std::sync::atomic::Ordering::SeqCst);
}

pub fn clear_game() {
    GAME_PID.store(0, std::sync::atomic::Ordering::SeqCst);
}

pub fn tracked_game() -> Option<u32> {
    let pid = GAME_PID.load(std::sync::atomic::Ordering::SeqCst);
    (pid != 0).then_some(pid)
}

/// Every `larp.exe` process that is not one of the launcher's own short-lived
/// helper calls. The game host is one of these, `larp.exe nv-profile` is not.
fn game_processes() -> Vec<u32> {
    let helpers = sys::helper_pids();
    sys::process_pids("larp.exe")
        .into_iter()
        .filter(|pid| !helpers.contains(pid))
        .collect()
}

/// The window title upstream uses is exactly `LarpCity vX.Y.Z` (older builds:
/// `Larp vX.Y.Z`).
///
/// The match is deliberately strict: a loose "starts with LARPCITY" test also
/// matched web pages whose tab title begins with the word, which made the
/// launcher believe the game was running. Only the bare name or name + version
/// counts, case-insensitively.
pub fn looks_like_game_title(title: &str) -> bool {
    let trimmed = title.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("larpcity")
        .or_else(|| lower.strip_prefix("larp"));
    let Some(rest) = rest else {
        return false;
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return true;
    }
    is_version_token(rest)
}

/// `v1.2.3` (optionally with a `-suffix`), nothing else.
fn is_version_token(text: &str) -> bool {
    let Some(digits) = text.strip_prefix('v') else {
        return false;
    };
    let core = digits.split(['-', '+']).next().unwrap_or(digits);
    !core.is_empty()
        && core.starts_with(|c: char| c.is_ascii_digit())
        && core.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.chars().all(|c| !c.is_whitespace())
}

/// The `vX.Y.Z` part of a game window title, if it carries one.
pub fn title_version(title: &str) -> Option<String> {
    for token in title.split_whitespace() {
        // Drop punctuation such as the parentheses in `LarpCity (v1.2.3)`.
        let candidate = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        let lower = candidate.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix('v') else {
            continue;
        };
        if rest.starts_with(|c: char| c.is_ascii_digit())
            && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Some(candidate.to_string());
        }
    }
    None
}

/// Title of the game window, when one is visible.
pub fn game_window_title() -> Option<String> {
    if let Some(pid) = tracked_game() {
        if let Some(title) = sys::window_title(pid) {
            return Some(title);
        }
    }
    if let Some(pid) = game_processes().first().copied() {
        if let Some(title) = sys::window_title(pid) {
            return Some(title);
        }
    }
    sys::find_window(&|title| looks_like_game_title(title)).map(|(_, title)| title)
}

/// Last-resort detection: a window titled `LarpCity ...` whose process is not
/// named `larp.exe` (e.g. started through a wrapper). A title carrying a version
/// wins over a bare one, so an unrelated window is less likely to be picked.
fn window_host() -> Option<(u32, String)> {
    sys::find_window(&|title| looks_like_game_title(title) && title_version(title).is_some())
        .or_else(|| sys::find_window(&|title| looks_like_game_title(title)))
}

/// True when the game is actually running.
///
/// Prefers the PID we spawned, so a helper call can never be mistaken for the
/// game; falls back to the process list for a game started outside the launcher.
pub fn is_game_running() -> bool {
    if let Some(pid) = tracked_game() {
        if sys::process_alive(pid) {
            return true;
        }
        // The tracked host is gone (closed, crashed, or killed elsewhere).
        clear_game();
    }
    !game_processes().is_empty() || window_host().is_some()
}

/// Ends the game: asks its windows to close, then force-kills what is left.
///
/// Returns a short summary for the log and the UI.
pub fn stop_game() -> Result<String, String> {
    let helpers = sys::helper_pids();
    let mut targets: Vec<u32> = Vec::new();
    if let Some(pid) = tracked_game() {
        if sys::process_alive(pid) {
            targets.push(pid);
        }
    }
    for pid in sys::process_pids("larp.exe") {
        if helpers.contains(&pid) || targets.contains(&pid) {
            continue;
        }
        targets.push(pid);
    }
    if let Some((pid, title)) = window_host() {
        if !targets.contains(&pid) {
            targets.push(pid);
            let _ = title;
        }
    }
    if targets.is_empty() {
        clear_game();
        return Ok("none".into());
    }
    for pid in &targets {
        sys::request_close(*pid);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while std::time::Instant::now() < deadline
        && targets.iter().any(|pid| sys::process_alive(*pid))
    {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let mut forced = 0usize;
    for pid in &targets {
        if sys::process_alive(*pid) && sys::terminate_process(*pid) {
            forced += 1;
        }
    }
    clear_game();
    Ok(if forced == 0 {
        "closed".into()
    } else {
        format!("forced:{forced}")
    })
}

/// Builds the record shown on the diagnostics page.
pub fn run_record(
    code: i32,
    started_at: i64,
    console: &str,
    version: &str,
    data: &Path,
    game_id: &str,
    log: &Path,
) -> RunRecord {
    RunRecord {
        exit_code: code,
        hex: format!("0x{:08X}", code as u32),
        started_at,
        ended_at: chrono::Local::now().timestamp(),
        console: console.to_string(),
        version: version.to_string(),
        crash_offset: crate::logs::crash_offset(data, game_id),
        log_path: log.to_string_lossy().to_string(),
        closed_early: false,
    }
}

/// Leaves a detached watcher behind that records the game's exit code.
///
/// This is only used when the launcher closes itself right after starting the
/// game: the next start reads the marker file and completes the run record.
pub fn spawn_exit_watcher(pid: u32, marker: &Path, started_at: i64) {
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let script = format!(
        "$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue;\
         if ($p) {{ try {{ $p.WaitForExit() }} catch {{ }} }};\
         $code = -1;\
         if ($p) {{ try {{ $code = $p.ExitCode }} catch {{ }} }};\
         $o = [ordered]@{{ exitCode = $code; startedAt = {started_at}; endedAt = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }};\
         $o | ConvertTo-Json -Compress | Set-Content -LiteralPath '{path}' -Encoding utf8",
        pid = pid,
        started_at = started_at,
        path = marker.to_string_lossy().replace('\'', "''")
    );
    let _ = Command::new(crate::sys::shell())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(crate::sys::CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod title_tests {
    use super::*;

    #[test]
    fn matches_the_new_window_title_in_any_case() {
        assert!(looks_like_game_title("LarpCity v1.2.3"));
        assert!(looks_like_game_title("larpcity v1.2.3"));
        assert!(looks_like_game_title("LARPCITY V1.2.3"));
        assert!(looks_like_game_title("  LarpCity v1.2.3  "));
        assert!(looks_like_game_title("LarpCity"));
    }

    #[test]
    fn still_matches_the_old_title() {
        assert!(looks_like_game_title("Larp v1.2.2"));
        assert!(looks_like_game_title("larp V1.1.12"));
    }

    #[test]
    fn never_matches_this_launcher_or_other_windows() {
        assert!(!looks_like_game_title("Mistvithra-LARPCITY-Launcher"));
        assert!(!looks_like_game_title("Larp (shader heap)"));
        assert!(!looks_like_game_title("Notepad"));
        assert!(!looks_like_game_title(""));
        assert!(!looks_like_game_title("larp.exe"));
    }

    #[test]
    fn reads_the_version_out_of_the_title() {
        assert_eq!(title_version("LarpCity v1.2.3").as_deref(), Some("v1.2.3"));
        assert_eq!(title_version("larpcity v1.10.0").as_deref(), Some("v1.10.0"));
        assert_eq!(title_version("LarpCity"), None);
        assert_eq!(title_version("LarpCity (v1.2.3)").as_deref(), Some("v1.2.3"));
    }
}