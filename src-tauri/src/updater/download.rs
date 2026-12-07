//! Resumable download with progress reporting.
//!
//! A partially fetched file is kept as `<name>.part` next to the target, and the
//! next attempt continues with a `Range` request.

use futures_util::StreamExt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub fn part_path(dest: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", dest.display()))
}

/// Downloads `url` into `dest`, resuming an existing `.part` file.
///
/// `progress` is called with `(downloaded, total)`; `total` is `0` when the
/// server did not report a length.
pub async fn fetch(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    cancel: Arc<AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建下载目录失败：{e}"))?;
    }
    let part = part_path(dest);
    let mut existing = std::fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);

    let mut request = client
        .get(url)
        .header("User-Agent", "Mistvithra-LARPCITY-Launcher");
    if existing > 0 {
        request = request.header("Range", format!("bytes={existing}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("下载失败：{e}"))?;
    let status = response.status();
    if status.as_u16() == 416 {
        // The part file is already the whole thing (or larger): keep it.
        let total = existing;
        if dest.exists() {
            let _ = std::fs::remove_file(dest);
        }
        std::fs::rename(&part, dest).map_err(|e| format!("重命名下载文件失败：{e}"))?;
        return Ok(total);
    }
    if !status.is_success() {
        return Err(format!("下载失败：HTTP {}", status.as_u16()));
    }

    let resume = status.as_u16() == 206 && existing > 0;
    let total = if resume {
        response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok())
            .and_then(|text| text.rsplit('/').next().map(|s| s.trim().to_string()))
            .and_then(|text| text.parse::<u64>().ok())
            .unwrap_or(0)
    } else {
        existing = 0;
        response.content_length().unwrap_or(0)
    };

    let mut file = if resume {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|e| format!("打开续传文件失败：{e}"))?
    } else {
        std::fs::File::create(&part).map_err(|e| format!("创建下载文件失败：{e}"))?
    };

    let mut downloaded = existing;
    let mut last_report = std::time::Instant::now();
    progress(downloaded, total);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            file.flush().ok();
            return Err("下载已取消".into());
        }
        let chunk = chunk.map_err(|e| format!("下载中断：{e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("写入下载文件失败：{e}"))?;
        downloaded += chunk.len() as u64;
        if last_report.elapsed() >= std::time::Duration::from_millis(200) {
            last_report = std::time::Instant::now();
            progress(downloaded, total);
        }
    }
    file.flush().ok();
    drop(file);

    if total > 0 && downloaded < total {
        return Err(format!(
            "下载不完整：{downloaded} / {total} 字节。可重试续传。"
        ));
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&part, dest).map_err(|e| format!("重命名下载文件失败：{e}"))?;
    progress(downloaded, downloaded);
    Ok(downloaded)
}
