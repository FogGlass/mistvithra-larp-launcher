//! Cache inspection and clearing.
//!
//! `cache\pipelines` holds compiled pipeline blobs: expensive to rebuild, and
//! the reason the "clean" action keeps it while the full wipe does not.

use crate::sys;
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub path: String,
    pub exists: bool,
    pub total_bytes: u64,
    pub total_files: u64,
    /// Bytes outside `pipelines`, safe to delete at any time.
    pub clearable_bytes: u64,
    pub pipeline_bytes: u64,
    pub pipeline_files: u64,
}

pub fn stats(path: &Path) -> CacheStats {
    let exists = path.is_dir();
    let (files, total) = sys::dir_usage(path);
    let (pipeline_files, pipeline_bytes) = sys::dir_usage(&path.join("pipelines"));
    CacheStats {
        path: path.to_string_lossy().to_string(),
        exists,
        total_bytes: total,
        total_files: files,
        clearable_bytes: total.saturating_sub(pipeline_bytes),
        pipeline_bytes,
        pipeline_files,
    }
}

/// Deletes everything except `pipelines\`. Returns the number of entries removed.
pub fn clear_clearable(path: &Path) -> Result<u64, String> {
    if !path.is_dir() {
        return Ok(0);
    }
    let mut removed = 0u64;
    let entries = std::fs::read_dir(path).map_err(|e| format!("读取缓存目录失败：{e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case("pipelines") {
            continue;
        }
        let target = entry.path();
        let result = if target.is_dir() {
            std::fs::remove_dir_all(&target)
        } else {
            std::fs::remove_file(&target)
        };
        if result.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Deletes the whole cache tree, recreating an empty folder.
pub fn clear_all(path: &Path) -> Result<u64, String> {
    if !path.exists() {
        return Ok(0);
    }
    let removed = sys::clear_directory(path)?;
    std::fs::create_dir_all(path).map_err(|e| format!("重建缓存目录失败：{e}"))?;
    Ok(removed)
}

/// Where the NVIDIA driver keeps its per-application DX shader cache.
///
/// This is the driver's own cache on the system drive, not the game's cache
/// next to the install: a long session fills it even when LARPCITY's own cache
/// is untouched, and clearing it costs a recompile instead of a re-download.
pub fn nvidia_dx_cache_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| {
        std::path::PathBuf::from(base)
            .join("NVIDIA")
            .join("DXCache")
    })
}

pub fn nvidia_dx_stats() -> CacheStats {
    match nvidia_dx_cache_dir() {
        Some(path) => stats(&path),
        None => CacheStats::default(),
    }
}

/// Empties the driver cache, keeping the folder itself so the driver can reuse it.
pub fn clear_nvidia_dx_cache() -> Result<u64, String> {
    let Some(path) = nvidia_dx_cache_dir() else {
        return Ok(0);
    };
    if !path.is_dir() {
        return Ok(0);
    }
    sys::clear_directory(&path)
}
