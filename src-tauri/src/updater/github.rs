//! Release discovery against GitHub, with the Codeberg mirror as a fallback.
//!
//! `releases/latest` is deliberately not used: larp publishes its channels as
//! release *titles* (`... [Stable]`, `... [Pre-release Test]`, `-amd`), so the
//! full list is fetched and filtered here.

use super::{ReleaseAsset, ReleaseInfo};
use serde::Deserialize;
use std::collections::BTreeMap;

pub const GITHUB_API: &str = "https://api.github.com/repos/gamingwithhomie/larp/releases";
pub const CODEBERG_API: &str = "https://codeberg.org/api/v1/repos/gamingwithhomie/larp/releases";
pub const GITHUB_REPO: &str = "https://github.com/gamingwithhomie/larp";

#[derive(Deserialize, Default)]
struct RawRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize, Default)]
struct RawAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: Option<String>,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    size: u64,}

/// Outcome of one listing request.
pub struct Listing {
    pub releases: Vec<ReleaseInfo>,
    pub not_modified: bool,
    pub etag: String,
    pub rate_remaining: i64,
    /// Unix seconds the API asks us to wait until, `0` when not limited.
    pub retry_at: i64,
    pub limited: bool,
    pub source: String,
}

fn header_i64(headers: &reqwest::header::HeaderMap, name: &str) -> Option<i64> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<i64>().ok())
}

/// Classifies an asset by the keywords the release notes use.
fn asset_kind(name: &str, channel: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        if lower.contains("update") {
            return "update";
        }
        if lower.contains("full") {
            return "full";
        }
        return "archive";
    }
    if lower.ends_with("larp.exe") || lower == "larp.exe" {
        return "exe";
    }
    let _ = channel;
    "other"
}

/// Whether an asset is a Windows build for the given channel.
///
/// `v1.2.0` renamed the stable Windows packages from `-windows-nvidia-` to plain
/// `-windows-`, so the NVIDIA channel has to accept both spellings instead of
/// looking for the literal word "nvidia".
pub fn asset_matches_channel(name: &str, channel: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("linux") || lower.contains("proton") {
        return false; // this launcher is Windows only
    }
    let amd = lower.contains("amd");
    match channel {
        "amd" => amd,
        _ => !amd,
    }
}

/// Detects which channel a release primarily ships for.
///
/// Asset names are authoritative: the release title and body mention every
/// channel at once, so keying off them would misclassify everything.
pub fn channel_of(name: &str, body: &str, assets: &[ReleaseAsset]) -> String {
    let names: Vec<String> = assets
        .iter()
        .map(|asset| asset.name.to_ascii_lowercase())
        .collect();
    let windows_amd = names.iter().any(|asset| asset.contains("windows") && asset.contains("amd"));
    let windows_plain = names
        .iter()
        .any(|asset| asset.contains("windows") && !asset.contains("amd"));
    let linux = names
        .iter()
        .any(|asset| asset.contains("linux") || asset.contains("proton"));
    if windows_plain {
        return "nvidia".into();
    }
    if windows_amd {
        return "amd".into();
    }
    if linux {
        return "linux".into();
    }
    let title = name.to_ascii_lowercase();
    if title.contains("amd") || title.contains("radeon") {
        return "amd".into();
    }
    if title.contains("linux") || title.contains("proton") {
        return "linux".into();
    }
    let _ = body;
    "nvidia".into()
}

/// True when a release carries a build for the channel.
///
/// One release can serve several channels at once (`v1.2.1` ships Windows,
/// Windows-AMD and Linux zips), so this asks about assets rather than the label.
pub fn release_serves(release: &ReleaseInfo, channel: &str) -> bool {
    if release
        .assets
        .iter()
        .any(|asset| asset_matches_channel(&asset.name, channel))
    {
        return true;
    }
    release.assets.is_empty() && release.channel == channel
}

/// Newest releases for a channel, for the calibration sheet.
pub fn summaries_for_channel(
    releases: &[ReleaseInfo],
    channel: &str,
    limit: usize,
) -> Vec<super::ReleaseSummary> {
    let mut matching: Vec<&ReleaseInfo> = releases
        .iter()
        .filter(|release| release_serves(release, channel))
        .collect();
    matching.sort_by_key(|release| std::cmp::Reverse(version_key(&release.version)));
    matching
        .into_iter()
        .take(limit)
        .map(|release| super::ReleaseSummary {
            version: release.version.clone(),
            tag: release.tag.clone(),
            title: release.title.clone(),
            prerelease: release.prerelease,
            published_at: release.published_at.clone(),
        })
        .collect()
}

/// Extracts `Name -> SHA-256` pairs from a release body.
///
/// Two shapes are supported, both used by the project's release notes:
/// a markdown table row with a backticked file name, and a bullet such as
/// `**Windows NVIDIA `larp.exe` (...) SHA-256:** `HEX``.
pub fn parse_sha_map(body: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw_line in body.lines() {
        let line = raw_line.trim_start_matches(['>', ' ']).trim();
        if line.is_empty() {
            continue;
        }
        let hashes = hex_tokens(line);
        if hashes.is_empty() {
            continue;
        }
        let names = file_tokens(line);
        let channel_hint = {
            let lower = line.to_ascii_lowercase();
            if lower.contains("linux") || lower.contains("proton") {
                "linux"
            } else if lower.contains("amd") {
                "amd"
            } else {
                "nvidia"
            }
        };
        for hash in hashes {
            for name in &names {
                map.insert(name.clone(), hash.clone());
                map.insert(format!("{name}@{channel_hint}"), hash.clone());
            }
            if names.is_empty() && line.contains("larp.exe") {
                map.insert(format!("larp.exe@{channel_hint}"), hash.clone());
            }
        }
    }
    map
}

/// 64-character lowercase/uppercase hex runs.
fn hex_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_hexdigit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_hexdigit() {
                index += 1;
            }
            if index - start == 64 {
                tokens.push(bytes[start..index].iter().collect::<String>().to_ascii_uppercase());
            }
        } else {
            index += 1;
        }
    }
    tokens
}

/// Backticked tokens that look like release file names.
fn file_tokens(line: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('`') else { break };
        let token = after[..close].trim();
        let lower = token.to_ascii_lowercase();
        if lower.ends_with(".zip") || lower.ends_with(".exe") {
            if !lower.contains(' ') {
                names.push(token.to_string());
            }
        }
        rest = &after[close + 1..];
    }
    names
}

/// Parses the shader-cache label the release notes always carry.
pub fn parse_cache_label(body: &str) -> String {
    let upper = body.to_ascii_uppercase();
    for label in ["FULL", "PARTIAL", "NONE"] {
        let needle = format!("CACHE: **{label}**");
        let needle2 = format!("CACHE IMPACT FROM");
        if upper.contains(&needle) || upper.contains(&format!("**{label}**")) {
            return label.to_string();
        }
        let _ = needle2;
    }
    // Fall back to the "Shader Cache Compatibility: **X**" phrasing.
    if let Some(index) = upper.find("SHADER CACHE COMPATIBILITY") {
        let window = &upper[index..(index + 200).min(upper.len())];
        for label in ["FULL", "PARTIAL", "NONE"] {
            if window.contains(label) {
                return label.to_string();
            }
        }
    }
    String::new()
}

fn convert(raw: RawRelease) -> Option<ReleaseInfo> {
    let tag = raw.tag_name.trim().to_string();
    if tag.is_empty() || raw.draft {
        return None;
    }
    let name = raw.name.clone().unwrap_or_else(|| tag.clone());
    let body = raw.body.unwrap_or_default();
    let assets: Vec<ReleaseAsset> = raw
        .assets
        .iter()
        .filter_map(|asset| {
            let url = asset
                .browser_download_url
                .clone()
                .or_else(|| asset.download_url.clone())?;
            let name = asset.name.clone();
            if name.is_empty() {
                return None;
            }
            Some(ReleaseAsset {
                kind: asset_kind(&name, "").to_string(),
                name,
                url,
                size: asset.size,
            })
        })
        .collect();
    let channel = channel_of(&name, &body, &assets);
    let sha_map = parse_sha_map(&body);
    let cache_label = parse_cache_label(&body);
    let notes: String = body.chars().take(9000).collect();
    Some(ReleaseInfo {
        version: normalize_version(&tag),
        tag,
        title: name,
        notes,
        notes_truncated: body.chars().count() > 9000,
        published_at: raw
            .published_at
            .or(raw.created_at)
            .unwrap_or_default(),
        prerelease: raw.prerelease,
        draft: raw.draft,
        channel,
        assets,
        html_url: raw.html_url.unwrap_or_else(|| GITHUB_REPO.into()),
        cache_label,
        sha_map,
    })
}

/// `v1.1.12` / `1.1.12-amd` → `1.1.12`
pub fn normalize_version(tag: &str) -> String {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    trimmed
        .split(['-', '+'])
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

/// Numeric ordering key for a version string.
pub fn version_key(version: &str) -> (u32, u32, u32) {
    let normalized = normalize_version(version);
    let mut parts = normalized.split('.').map(|part| {
        part.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

async fn request(
    client: &reqwest::Client,
    base: &str,
    etag: &str,
    source: &str,
) -> (Option<Listing>, String) {
    let url = format!("{base}?per_page=30");
    let mut builder = client
        .get(&url)
        .header("User-Agent", "Mistvithra-LARP-Launcher")
        .header("Accept", "application/vnd.github+json");
    if !etag.is_empty() {
        builder = builder.header("If-None-Match", etag);
    }
    let response = match builder.send().await {
        Ok(response) => response,
        Err(error) => return (None, format!("网络请求失败：{error}")),
    };
    let status = response.status();
    let headers = response.headers().clone();
    let rate_remaining = header_i64(&headers, "x-ratelimit-remaining").unwrap_or(-1);
    let response_etag = headers
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();

    if status.as_u16() == 304 {
        return (
            Some(Listing {
                releases: Vec::new(),
                not_modified: true,
                etag: response_etag,
                rate_remaining,
                retry_at: 0,
                limited: false,
                source: source.to_string(),
            }),
            String::new(),
        );
    }
    if status.as_u16() == 403 || status.as_u16() == 429 {
        let retry_after = header_i64(&headers, "retry-after").unwrap_or(0);
        let reset = header_i64(&headers, "x-ratelimit-reset").unwrap_or(0);
        let retry_at = if reset > 0 {
            reset
        } else if retry_after > 0 {
            chrono::Local::now().timestamp() + retry_after
        } else {
            0
        };
        let detail = if rate_remaining >= 0 {
            format!("GitHub 限流（剩余 {rate_remaining} 次）")
        } else {
            "GitHub 拒绝请求（403/429）".into()
        };
        return (
            Some(Listing {
                releases: Vec::new(),
                not_modified: false,
                etag: String::new(),
                rate_remaining,
                retry_at,
                limited: true,
                source: source.to_string(),
            }),
            detail,
        );
    }
    if !status.is_success() {
        return (None, format!("{source} 返回 HTTP {}", status.as_u16()));
    }
    let text = match response.text().await {
        Ok(text) => text,
        Err(error) => return (None, format!("读取响应失败：{error}")),
    };
    let raw: Vec<RawRelease> = match serde_json::from_str(&text) {
        Ok(raw) => raw,
        Err(error) => return (None, format!("解析发布列表失败：{error}")),
    };
    let releases: Vec<ReleaseInfo> = raw.into_iter().filter_map(convert).collect();
    (
        Some(Listing {
            releases,
            not_modified: false,
            etag: response_etag,
            rate_remaining,
            retry_at: 0,
            limited: false,
            source: source.to_string(),
        }),
        String::new(),
    )
}

/// Lists releases, falling back to the Codeberg mirror when GitHub is unusable.
pub async fn list_releases(
    client: &reqwest::Client,
    etag: &str,
    mirror: &str,
) -> Result<Listing, String> {
    let prefer_codeberg = mirror == "codeberg";
    let mut errors: Vec<String> = Vec::new();
    let order: [(&str, &str); 2] = if prefer_codeberg {
        [(CODEBERG_API, "codeberg"), (GITHUB_API, "github")]
    } else {
        [(GITHUB_API, "github"), (CODEBERG_API, "codeberg")]
    };
    for (base, source) in order {
        let (listing, error) = request(client, base, etag, source).await;
        match listing {
            Some(listing) => {
                // A rate-limited answer from GitHub is worth retrying on the mirror.
                if listing.limited && source == "github" {
                    errors.push(error);
                    continue;
                }
                if listing.not_modified || !listing.releases.is_empty() {
                    return Ok(listing);
                }
                errors.push(format!("{source} 没有返回任何发布"));
            }
            None => errors.push(error),
        }
    }
    Err(errors.join("；"))
}

/// Picks the newest release for a channel.
///
/// Stable (non pre-release) releases win; a channel that only ships pre-releases
/// (the AMD test channel) still resolves, and the caller surfaces that fact.
pub fn pick_for_channel(releases: &[ReleaseInfo], channel: &str) -> Option<(ReleaseInfo, bool)> {
    let matching: Vec<&ReleaseInfo> = releases
        .iter()
        .filter(|release| release_serves(release, channel))
        .collect();
    if matching.is_empty() {
        return None;
    }
    let newest = |items: Vec<&ReleaseInfo>| -> Option<ReleaseInfo> {
        items
            .into_iter()
            .max_by_key(|release| version_key(&release.version))
            .cloned()
    };
    let stable: Vec<&ReleaseInfo> = matching
        .iter()
        .copied()
        .filter(|release| !release.prerelease)
        .collect();
    if let Some(release) = newest(stable) {
        return Some((release, false));
    }
    newest(matching).map(|release| (release, true))
}
