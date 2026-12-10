//! Release listing across every enabled source.
//!
//! Both source kinds return the same fields (GitHub REST v3 and Forgejo's
//! Gitea-compatible API), so one parser serves both. Requests run concurrently
//! with a per-source timeout: one dead mirror must not hide the others.

use super::{ReleaseAsset, ReleaseInfo};
use crate::config::UpdateSource;
use serde::Deserialize;
use std::time::Duration;

const PER_SOURCE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default)]
pub struct SourceError {
    pub source: String,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct Collected {
    /// Releases paired with the id of the source they came from.
    pub releases: Vec<(ReleaseInfo, String)>,
    pub errors: Vec<SourceError>,
    /// Sources that answered, successfully or not.
    pub attempted: usize,
    pub rate_remaining: i64,
    /// Unix seconds the API asked us to wait until, `0` when not limited.
    pub retry_at: i64,
}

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
    size: u64,
}

/// URL of the release list for one source.
pub fn list_url(source: &UpdateSource) -> String {
    let base = source.base.trim_end_matches('/');
    match source.kind.as_str() {
        "forgejo" => format!(
            "{base}/api/v1/repos/{}/{}/releases?limit=20",
            source.owner, source.repo
        ),
        _ => format!(
            "{base}/repos/{}/{}/releases?per_page=20",
            source.owner, source.repo
        ),
    }
}

/// Fetch every enabled source concurrently; failures become per-source errors.
pub async fn collect(client: &reqwest::Client, sources: &[UpdateSource]) -> Collected {
    let enabled: Vec<&UpdateSource> = sources.iter().filter(|s| s.enabled).collect();
    let mut result = Collected {
        rate_remaining: -1,
        attempted: enabled.len(),
        ..Collected::default()
    };
    if enabled.is_empty() {
        result.errors.push(SourceError {
            source: "(全部)".into(),
            error: "没有启用任何更新源".into(),
        });
        return result;
    }

    let requests = enabled.iter().map(|source| {
        let client = client.clone();
        let source = (*source).clone();
        async move {
            let url = list_url(&source);
            let response = tokio::time::timeout(
                PER_SOURCE_TIMEOUT,
                client
                    .get(&url)
                    .header("Accept", "application/json")
                    .send(),
            )
            .await;
            (source, url, response)
        }
    });
    let outcomes = futures_util::future::join_all(requests).await;

    for (source, url, outcome) in outcomes {
        let response = match outcome {
            Err(_) => {
                result.errors.push(SourceError {
                    source: source.name.clone(),
                    error: format!("超时（{} 秒无响应）", PER_SOURCE_TIMEOUT.as_secs()),
                });
                continue;
            }
            Ok(Err(error)) => {
                result.errors.push(SourceError {
                    source: source.name.clone(),
                    error: format!("网络错误：{error}"),
                });
                continue;
            }
            Ok(Ok(response)) => response,
        };

        let rate_remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<i64>().ok());
        if let Some(value) = rate_remaining {
            result.rate_remaining = value;
        }
        if let Some(seconds) = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<i64>().ok())
        {
            result.retry_at = chrono::Utc::now().timestamp() + seconds;
        }

        let status = response.status();
        if !status.is_success() {
            let reason = match status.as_u16() {
                401 | 403 => "无权限或被限流",
                404 => "仓库/接口不存在",
                _ => "请求失败",
            };
            result.errors.push(SourceError {
                source: source.name.clone(),
                error: format!("{reason}（HTTP {}）{url}", status.as_u16()),
            });
            continue;
        }

        match response.json::<Vec<RawRelease>>().await {
            Ok(list) => {
                for raw in list {
                    result
                        .releases
                        .push((parse_release(raw), source.id.clone()));
                }
            }
            Err(error) => result.errors.push(SourceError {
                source: source.name.clone(),
                error: format!("响应无法解析：{error}"),
            }),
        }
    }
    result
}

/// Turn one API object into the launcher's release model.
fn parse_release(raw: RawRelease) -> ReleaseInfo {
    let tag = raw.tag_name.trim().to_string();
    let version = crate::version::normalize(&tag);
    let notes = raw.body.unwrap_or_default();
    ReleaseInfo {
        title: raw.name.unwrap_or_else(|| tag.clone()),
        html_url: raw.html_url.unwrap_or_default(),
        cache_label: cache_label(&notes),
        sha_map: sha_map(&notes),
        notes_truncated: notes.chars().count() > 4000,
        notes,
        published_at: raw
            .published_at
            .or(raw.created_at)
            .unwrap_or_default(),
        prerelease: raw.prerelease,
        draft: raw.draft,
        assets: raw.assets.into_iter().map(parse_asset).collect(),
        tag,
        version,
        channel: String::new(),
        source: String::new(),
    }
}

fn parse_asset(raw: RawAsset) -> ReleaseAsset {
    let name = raw.name.trim().to_string();
    let url = raw
        .browser_download_url
        .or(raw.download_url)
        .unwrap_or_default();
    ReleaseAsset {
        kind: asset_kind(&name),
        name,
        url,
        size: raw.size,
    }
}

fn asset_kind(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".zip") && lower.contains("update") {
        "update".into()
    } else if lower.ends_with(".zip") && lower.contains("full") {
        "full".into()
    } else if lower.ends_with(".exe") {
        "exe".into()
    } else {
        "other".into()
    }
}

/// Shader-cache impact from the release notes: `NONE`, `PARTIAL`, `FULL`, or
/// empty when the notes say nothing (treated as unknown, never as FULL).
pub fn cache_label(notes: &str) -> String {
    let lower = notes.to_ascii_lowercase();
    for label in ["none", "partial", "full"] {
        if lower.contains(&format!("cache: {label}")) {
            return label.to_uppercase();
        }
    }
    String::new()
}

/// `sha256: <64 hex>` pairs mentioned in the notes, keyed by file name.
pub fn sha_map(notes: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    let mut pending_file: Option<String> = None;
    for line in notes.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("sha256:")
            .or_else(|| trimmed.strip_prefix("SHA256:"))
            .or_else(|| trimmed.strip_prefix("SHA-256:"))
        {
            let hash = rest
                .trim()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
                let key = pending_file.clone().unwrap_or_else(|| "?".into());
                map.insert(key, hash);
            }
            pending_file = None;
            continue;
        }
        if trimmed.to_ascii_lowercase().ends_with(".zip") {
            pending_file = Some(trimmed.trim_matches('`').to_string());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::UpdateSource;

    #[test]
    fn builds_the_right_list_url_for_both_kinds() {
        let github = UpdateSource::default();
        assert_eq!(
            list_url(&github),
            "https://api.github.com/repos/larpcity/larp/releases?per_page=20"
        );
        let forgejo = UpdateSource {
            kind: "forgejo".into(),
            base: "https://git.gtahub.st/".into(),
            owner: "gamingwithhomie69".into(),
            repo: "larpcity".into(),
            ..UpdateSource::default()
        };
        assert_eq!(
            list_url(&forgejo),
            "https://git.gtahub.st/api/v1/repos/gamingwithhomie69/larpcity/releases?limit=20"
        );
    }

    #[test]
    fn parses_the_shared_schema() {
        let raw: RawRelease = serde_json::from_str(
            r#"{
              "tag_name": "v1.2.4",
              "name": "v1.2.4 [Stable]",
              "prerelease": false,
              "draft": false,
              "published_at": "2026-05-01T10:00:00Z",
              "assets": [
                {"name": "larp-v1.2.4-windows-FULL.zip", "browser_download_url": "https://x/full.zip", "size": 10},
                {"name": "larp-v1.2.4-windows-UPDATE.zip", "download_url": "https://x/update.zip", "size": 5}
              ]
            }"#,
        )
        .expect("parse");
        let release = parse_release(raw);
        assert_eq!(release.version, "1.2.4");
        assert_eq!(release.assets.len(), 2);
        assert_eq!(release.assets[0].kind, "full");
        assert_eq!(release.assets[1].kind, "update");
        assert_eq!(release.assets[1].url, "https://x/update.zip");
        assert!(!release.prerelease);
    }

    #[test]
    fn keeps_unparseable_tags_as_they_are() {
        assert_eq!(crate::version::normalize("nightly-42"), "nightly-42");
        assert_eq!(crate::version::normalize("V1.2.3"), "1.2.3");
    }

    #[test]
    fn reads_cache_labels_and_hashes_from_notes() {
        let notes = "Cache: FULL\nlarp-v1.2.3-windows-UPDATE.zip\nsha256: \
                    0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";
        assert_eq!(cache_label(notes), "FULL");
        let map = sha_map(notes);
        assert_eq!(
            map.get("larp-v1.2.3-windows-UPDATE.zip").map(String::as_str),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(cache_label("no label here"), "");
    }
}
