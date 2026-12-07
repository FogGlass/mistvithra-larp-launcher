//! NVIDIA shader-heap handling through `larp.exe nv-profile`.
//!
//! Reading needs no elevation; `--mb` and `--remove` do, so they run through a
//! UAC prompt and their console output is captured to a temporary file.

use crate::sys;
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct NvStatus {
    /// The probe ran; `false` means `larp.exe nv-profile` was unavailable.
    pub available: bool,
    /// Current heap in MiB, `None` when no larp profile is installed yet.
    pub current_mb: Option<u32>,
    pub raw: String,
    pub elevated: bool,
}

fn larp_exe(install: &Path) -> std::path::PathBuf {
    install.join("bin").join("larp.exe")
}

/// Quotes a value for a PowerShell single-quoted string.
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Parses `... shader heap 1024 MiB (0x40000000)`.
fn parse_heap(text: &str) -> Option<u32> {
    let marker = "shader heap ";
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Reads the current heap value (no elevation required).
pub fn query(install: &Path) -> NvStatus {
    let exe = larp_exe(install);
    let mut status = NvStatus {
        elevated: sys::is_elevated(),
        ..Default::default()
    };
    if !exe.is_file() {
        status.raw = "找不到 bin\\larp.exe".into();
        return status;
    }
    let args = vec!["nv-profile".to_string()];
    match sys::run_capture(&exe, &args, Some(install), &[]) {
        Ok((_, stdout, stderr)) => {
            let text = format!("{stdout}{stderr}");
            status.available = true;
            status.current_mb = parse_heap(&text);
            status.raw = text.trim().to_string();
        }
        Err(error) => status.raw = error,
    }
    status
}

/// Runs `larp.exe nv-profile <extra>` elevated, returning the console output.
fn run_elevated(install: &Path, extra: &str) -> Result<String, String> {
    let exe = larp_exe(install);
    if !exe.is_file() {
        return Err("找不到 bin\\larp.exe，请先选择有效的 LARPCITY 运行目录。".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let out = std::env::temp_dir().join(format!("larp-nvprofile-{stamp}.txt"));
    let command = format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command \"& {} {} *>&1 | Out-File -LiteralPath {} -Encoding utf8; exit $LASTEXITCODE\"",
        ps_quote(&exe.to_string_lossy()),
        extra,
        ps_quote(&out.to_string_lossy())
    );
    let shell = sys::shell();
    let code = sys::run_elevated_wait(&shell, &command, Some(install))?;
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    if code != 0 {
        return Err(format!(
            "nv-profile 执行失败（退出码 {code}）。{}",
            text.trim()
        ));
    }
    Ok(text.trim().to_string())
}

/// Applies a heap size of 1024 or 2048 MiB.
pub fn set_mb(install: &Path, mb: u32) -> Result<String, String> {
    if mb != 1024 && mb != 2048 {
        return Err("着色器堆只支持 1024 或 2048 MiB。".into());
    }
    run_elevated(install, &format!("nv-profile --mb {mb}"))
}

/// Removes the `Larp (shader heap)` driver profile.
pub fn remove(install: &Path) -> Result<String, String> {
    run_elevated(install, "nv-profile --remove")
}
