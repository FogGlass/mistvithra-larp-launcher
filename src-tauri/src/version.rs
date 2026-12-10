//! Version identity of the installed LARPCITY runtime.
//!
//! The launcher never invents a version: it reads one from the strongest source
//! available and derives the update relation from a numeric comparison. The
//! stored `installed_version` in the config is only a *cache* of that reading,
//! refreshed on every start.
//!
//! Sources, strongest first:
//!
//! 1. `VERSIONINFO` of `bin\larp.exe` — authoritative, but current LARPCITY builds
//!    ship without a version resource, so this is usually empty.
//! 2. `BUILD.txt` in the install root, e.g. `LARPCITY v1.2.2 (FULL — Windows NVIDIA (main))`.
//!    Every release package carries it, and an UPDATE package rewrites it too.
//! 3. A SHA-256 record the launcher wrote after applying or calibrating a version.
//! 4. `larp.exe --version` — current builds print the *crate* version (`larp 0.1.0`),
//!    not the release version, so it is only a last resort.
//! 5. `config.installedVersion` — the value before this module existed.
//!
//! Externally replacing `bin\larp.exe` is detected from the hash independently of
//! which source produced the version, so a manual update is recognised instead of
//! silently keeping a stale number.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;

pub const SOURCE_VERSION_INFO: &str = "version-info";
pub const SOURCE_MANIFEST: &str = "manifest";
pub const SOURCE_PLAYLOG: &str = "playlog";
pub const SOURCE_RECORD: &str = "record";
pub const SOURCE_CLI: &str = "cli";
pub const SOURCE_CONFIG: &str = "config";
pub const SOURCE_UNKNOWN: &str = "unknown";

pub const RELATION_NEWER: &str = "newer";
pub const RELATION_EQUAL: &str = "equal";
pub const RELATION_OLDER: &str = "older";
pub const RELATION_UNKNOWN: &str = "unknown";

/// A parsed `MAJOR.MINOR.PATCH`. Anything after `-` or `+` is channel metadata
/// (`1.2.2-amd`), not part of the ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Parses `1.2.2`, `v1.2.2`, `1.2.2-amd`, `V1.10.0+abc`.
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim().trim_start_matches(['v', 'V']);
        let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
        let mut parts = core.split('.');
        let first = parts.next()?;
        // Reject blank input and words: a version needs at least one digit.
        if !first.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        let major = parse_segment(first)?;
        let minor = match parts.next() {
            Some(segment) => parse_segment(segment)?,
            None => 0,
        };
        let patch = match parts.next() {
            Some(segment) => parse_segment(segment)?,
            None => 0,
        };
        Some(SemVer {
            major,
            minor,
            patch,
        })
    }

    pub fn as_tag(&self) -> String {
        format!("v{}.{}.{}", self.major, self.minor, self.patch)
    }

    pub fn key(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

fn parse_segment(text: &str) -> Option<u64> {
    if text.is_empty() {
        return Some(0);
    }
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Numeric comparison of two version strings, `None` when either is unreadable.
///
/// Segments compare as numbers, so `1.10.0 > 1.9.0` (a string comparison would
/// get that backwards) and `1.1.9 < 1.1.12`.
pub fn compare(left: &str, right: &str) -> Option<Ordering> {
    let a = SemVer::parse(left)?;
    let b = SemVer::parse(right)?;
    Some(a.key().cmp(&b.key()))
}

/// `newer` / `equal` / `older` / `unknown` for the installed -> latest direction.
/// `v1.2.3-beta` -> `1.2.3`: the tag as a comparable version string.
pub fn normalize(tag: &str) -> String {
    let trimmed = tag.trim();
    let core = trimmed.trim_start_matches(['v', 'V']);
    // Only a real version loses its pre-release suffix; a tag like
    // `nightly-42` is kept verbatim, so the UI still shows what upstream calls it.
    match core.split(['-', '+']).next() {
        Some(head) if SemVer::parse(head).is_some() => head.to_string(),
        _ => trimmed.to_string(),
    }
}

/// Numeric ordering key, `(0, 0, 0)` when the text is not a version.
pub fn sort_key(version: &str) -> (u32, u32, u32) {
    let normalized = normalize(version);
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

pub fn relation(installed: &str, latest: &str) -> &'static str {
    if installed.trim().is_empty() || latest.trim().is_empty() {
        return RELATION_UNKNOWN;
    }
    match compare(installed, latest) {
        Some(Ordering::Less) => RELATION_NEWER,
        Some(Ordering::Equal) => RELATION_EQUAL,
        Some(Ordering::Greater) => RELATION_OLDER,
        None => RELATION_UNKNOWN,
    }
}

/// What the launcher knows about the runtime on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    /// `v1.2.2`, or empty when nothing could be trusted.
    pub version: String,
    /// One of the `SOURCE_*` constants.
    pub source: String,
    pub hash: String,
    /// The executable changed outside the launcher.
    pub modified: bool,
    /// Only the executable moved while the manifest kept a version we already
    /// recorded: the label may not describe this binary any more.
    pub uncertain: bool,
}


/// SHA-256 of `bin\larp.exe`, empty when the file is missing.
/// SHA-256 of an arbitrary file, lowercase hex; empty on failure.
pub fn file_hash(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(format!("{:x}", hasher.finalize()))
}

pub fn exe_hash(install: &Path) -> String {
    let exe = install.join("bin").join("larp.exe");
    if !exe.is_file() {
        return String::new();
    }
    crate::sys::sha256_file(&exe).unwrap_or_default()
}

fn cli_version(install: &Path) -> Option<String> {
    let exe = install.join("bin").join("larp.exe");
    if !exe.is_file() {
        return None;
    }
    let (code, stdout, stderr) = crate::sys::run_capture(&exe, &["--version".to_string()], Some(install), &[]).ok()?;
    if code != 0 {
        return None;
    }
    let text = format!("{stdout}{stderr}");
    // Accept `LarpCity v1.2.2` / `larp 1.2.2` / a bare version.
    for token in text.split_whitespace() {
        let candidate = token.trim();
        if let Some(parsed) = SemVer::parse(candidate) {
            // Release versions are 1.x and up; `0.1.0` is the crate version.
            if parsed.major >= 1 {
                return Some(parsed.as_tag());
            }
        }
    }
    None
}

/// Reads the installed version, and reports whether the executable was replaced
/// outside the launcher.
/// Version reported by the game's own log line, e.g. `LarpCity build v1.2.4`.
///
/// Only builds from v1.2.4 on write it, so this adds to the other sources rather
/// than replacing them.
pub fn playlog_version(install: &Path) -> Option<String> {
    let path = install.join("logs").join("play.log");
    let text = crate::sys::read_text(&path);
    for line in text.lines().rev() {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("larpcity") || !lower.contains("build") {
            continue;
        }
        for token in line.split_whitespace() {
            let candidate = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
            if let Some(version) = candidate.strip_prefix(['v', 'V']) {
                if SemVer::parse(version).is_some() {
                    return Some(version.to_string());
                }
            }
        }
    }
    None
}

pub fn detect(
    install: &Path,
    records: &BTreeMap<String, String>,
    config_version: &str,
) -> Installed {
    let hash = exe_hash(install);
    let manifest = crate::install::read_build_label(install).unwrap_or_default();
    let version_info = crate::sys::file_version(&install.join("bin").join("larp.exe")).unwrap_or_default();
    let recorded = records.get(&hash).cloned();

    let modified = !records.is_empty() && !hash.is_empty() && recorded.is_none();
    let manifest_moved = modified
        && SemVer::parse(&manifest).is_some()
        && !records.values().any(|known| {
            compare(known, &manifest).is_some_and(|order| order == Ordering::Equal)
        });

    let playlog = playlog_version(install).unwrap_or_default();
    let (version, source) = if SemVer::parse(&version_info).is_some() {
        (version_info, SOURCE_VERSION_INFO)
    } else if SemVer::parse(&playlog).is_some() {
        // `logs\play.log` carries a build line from v1.2.4 on.
        (playlog, SOURCE_PLAYLOG)
    } else if SemVer::parse(&manifest).is_some() {
        (manifest, SOURCE_MANIFEST)
    } else if let Some(known) = recorded.clone() {
        (known, SOURCE_RECORD)
    } else if let Some(cli) = cli_version(install) {
        (cli, SOURCE_CLI)
    } else if SemVer::parse(config_version).is_some() {
        (config_version.to_string(), SOURCE_CONFIG)
    } else {
        (String::new(), SOURCE_UNKNOWN)
    };

    let version = match SemVer::parse(&version) {
        Some(parsed) => parsed.as_tag(),
        None => String::new(),
    };

    // Only the executable moved while the manifest stayed on a version we had
    // already recorded: the label may no longer describe the binary. A version
    // read from VERSIONINFO is authoritative and never uncertain.
    let uncertain = modified && !manifest_moved && source != SOURCE_VERSION_INFO;

    Installed {
        version,
        source: source.to_string(),
        hash,
        modified,
        uncertain,
    }
}

/// Remembers which version a given executable hash was known to be.
pub fn record(records: &mut BTreeMap<String, String>, version: &str, hash: &str) {
    if hash.is_empty() {
        return;
    }
    let Some(parsed) = SemVer::parse(version) else {
        return;
    };
    // Never evict: each entry is ~72 bytes and a record may be the only way to
    // name an executable whose manifest was deleted.
    records.insert(hash.to_string(), parsed.as_tag());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_shapes_larp_uses() {
        assert_eq!(SemVer::parse("v1.2.2").unwrap().key(), (1, 2, 2));
        assert_eq!(SemVer::parse("1.2.2-amd").unwrap().key(), (1, 2, 2));
        assert_eq!(SemVer::parse("V1.10.0+abc").unwrap().key(), (1, 10, 0));
        assert_eq!(SemVer::parse("1.2").unwrap().key(), (1, 2, 0));
        assert!(SemVer::parse("").is_none());
        assert!(SemVer::parse("larp").is_none());
    }

    #[test]
    fn minor_bump_is_newer() {
        assert_eq!(compare("v1.1.12", "v1.2.2"), Some(Ordering::Less));
        assert_eq!(relation("v1.1.12", "v1.2.2"), RELATION_NEWER);
    }

    #[test]
    fn patch_compares_numerically_not_lexically() {
        assert_eq!(compare("1.1.9", "1.1.12"), Some(Ordering::Less));
        assert_eq!(relation("v1.1.9", "v1.1.12"), RELATION_NEWER);
    }

    #[test]
    fn equal_versions_are_equal() {
        assert_eq!(compare("v1.2.2", "1.2.2"), Some(Ordering::Equal));
        assert_eq!(relation("v1.2.2", "v1.2.2"), RELATION_EQUAL);
    }

    #[test]
    fn ten_beats_nine_in_the_minor_slot() {
        assert_eq!(compare("1.10.0", "1.9.0"), Some(Ordering::Greater));
        assert_eq!(relation("v1.10.0", "v1.9.0"), RELATION_OLDER);
    }

    #[test]
    fn unknown_when_a_side_is_missing() {
        assert_eq!(relation("", "v1.2.2"), RELATION_UNKNOWN);
        assert_eq!(relation("v1.2.2", ""), RELATION_UNKNOWN);
    }

    #[test]
    fn record_roundtrip_and_trimming() {
        let mut records = BTreeMap::new();
        record(&mut records, "v1.2.2", "abc");
        assert_eq!(records.get("abc").map(String::as_str), Some("v1.2.2"));
        record(&mut records, "not-a-version", "def");
        assert!(!records.contains_key("def"));
        record(&mut records, "v1.2.2", "");
        assert_eq!(records.len(), 1);
    }
}
