//! Extracting a complete LARPCITY runtime from a local package, for a first install
//! or to repair a broken folder — always offline, never overwriting user files.

use std::io::Read;
use std::path::Path;

#[derive(serde::Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SetupOutcome {
    pub install_dir: String,
    pub files: usize,
    pub skipped: Vec<String>,
}

/// Extracts `archive` into `target`, keeping existing user files and folders.
pub fn install_from_archive(archive: &Path, target: &Path) -> Result<SetupOutcome, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("打开安装包失败：{e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("安装包不是有效 zip：{e}"))?;

    // Most packages nest everything under one folder, e.g. `Larp/`.
    let names: Vec<String> = (0..zip.len())
        .filter_map(|index| zip.by_index(index).ok().map(|entry| entry.name().to_string()))
        .collect();
    let strip = shared_root(&names);

    std::fs::create_dir_all(target).map_err(|e| format!("创建安装目录失败：{e}"))?;
    let mut files = 0usize;
    let mut skipped = Vec::new();

    for index in 0..zip.len() {
        let mut entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if entry.is_dir() {
            continue;
        }
        let raw = entry.name().replace('\\', "/");
        let relative = if strip > 0 {
            raw.splitn(strip + 1, '/').nth(strip).unwrap_or("").to_string()
        } else {
            raw
        };
        if relative.is_empty() {
            continue;
        }
        let lower = relative.to_ascii_lowercase();
        // Game data and caches never come from a package.
        if ["data/", "cache/", "logs/", "backup/", "saves/", "storage/"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        {
            skipped.push(relative);
            continue;
        }
        let destination = target.join(relative.replace('/', "\\"));
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        // Never overwrite a file the user already has.
        if destination.exists() {
            skipped.push(relative);
            continue;
        }
        let mut buffer = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut buffer)
            .map_err(|e| format!("解压 {} 失败：{e}", entry.name()))?;
        std::fs::write(&destination, buffer).map_err(|e| format!("写入 {} 失败：{e}", relative))?;
        files += 1;
    }

    let missing = crate::paths::missing_files(target);
    if !missing.is_empty() {
        return Err(format!(
            "安装包解压完成，但运行目录仍缺少：{}",
            missing.join("、")
        ));
    }

    Ok(SetupOutcome {
        install_dir: target.to_string_lossy().to_string(),
        files,
        skipped,
    })
}

fn shared_root(names: &[String]) -> usize {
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
