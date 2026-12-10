//! Which line a release serves, and which release wins.
//!
//! Lines are decided by **asset names only** (never by the tag): a release may
//! carry NV, AMD, ARC or Linux archives, and the Windows launcher ignores the
//! Linux ones. The per-line regexes live in the config file.
//!
//! Tag ordering follows the upstream scheme:
//! `v1.3.1 > v1.3.1-rc.3-test1 > v1.3.1-rc.3 > v1.3.1-rc.2 > v1.3.0`.

use super::{ReleaseAsset, ReleaseInfo};
use crate::config::{
    CHANNEL_BETA, CHANNEL_STABLE, LINE_AMD, LINE_ARC, LINE_LINUX, LINE_NV, PATTERN_ORDER,
};
use regex::Regex;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// A release that fits a line, plus its channel.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub release: ReleaseInfo,
    pub channel: String,
    /// Base version without `-rc.N` / `-testN`.
    pub base: String,
    /// The release only ships an UPDATE archive.
    pub update_only: bool,
}

/// Everything about matching that the user can tune.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub patterns: BTreeMap<String, String>,
}

impl Rules {
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self {
            patterns: config.asset_patterns.clone(),
        }
    }

    fn pattern(&self, line: &str) -> Option<Regex> {
        Regex::new(self.patterns.get(line)?).ok()
    }

    /// Line an asset belongs to, or `None` when it is not a Windows package.
    ///
    /// Linux archives are matched explicitly so they can be recognised and
    /// discarded instead of being mistaken for something else.
    pub fn line_of_asset(&self, name: &str) -> Option<String> {
        for line in PATTERN_ORDER {
            if let Some(pattern) = self.pattern(line) {
                if pattern.is_match(name) {
                    return Some(line.to_string());
                }
            }
        }
        None
    }

    pub fn is_linux_asset(&self, name: &str) -> bool {
        self.pattern(LINE_LINUX)
            .is_some_and(|pattern| pattern.is_match(name))
    }

    /// Assets of a release that belong to `line`.
    pub fn assets_for(&self, release: &ReleaseInfo, line: &str) -> Vec<ReleaseAsset> {
        release
            .assets
            .iter()
            .filter(|asset| self.line_of_asset(&asset.name).as_deref() == Some(line))
            .cloned()
            .collect()
    }

    /// Whether the release can be installed for `line` at all.
    pub fn release_serves(&self, release: &ReleaseInfo, line: &str) -> bool {
        !self.assets_for(release, line).is_empty()
    }
}

/// One parsed tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagVersion {
    pub base: (u64, u64, u64),
    /// `amd`, `arc`, `linux` when the tag names a line.
    pub line: Option<String>,
    pub rc: Option<u64>,
    pub test: Option<u64>,
}

impl TagVersion {
    pub fn parse(tag: &str) -> Option<Self> {
        static RE: OnceLock<Regex> = OnceLock::new();
        let regex = RE.get_or_init(|| {
            Regex::new(
                r"^v(\d+)\.(\d+)\.(\d+)(?:-(amd|arc|linux))?(?:-rc\.(\d+))?(?:-(test\d+))?$",
            )
            .expect("valid regex")
        });
        let caps = regex.captures(tag.trim())?;
        let number = |index: usize| caps.get(index).map(|m| m.as_str());
        Some(TagVersion {
            base: (
                number(1)?.parse().ok()?,
                number(2)?.parse().ok()?,
                number(3)?.parse().ok()?,
            ),
            line: number(4).map(|value| value.to_string()),
            rc: number(5).and_then(|value| value.parse().ok()),
            test: number(6)
                .and_then(|value| value.strip_prefix("test"))
                .and_then(|value| value.parse().ok()),
        })
    }

    /// Stable beats any rc; higher rc wins; a `-testN` suffix outranks the same
    /// rc without it, and a higher test number outranks a lower one.
    pub fn key(&self) -> (u64, u64, u64, u8, u64, u8, u64) {
        (
            self.base.0,
            self.base.1,
            self.base.2,
            // A stable tag outranks every rc of the same base version.
            if self.rc.is_none() { 1 } else { 0 },
            self.rc.unwrap_or(0),
            if self.test.is_some() { 1 } else { 0 },
            self.test.unwrap_or(0),
        )
    }

    pub fn base_string(&self) -> String {
        format!("{}.{}.{}", self.base.0, self.base.1, self.base.2)
    }
}

/// Compare two releases newest-first.
pub fn compare_releases(left: &ReleaseInfo, right: &ReleaseInfo) -> Ordering {
    match (TagVersion::parse(&left.tag), TagVersion::parse(&right.tag)) {
        (Some(a), Some(b)) => a.key().cmp(&b.key()),
        _ => match (timestamp(&left.published_at), timestamp(&right.published_at)) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => left.published_at.cmp(&right.published_at),
        },
    }
}

fn timestamp(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text.trim())
        .ok()
        .map(|value| value.timestamp())
}

/// The stable release (newest draft=false + prerelease=false) and the newest
/// prerelease for a line.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub stable: Option<Candidate>,
    pub beta: Option<Candidate>,
    /// The newest stable exists but ships no archive for this line.
    pub stable_missing_for_line: bool,
}

impl Selection {
    /// The release to offer, honouring "include betas".
    pub fn chosen(&self, include_beta: bool) -> Option<Candidate> {
        match (&self.stable, &self.beta) {
            (Some(stable), Some(beta)) if include_beta => {
                match compare_releases(&beta.release, &stable.release) {
                    Ordering::Greater => Some(beta.clone()),
                    _ => Some(stable.clone()),
                }
            }
            (Some(stable), _) => Some(stable.clone()),
            (None, Some(beta)) if include_beta => Some(beta.clone()),
            _ => None,
        }
    }
}

fn candidate_for(release: &ReleaseInfo, line: &str, rules: &Rules) -> Option<Candidate> {
    let assets = rules.assets_for(release, line);
    if assets.is_empty() {
        return None;
    }
    let update_only = !assets.iter().any(|asset| asset.kind == "full");
    let base = TagVersion::parse(&release.tag)
        .map(|tag| tag.base_string())
        .unwrap_or_else(|| release.version.clone());
    Some(Candidate {
        release: release.clone(),
        channel: if release.prerelease {
            CHANNEL_BETA
        } else {
            CHANNEL_STABLE
        }
        .to_string(),
        base,
        update_only,
    })
}

/// Find the stable and beta candidates for a line.
pub fn select(releases: &[ReleaseInfo], line: &str, rules: &Rules) -> Selection {
    let mut newest_stable: Option<&ReleaseInfo> = None;
    let mut newest_beta: Option<Candidate> = None;

    for release in releases {
        if release.draft {
            continue;
        }
        if release.prerelease {
            if let Some(candidate) = candidate_for(release, line, rules) {
                newest_beta = match newest_beta {
                    None => Some(candidate),
                    Some(current) => {
                        if compare_releases(&candidate.release, &current.release) == Ordering::Greater
                        {
                            Some(candidate)
                        } else {
                            Some(current)
                        }
                    }
                };
            }
            continue;
        }
        // Stable pool: the newest stable release overall; whether it serves the
        // line is decided afterwards, exactly as the spec asks.
        newest_stable = match newest_stable {
            None => Some(release),
            Some(current) => {
                if compare_releases(release, current) == Ordering::Greater {
                    Some(release)
                } else {
                    Some(current)
                }
            }
        };
    }

    let stable = newest_stable.and_then(|release| candidate_for(release, line, rules));
    Selection {
        stable_missing_for_line: stable.is_none() && newest_stable.is_some(),
        stable,
        beta: newest_beta,
    }
}

/// Newest releases for a line, for the calibration sheet.
pub fn summaries(
    releases: &[ReleaseInfo],
    line: &str,
    rules: &Rules,
    limit: usize,
) -> Vec<super::ReleaseSummary> {
    let mut matching: Vec<&ReleaseInfo> = releases
        .iter()
        .filter(|release| !release.draft && rules.release_serves(release, line))
        .collect();
    matching.sort_by(|a, b| compare_releases(b, a));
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

/// Result of choosing a download: exactly one, none, or several.
pub enum AssetChoice {
    One(ReleaseAsset),
    None,
    Many(Vec<ReleaseAsset>),
}

/// Pick the archive to install.
///
/// A line change or a fresh install needs a FULL package; within a line an
/// UPDATE package is preferred. A release that only ships an UPDATE archive can
/// never serve a line change - that is reported, not worked around.
pub fn choose_asset(
    release: &ReleaseInfo,
    line: &str,
    rules: &Rules,
    needs_full: bool,
) -> AssetChoice {
    let assets = rules.assets_for(release, line);
    if assets.is_empty() {
        return AssetChoice::None;
    }
    let full: Vec<ReleaseAsset> = assets
        .iter()
        .filter(|asset| asset.kind == "full")
        .cloned()
        .collect();
    let update: Vec<ReleaseAsset> = assets
        .iter()
        .filter(|asset| asset.kind == "update")
        .cloned()
        .collect();

    let preferred = if needs_full {
        full
    } else if !update.is_empty() {
        update
    } else {
        full
    };
    match preferred.len() {
        1 => AssetChoice::One(preferred.into_iter().next().unwrap()),
        0 => AssetChoice::None,
        _ => AssetChoice::Many(preferred),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_asset_patterns;

    fn rules() -> Rules {
        Rules {
            patterns: default_asset_patterns(),
        }
    }

    fn asset(name: &str) -> ReleaseAsset {
        ReleaseAsset {
            name: name.into(),
            url: format!("https://example.invalid/{name}"),
            size: 1,
            kind: if name.to_lowercase().contains("update") {
                "update".into()
            } else {
                "full".into()
            },
            mirrors: BTreeMap::new(),
        }
    }

    fn release(tag: &str, prerelease: bool, assets: &[&str]) -> ReleaseInfo {
        ReleaseInfo {
            tag: tag.into(),
            version: tag.trim_start_matches('v').to_string(),
            title: tag.into(),
            published_at: "2026-01-01T00:00:00Z".into(),
            prerelease,
            assets: assets.iter().map(|name| asset(name)).collect(),
            ..ReleaseInfo::default()
        }
    }

    #[test]
    fn lines_come_from_asset_names_only() {
        let r = rules();
        assert_eq!(
            r.line_of_asset("larp-v1.3.1-rc.3-windows-FULL.zip").as_deref(),
            Some("nv")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.3.1-rc.3-test1-windows-nvidia-UPDATE.zip").as_deref(),
            Some("nv")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.3.0-amd-windows-amd-FULL.zip").as_deref(),
            Some("amd")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.3.1-arc-rc.3-windows-arc-UPDATE.zip").as_deref(),
            Some("arc")
        );
        assert!(r.is_linux_asset("larp-v1.3.1-linux-rc.1-linux-FULL.zip"));
        assert_eq!(r.line_of_asset("larp-v1.3.1-linux-rc.1-linux-FULL.zip"), None);
    }

    #[test]
    fn a_release_without_our_line_is_skipped() {
        let r = rules();
        let amd_only = release("v1.3.0-amd", true, &["larp-v1.3.0-amd-windows-amd-FULL.zip"]);
        assert!(!r.release_serves(&amd_only, "nv"));
        let selection = select(&[amd_only.clone()], "nv", &r);
        assert!(selection.beta.is_none());
        assert!(select(&[amd_only.clone()], "amd", &r).beta.is_some());
    }

    #[test]
    fn tags_order_by_rc_and_test() {
        let order = [
            "v1.3.1",
            "v1.3.1-rc.3-test1",
            "v1.3.1-rc.3",
            "v1.3.1-rc.2",
            "v1.3.0",
        ];
        for pair in order.windows(2) {
            let newer = TagVersion::parse(pair[0]).expect(pair[0]);
            let older = TagVersion::parse(pair[1]).expect(pair[1]);
            assert_eq!(
                newer.key().cmp(&older.key()),
                Ordering::Greater,
                "{} should outrank {}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn parses_the_line_and_base_versions() {
        let tag = TagVersion::parse("v1.3.1-amd-rc.3").expect("tag");
        assert_eq!(tag.base_string(), "1.3.1");
        assert_eq!(tag.line.as_deref(), Some("amd"));
        assert_eq!(tag.rc, Some(3));
        assert_eq!(tag.test, None);
        assert!(TagVersion::parse("nightly-1").is_none());
    }

    #[test]
    fn stable_is_the_newest_non_prerelease() {
        let r = rules();
        let pool = vec![
            release("v1.3.0", false, &["larp-v1.3.0-windows-FULL.zip"]),
            release("v1.3.1-rc.2", true, &["larp-v1.3.1-rc.2-windows-FULL.zip"]),
        ];
        let selection = select(&pool, "nv", &r);
        assert_eq!(selection.stable.as_ref().unwrap().release.version, "1.3.0");
        assert_eq!(selection.beta.as_ref().unwrap().release.version, "1.3.1-rc.2");
        let chosen = selection.chosen(false).expect("stable");
        assert_eq!(chosen.release.version, "1.3.0");
        let chosen = selection.chosen(true).expect("beta");
        assert_eq!(chosen.release.version, "1.3.1-rc.2");
        assert_eq!(chosen.channel, CHANNEL_BETA);
    }

    #[test]
    fn a_stable_without_our_line_is_reported() {
        let r = rules();
        let pool = vec![release("v1.3.1", false, &["larp-v1.3.1-amd-windows-amd-FULL.zip"])];
        let selection = select(&pool, "nv", &r);
        assert!(selection.stable.is_none());
        assert!(selection.stable_missing_for_line);
    }

    #[test]
    fn update_only_releases_cannot_cross_lines() {
        let r = rules();
        let only_update = release(
            "v1.3.1-rc.3-test1",
            true,
            &["larp-v1.3.1-rc.3-test1-windows-nvidia-UPDATE.zip"],
        );
        match choose_asset(&only_update, "nv", &r, true) {
            AssetChoice::None => {}
            _ => panic!("an UPDATE cannot be used for a line change"),
        }
        match choose_asset(&only_update, "nv", &r, false) {
            AssetChoice::One(asset) => assert!(asset.name.contains("UPDATE")),
            _ => panic!("expected the UPDATE package"),
        }
    }

    #[test]
    fn prefers_update_but_keeps_full_available() {
        let r = rules();
        let both = release(
            "v1.3.0",
            false,
            &[
                "larp-v1.3.0-windows-FULL.zip",
                "larp-v1.3.0-windows-UPDATE.zip",
            ],
        );
        match choose_asset(&both, "nv", &r, false) {
            AssetChoice::One(asset) => assert!(asset.name.contains("UPDATE")),
            _ => panic!("expected UPDATE"),
        }
        match choose_asset(&both, "nv", &r, true) {
            AssetChoice::One(asset) => assert!(asset.name.contains("FULL")),
            _ => panic!("expected FULL"),
        }
    }

    #[test]
    fn ambiguity_is_reported_not_guessed() {
        let r = rules();
        let many = release(
            "v1.3.0",
            false,
            &[
                "larp-v1.3.0-windows-UPDATE.zip",
                "larp-v1.3.0-extra-windows-UPDATE.zip",
            ],
        );
        match choose_asset(&many, "nv", &r, false) {
            AssetChoice::Many(list) => assert_eq!(list.len(), 2),
            _ => panic!("expected ambiguity"),
        }
    }
}
