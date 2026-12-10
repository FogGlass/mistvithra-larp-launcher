//! Which line a release belongs to, and which release is newest for a line.
//!
//! Nothing here is hard-coded: the keyword lists and the per-line asset regexes
//! come from the config file, so the rules can be adjusted without a rebuild.
//!
//! Attribution is *exclusive*: an asset is tested against the patterns in
//! `PATTERN_ORDER` (arc, then amd, then nv) and belongs to the first line that
//! matches. That ordering is what lets the NV pattern stay lookahead-free -
//! Rust's regex engine does not support lookaround.

use super::{ReleaseAsset, ReleaseInfo};
use crate::config::{CHANNEL_BETA, CHANNEL_STABLE, LINE_LINUX, PATTERN_ORDER};
use crate::version::SemVer;
use regex::Regex;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// A release that is the best candidate for a line, plus where it came from.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub release: ReleaseInfo,
    pub source: String,
    pub channel: String,
}

/// Everything a user can tune about attribution, pulled out of the config once.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub keywords: BTreeMap<String, Vec<String>>,
    pub patterns: BTreeMap<String, String>,
}

impl Rules {
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self {
            keywords: config.line_keywords.clone(),
            patterns: config.asset_patterns.clone(),
        }
    }

    fn pattern(&self, line: &str) -> Option<Regex> {
        let text = self.patterns.get(line)?;
        Regex::new(text).ok()
    }

    /// Lines whose keyword appears in the tag, the title or an asset name.
    pub fn keywords_in(&self, release: &ReleaseInfo) -> Vec<String> {
        let haystack = release_haystack(release);
        self.keywords
            .iter()
            .filter(|(_, words)| {
                words
                    .iter()
                    .any(|word| !word.trim().is_empty() && haystack.contains(&word.to_lowercase()))
            })
            .map(|(line, _)| line.clone())
            .collect()
    }

    /// The line an asset name belongs to, honouring the specificity order.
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

    /// Assets of a release that belong to `line` under the exclusive rules.
    pub fn assets_for(&self, release: &ReleaseInfo, line: &str) -> Vec<ReleaseAsset> {
        release
            .assets
            .iter()
            .filter(|asset| self.line_of_asset(&asset.name).as_deref() == Some(line))
            .cloned()
            .collect()
    }

    /// Whether a release can install `line` at all.
    ///
    /// An asset match is authoritative (the real Windows packages carry no
    /// "nvidia" word); keywords catch releases whose assets are named loosely.
    pub fn release_serves(&self, release: &ReleaseInfo, line: &str) -> bool {
        if !self.assets_for(release, line).is_empty() {
            return true;
        }
        self.keywords_in(release).iter().any(|found| found == line)
    }

    /// True when the release carries Linux assets (or is tagged as a Linux build).
    pub fn is_linux(&self, release: &ReleaseInfo) -> bool {
        if release
            .assets
            .iter()
            .any(|asset| asset.name.to_lowercase().contains("linux"))
        {
            return true;
        }
        self.keywords
            .get(LINE_LINUX)
            .map(|words| {
                let haystack = release_haystack(release);
                words
                    .iter()
                    .any(|word| !word.trim().is_empty() && haystack.contains(&word.to_lowercase()))
            })
            .unwrap_or(false)
    }
}

fn release_haystack(release: &ReleaseInfo) -> String {
    let mut text = String::with_capacity(128);
    text.push_str(&release.tag.to_lowercase());
    text.push(' ');
    text.push_str(&release.title.to_lowercase());
    for asset in &release.assets {
        text.push(' ');
        text.push_str(&asset.name.to_lowercase());
    }
    text
}

/// Order two releases newest-first: semantic version when both tags parse, then
/// the publication date, which is all that is left for odd tags.
pub fn compare_releases(left: &ReleaseInfo, right: &ReleaseInfo) -> Ordering {
    match (SemVer::parse(&left.version), SemVer::parse(&right.version)) {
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

/// Newest release for a line, honouring the channel rules.
///
/// `include_beta` widens the pool to prereleases *of the same line*; a Linux
/// prerelease can never become a candidate because it serves no Windows line.
pub fn pick_release(
    releases: &[(ReleaseInfo, String)],
    line: &str,
    include_beta: bool,
    rules: &Rules,
) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for (release, source) in releases {
        if release.draft {
            continue;
        }
        if rules.is_linux(release) && rules.assets_for(release, line).is_empty() {
            continue;
        }
        if !rules.release_serves(release, line) {
            continue;
        }
        if release.prerelease && !include_beta {
            continue;
        }
        let channel = if release.prerelease {
            CHANNEL_BETA
        } else {
            CHANNEL_STABLE
        };
        let candidate = Candidate {
            release: release.clone(),
            source: source.clone(),
            channel: channel.to_string(),
        };
        best = match best {
            None => Some(candidate),
            Some(current) => {
                match compare_releases(&candidate.release, &current.release) {
                    // Equal versions: keep the one from the earlier source, so
                    // the result is stable across checks.
                    Ordering::Greater => Some(candidate),
                    _ => Some(current),
                }
            }
        };
    }
    best
}

/// Newest releases for a line, for the calibration sheet.
pub fn summaries(
    releases: &[(ReleaseInfo, String)],
    line: &str,
    rules: &Rules,
    limit: usize,
) -> Vec<super::ReleaseSummary> {
    let mut matching: Vec<&(ReleaseInfo, String)> = releases
        .iter()
        .filter(|(release, _)| !release.draft && rules.release_serves(release, line))
        .collect();
    matching.sort_by(|a, b| compare_releases(&b.0, &a.0));
    matching
        .into_iter()
        .take(limit)
        .map(|(release, _)| super::ReleaseSummary {
            version: release.version.clone(),
            tag: release.tag.clone(),
            title: release.title.clone(),
            prerelease: release.prerelease,
            published_at: release.published_at.clone(),
        })
        .collect()
}

/// Result of choosing a download for a line: exactly one, none, or several.
pub enum AssetChoice {
    One(ReleaseAsset),
    None,
    Many(Vec<ReleaseAsset>),
}

/// Pick the archive to install.
///
/// A line change always needs a FULL package; within a line an UPDATE package is
/// preferred because it is a fraction of the download. Ambiguity is reported
/// instead of guessed.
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
    let want = |asset: &ReleaseAsset, kind: &str| asset.kind == kind;
    let preferred: Vec<ReleaseAsset> = if needs_full {
        assets.iter().filter(|a| want(a, "full")).cloned().collect()
    } else {
        let update: Vec<ReleaseAsset> = assets.iter().filter(|a| want(a, "update")).cloned().collect();
        if update.is_empty() {
            assets.iter().filter(|a| want(a, "full")).cloned().collect()
        } else {
            update
        }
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
    use crate::config::{default_asset_patterns, default_line_keywords};
    use std::collections::BTreeMap;

    fn rules() -> Rules {
        Rules {
            keywords: default_line_keywords(),
            patterns: default_asset_patterns(),
        }
    }

    fn asset(name: &str) -> ReleaseAsset {
        ReleaseAsset {
            name: name.into(),
            url: format!("https://example.invalid/{name}"),
            size: 1,
            kind: if name.to_lowercase().contains("full") {
                "full".into()
            } else {
                "update".into()
            },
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
    fn attributes_the_real_windows_packages_to_nv() {
        let r = rules();
        assert_eq!(
            r.line_of_asset("larp-v1.2.4-windows-FULL.zip").as_deref(),
            Some("nv")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.2.4-windows-UPDATE.zip").as_deref(),
            Some("nv")
        );
    }

    #[test]
    fn attributes_amd_and_arc_without_stealing_nv() {
        let r = rules();
        assert_eq!(
            r.line_of_asset("larp-v1.3.0-amd-windows-amd-FULL.zip").as_deref(),
            Some("amd")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.3.0-windows-arc-FULL.zip").as_deref(),
            Some("arc")
        );
        assert_eq!(
            r.line_of_asset("larp-v1.3.0-intel-windows-FULL.zip").as_deref(),
            Some("arc")
        );
        assert_eq!(r.line_of_asset("larp-v1.3.0-linux-linux-FULL.zip"), None);
    }

    #[test]
    fn linux_releases_never_serve_a_windows_line() {
        let (rules, linux) = (
            rules(),
            release("v1.2.4-linux", true, &["larp-v1.2.4-linux-linux-FULL.zip"]),
        );
        assert!(rules.is_linux(&linux));
        assert!(!rules.release_serves(&linux, "nv"));
        let pool = vec![(linux, "github".to_string())];
        assert!(pick_release(&pool, "nv", true, &rules).is_none());
    }

    #[test]
    fn stable_suppresses_beta_until_enabled() {
        let r = rules();
        let stable = release("v1.2.4", false, &["larp-v1.2.4-windows-FULL.zip"]);
        let beta = release("v1.3.0", true, &["larp-v1.3.0-windows-FULL.zip"]);
        let pool = vec![
            (beta.clone(), "github".to_string()),
            (stable, "github".to_string()),
        ];
        let chosen = pick_release(&pool, "nv", false, &r).expect("stable");
        assert_eq!(chosen.release.version, "1.2.4");
        assert_eq!(chosen.channel, CHANNEL_STABLE);
        let chosen = pick_release(&pool, "nv", true, &r).expect("beta");
        assert_eq!(chosen.release.version, "1.3.0");
        assert_eq!(chosen.channel, CHANNEL_BETA);
    }

    #[test]
    fn a_beta_for_another_line_is_not_a_candidate() {
        let r = rules();
        let amd_beta = release("v9.0.0-amd", true, &["larp-v9.0.0-amd-windows-amd-FULL.zip"]);
        let pool = vec![(amd_beta, "github".to_string())];
        assert!(pick_release(&pool, "nv", true, &r).is_none());
        assert!(pick_release(&pool, "amd", true, &r).is_some());
    }

    #[test]
    fn falls_back_to_publication_date_for_unparseable_tags() {
        let mut older = release("nightly-1", false, &["larp-v-nightly-windows-FULL.zip"]);
        older.version = "nightly-1".into();
        older.published_at = "2026-01-01T00:00:00Z".into();
        let mut newer = release("nightly-2", false, &["larp-v-nightly-windows-FULL.zip"]);
        newer.version = "nightly-2".into();
        newer.published_at = "2026-02-01T00:00:00Z".into();
        assert_eq!(compare_releases(&newer, &older), Ordering::Greater);
        let pool = vec![
            (older, "github".to_string()),
            (newer, "github".to_string()),
        ];
        let chosen = pick_release(&pool, "nv", false, &rules()).expect("candidate");
        assert_eq!(chosen.release.version, "nightly-2");
    }

    #[test]
    fn semver_wins_over_dates() {
        let mut older = release("v1.2.2", false, &["larp-v1.2.2-windows-FULL.zip"]);
        older.published_at = "2026-05-01T00:00:00Z".into();
        let mut newer = release("v1.10.0", false, &["larp-v1.10.0-windows-FULL.zip"]);
        newer.published_at = "2026-01-01T00:00:00Z".into();
        assert_eq!(compare_releases(&newer, &older), Ordering::Greater);
    }

    #[test]
    fn reports_zero_and_multiple_assets_instead_of_guessing() {
        let r = rules();
        let none = release("v1.2.4", false, &["larp-v1.2.4-linux-FULL.zip"]);
        assert!(matches!(choose_asset(&none, "nv", &r, false), AssetChoice::None));

        let many = release(
            "v1.2.4",
            false,
            &[
                "larp-v1.2.4-windows-UPDATE.zip",
                "larp-v1.2.4-windows-extra-UPDATE.zip",
            ],
        );
        match choose_asset(&many, "nv", &r, false) {
            AssetChoice::Many(list) => assert_eq!(list.len(), 2),
            _ => panic!("expected ambiguity"),
        }

        let one = release(
            "v1.2.4",
            false,
            &["larp-v1.2.4-windows-UPDATE.zip", "larp-v1.2.4-windows-FULL.zip"],
        );
        match choose_asset(&one, "nv", &r, false) {
            AssetChoice::One(asset) => assert!(asset.name.contains("UPDATE")),
            _ => panic!("expected the UPDATE package"),
        }
        match choose_asset(&one, "nv", &r, true) {
            AssetChoice::One(asset) => assert!(asset.name.contains("FULL")),
            _ => panic!("expected the FULL package"),
        }
    }

    #[test]
    fn keywords_are_configuration_not_code() {
        let mut keywords: BTreeMap<String, Vec<String>> = default_line_keywords();
        keywords.insert("nv".into(), vec!["green-team".into()]);
        let rules = Rules {
            keywords,
            patterns: default_asset_patterns(),
        };
        let mut release = release("v1.2.4", false, &[]);
        release.title = "Green-Team build".into();
        assert!(rules.release_serves(&release, "nv"));
    }
}
