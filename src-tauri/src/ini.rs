//! Line-preserving editing of `options.ini`, `settings.ini` and `controls.ini`.
//!
//! The launcher never rewrites a whole INI file from a model: comments, key
//! order and keys it does not know about are kept exactly as they are, so the
//! game's own `F10` menu writes stay compatible with the editor.

use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IniEntry {
    pub section: String,
    pub key: String,
    pub value: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IniDoc {
    pub path: String,
    pub exists: bool,
    pub text: String,
    pub entries: Vec<IniEntry>,
}

fn split_line(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    Some((key.to_string(), value.trim().to_string()))
}

/// Parses `key = value` lines, honouring `[section]` headers and `;`/`#` comments.
pub fn parse(text: &str) -> Vec<IniEntry> {
    let mut section = String::new();
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
            continue;
        }
        if let Some((key, value)) = split_line(line) {
            entries.push(IniEntry {
                section: section.clone(),
                key,
                value,
            });
        }
    }
    entries
}

pub fn read_file(path: &Path) -> IniDoc {
    let text = crate::sys::read_text(path);
    IniDoc {
        path: path.to_string_lossy().to_string(),
        exists: path.is_file(),
        entries: parse(&text),
        text,
    }
}

#[derive(serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct IniUpdate {
    pub section: String,
    pub key: String,
    pub value: String,
}

/// Applies `updates` in place, appending keys that do not appear yet.
///
/// A commented-out line such as `; pipeline_wait_ms = 8` is reused (uncommented)
/// instead of appending a duplicate key at the end of the file.
pub fn merge_write(path: &Path, updates: &[IniUpdate]) -> Result<IniDoc, String> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut pending: Vec<&IniUpdate> = updates.iter().collect();
    let mut section = String::new();
    let mut out = String::with_capacity(existing.len() + 128);

    for line in existing.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        let trimmed = body.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
            out.push_str(body);
            out.push_str(ending);
            continue;
        }
        let mut replaced = false;
        for update in pending.iter() {
            if !update.section.eq_ignore_ascii_case(&section) {
                continue;
            }
            let same_plain = split_line(body).is_some_and(|(key, _)| key.eq_ignore_ascii_case(&update.key));
            let same_commented = (trimmed.starts_with(';') || trimmed.starts_with('#'))
                && split_line(trimmed[1..].trim()).is_some_and(|(key, _)| key.eq_ignore_ascii_case(&update.key));
            if same_plain || same_commented {
                out.push_str(&format!("{} = {}", update.key, update.value));
                out.push_str(ending);
                replaced = true;
                break;
            }
        }
        if replaced {
            pending.retain(|update| {
                !(update.section.eq_ignore_ascii_case(&section)
                    && (split_line(body).is_some_and(|(key, _)| key.eq_ignore_ascii_case(&update.key))
                        || ((trimmed.starts_with(';') || trimmed.starts_with('#'))
                            && split_line(trimmed[1..].trim())
                                .is_some_and(|(key, _)| key.eq_ignore_ascii_case(&update.key)))))
            });
            continue;
        }
        out.push_str(body);
        out.push_str(ending);
    }

    if !pending.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        let mut current = section;
        for update in pending {
            if !update.section.eq_ignore_ascii_case(&current) {
                out.push_str(&format!("\n[{}]\n", update.section));
                current = update.section.clone();
            }
            out.push_str(&format!("{} = {}\n", update.key, update.value));
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    std::fs::write(path, &out).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
    Ok(read_file(path))
}

/// Rewrites `options.ini` with the three values the launcher manages, keeping
/// the documentation comments of the shipped file.
pub fn write_options(
    path: &Path,
    frame_rate: &str,
    stream_budget: &str,
    pipeline_wait_ms: &str,
) -> Result<(), String> {
    let text = format!(
        "; What series-x.cmd and series-s.cmd start the game with: read at each launch.\n\
         ; Written by Mistvithra LARPCITY Launcher - the launcher passes the same values on\n\
         ; the command line, so the two stay in step.\n\
         \n\
         ; Frames a second the game aims for: 30, 40, 60.\n\
         frame_rate = {frame_rate}\n\
         \n\
         ; The game's budget for streamed textures and geometry in MB: default, or a number\n\
         ; lower than the game's own. Written by the launcher as the resolved value.\n\
         stream_budget = {stream_budget}\n\
         \n\
         ; Pipeline wait budget: a number of ms (as 12), 0 or default for however long it takes.\n\
         pipeline_wait_ms = {pipeline_wait_ms}\n"
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    std::fs::write(path, text).map_err(|e| format!("写入 options.ini 失败：{e}"))
}
