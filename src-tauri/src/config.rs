//! The launcher's own configuration file.
//!
//! Everything the user can change is persisted here. The installed LARPCITY version
//! is recorded in this file rather than probed from `larp.exe`, so that the
//! baseline stays stable even when the binary is swapped by hand.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 3;
pub const DEFAULT_GAME_DIR: &str = r"D:\Grand Theft Auto VI";
pub const DEFAULT_GAME_ID: &str = "7952987A";
pub const DEFAULT_VERSION: &str = "v1.1.12";
pub const DEFAULT_SCAN_SUBDIR: &str = "larp";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Auto,
    Dark,
    Light,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::Auto
    }
}

/// One place releases can be read from. Persisted so users can edit or disable it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSource {
    pub id: String,
    pub name: String,
    /// `github` (REST v3) or `forgejo` (Gitea-compatible API).
    pub kind: String,
    /// API base, e.g. `https://api.github.com` or `https://git.gtahub.st`.
    pub base: String,
    pub owner: String,
    pub repo: String,
    pub enabled: bool,
}

impl Default for UpdateSource {
    fn default() -> Self {
        Self {
            id: "github".into(),
            name: "GitHub".into(),
            kind: "github".into(),
            base: "https://api.github.com".into(),
            owner: "larpcity".into(),
            repo: "larp".into(),
            enabled: true,
        }
    }
}

impl UpdateSource {
    /// Default mirrors, in the order they should be preferred.
    pub fn defaults() -> Vec<UpdateSource> {
        vec![
            UpdateSource {
                id: "larpcity".into(),
                name: "LarpCity".into(),
                kind: "forgejo".into(),
                base: "https://git.larpcity.xyz".into(),
                owner: "larpcity".into(),
                repo: "larp".into(),
                enabled: true,
            },
            UpdateSource {
                id: "gtahub".into(),
                name: "GTAHub".into(),
                kind: "forgejo".into(),
                base: "https://git.gtahub.st".into(),
                owner: "gamingwithhomie69".into(),
                repo: "larpcity".into(),
                enabled: true,
            },
            UpdateSource {
                id: "github".into(),
                name: "GitHub".into(),
                kind: "github".into(),
                base: "https://api.github.com".into(),
                owner: "gamingwithhomie".into(),
                repo: "larp".into(),
                enabled: true,
            },
        ]
    }
}

/// Update behaviour. Times are local Unix seconds unless stated otherwise.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdatePrefs {
    /// Minutes between checks; `0` disables the schedule.
    pub interval_minutes: u32,
    /// The value the "custom" option keeps, so switching back restores it.
    pub custom_interval_minutes: u32,
    /// Check once when the launcher window opens.
    pub check_on_startup: bool,
    pub auto_download: bool,
    pub auto_apply: bool,
    /// Minutes to wait after a download before applying an update.
    pub apply_delay_minutes: u32,
    /// Apply pending updates only when the user presses "launch".
    pub apply_on_launch_only: bool,
    /// How many `backup\<version>` folders to keep.
    pub backup_keep: u32,
    /// Versions the user chose to skip.
    pub skipped: Vec<String>,
    /// HTTP ETag of the last release listing, for `If-None-Match`.
    pub etag: String,
    /// Unix seconds of the last successful check.
    pub last_check: i64,
    /// Unix seconds before which no check may run (rate-limit backoff).
    pub backoff_until: i64,
    /// Why the backoff was armed, shown in the UI.
    pub backoff_reason: String,
    /// Last seen `X-RateLimit-Remaining`, `-1` when unknown.
    pub rate_remaining: i64,
    /// `github` or `codeberg`.
    pub mirror: String,
    /// Unix seconds when a downloaded update becomes auto-applicable.
    pub apply_after: i64,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self {
            interval_minutes: 30,
            custom_interval_minutes: 30,
            check_on_startup: true,
            auto_download: false,
            auto_apply: false,
            apply_delay_minutes: 10,
            apply_on_launch_only: false,
            backup_keep: 5,
            skipped: Vec::new(),
            etag: String::new(),
            last_check: 0,
            backoff_until: 0,
            backoff_reason: String::new(),
            rate_remaining: -1,
            mirror: "github".into(),
            apply_after: 0,
        }
    }
}

/// Known lines. `linux` exists only so upstream Linux builds can be recognised
/// and ignored; this launcher never installs them.
pub const LINE_NV: &str = "nv";
pub const LINE_AMD: &str = "amd";
pub const LINE_ARC: &str = "arc";
pub const LINE_LINUX: &str = "linux";
pub const CHANNEL_STABLE: &str = "stable";
pub const CHANNEL_BETA: &str = "beta";

pub fn default_line_keywords() -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    map.insert(LINE_NV.into(), vec!["nvidia".to_string(), "nv".to_string()]);
    map.insert(LINE_AMD.into(), vec!["amd".to_string()]);
    map.insert(LINE_ARC.into(), vec!["arc".to_string(), "intel".to_string()]);
    map.insert(LINE_LINUX.into(), vec!["linux".to_string()]);
    map
}

/// Matching is exclusive: a name belongs to the first line whose pattern hits,
/// evaluated most-specific first (arc, then amd, then nv). That is why NV does
/// not need a negative lookahead - Rust's regex engine has none.
pub fn default_asset_patterns() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    // Anchored at the end of the file name: a line owns an archive only when its
    // own marker is the last segment, so line detection never needs the tag.
    map.insert(
        LINE_ARC.into(),
        r"(?i)-windows-arc-(FULL|UPDATE)\.zip$".to_string(),
    );
    map.insert(
        LINE_AMD.into(),
        r"(?i)-windows-amd-(FULL|UPDATE)\.zip$".to_string(),
    );
    map.insert(
        LINE_NV.into(),
        r"(?i)-windows-(?:nvidia-)?(FULL|UPDATE)\.zip$".to_string(),
    );
    map.insert(
        LINE_LINUX.into(),
        r"(?i)-linux-(FULL|UPDATE)\.zip$".to_string(),
    );
    map
}

/// Order in which the per-line patterns are tried; specific before general.
pub const PATTERN_ORDER: [&str; 3] = [LINE_ARC, LINE_AMD, LINE_NV];

/// What the launcher remembers about one finished run.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RunRecord {
    pub exit_code: i32,
    /// Hex form of the exit code, e.g. `0x887A0005`.
    pub hex: String,
    pub started_at: i64,
    pub ended_at: i64,
    pub console: String,
    pub version: String,
    /// `+0x...` offset of `#0` in `crashes.log`, when the run left a crash log.
    pub crash_offset: String,
    pub log_path: String,
    /// The launcher closed itself right after starting the game, so it could not
    /// observe the exit code directly; a detached watcher fills it in later.
    pub closed_early: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub schema_version: u32,
    pub appearance: Appearance,
    pub language: String,
    pub game_dir: String,
    pub game_id: String,
    /// Selected LARPCITY runtime folder (contains `bin\larp.exe`).
    pub install_dir: String,
    /// Folder scanned for install candidates; empty means `<game_dir>\larp`.
    pub scan_root: String,
    /// Empty means `<install>\data`.
    pub data_dir: String,
    /// Empty means `<install>\cache`.
    pub cache_dir: String,
    /// Overrides for the official component folders (`agility`, `dlss`, `fsr`).
    pub component_dirs: BTreeMap<String, String>,
    /// Where releases come from; every entry is user-editable.
    pub sources: Vec<UpdateSource>,
    /// `auto` (detect from the GPU), or a forced line: `nv`, `amd`, `arc`.
    pub route: String,
    /// Offer prerelease builds of the current line as well.
    pub include_prerelease: bool,
    /// How a release/asset is attributed to a line, per line id.
    pub line_keywords: BTreeMap<String, Vec<String>>,
    /// One regex per line; a name belongs to the first line that matches
    /// (arc -> amd -> nv, most specific first), so NV needs no lookahead.
    pub asset_patterns: BTreeMap<String, String>,
    /// Where archives are downloaded; empty means `<launcher folder>\downloads`.
    pub download_dir: String,
    /// Source ids in download order; empty means the order of `sources`.
    pub source_priority: Vec<String>,
    /// Line the installed runtime came from, recorded after every apply.
    pub installed_line: String,
    /// `stable` or `beta`; the channel the installed runtime came from.
    pub installed_channel: String,
    /// Last known release version. Refreshed from `bin\larp.exe` on every start;
    /// only a cache of the detection result, never the source of truth.
    pub installed_version: String,
    /// SHA-256 of `bin\larp.exe` -> the release version that hash was known to be.
    /// Used when nothing on disk states a version (no VERSIONINFO, no BUILD.txt).
    pub exe_records: BTreeMap<String, String>,
    /// `auto`, `series-x` or `series-s`.
    pub console_preset: String,
    /// `auto`, `default` (unlimited), or a MB figure such as `3000`.
    pub stream_budget: String,
    /// `LARP_PIPELINE_WAIT_MS`: 0 off, otherwise 4/8/…
    pub pipeline_wait_ms: u32,
    pub skip_intro: bool,
    pub close_after_launch: bool,
    /// Last shader-heap value applied through `nv-profile`, 0 when unknown.
    pub nv_heap_mb: u32,
    /// Extra `LARP_*` variables from the advanced editor.
    pub extra_env: BTreeMap<String, String>,
    pub update: UpdatePrefs,
    pub last_run: Option<RunRecord>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            appearance: Appearance::Auto,
            language: "zh-CN".into(),
            game_dir: DEFAULT_GAME_DIR.into(),
            game_id: DEFAULT_GAME_ID.into(),
            install_dir: String::new(),
            scan_root: String::new(),
            data_dir: String::new(),
            cache_dir: String::new(),
            component_dirs: BTreeMap::new(),
            sources: UpdateSource::defaults(),
            route: "auto".into(),
            include_prerelease: false,
            line_keywords: default_line_keywords(),
            asset_patterns: default_asset_patterns(),
            download_dir: String::new(),
            source_priority: vec!["larpcity".into(), "gtahub".into(), "github".into()],
            installed_line: String::new(),
            installed_channel: String::new(),
            installed_version: DEFAULT_VERSION.into(),
            exe_records: BTreeMap::new(),
            console_preset: "auto".into(),
            stream_budget: "auto".into(),
            pipeline_wait_ms: 8,
            skip_intro: true,
            close_after_launch: false,
            nv_heap_mb: 0,
            extra_env: BTreeMap::new(),
            update: UpdatePrefs::default(),
            last_run: None,
        }
    }
}

impl Config {
    /// Reads the config file, falling back to defaults for a missing or corrupt file.
    pub fn load(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(mut config) => {
                    // v2: automatic download/apply used to be on; they now start off.
                    if config.schema_version < 2 {
                        config.update.auto_download = false;
                        config.update.auto_apply = false;
                        config.schema_version = 2;
                    }
                    // v3: three mirrors and anchored, asset-name-only patterns.
                    // The old lists cannot be reused, so they are replaced once.
                    if config.schema_version < 3 {
                        config.sources = UpdateSource::defaults();
                        config.source_priority =
                            vec!["larpcity".into(), "gtahub".into(), "github".into()];
                        config.asset_patterns = default_asset_patterns();
                        config.include_prerelease = false;
                        config.schema_version = SCHEMA_VERSION;
                    }
                    config
                }
                Err(error) => {
                    eprintln!("config: ignoring unreadable file ({}): {error}", path.display());
                    let backup = path.with_extension("json.broken");
                    let _ = std::fs::copy(path, backup);
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }

    /// Writes the config atomically (temp file + rename).
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| format!("序列化配置失败：{e}"))?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, text).map_err(|e| format!("写入配置失败：{e}"))?;
        crate::sys::move_replace(&temp, path).map_err(|e| format!("保存配置失败：{e}"))
    }
}
