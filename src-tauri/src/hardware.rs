//! GPU / OS / memory detection.
//!
//! Everything comes from the registry so that no COM initialisation, WMI query
//! or driver call is needed, and so a machine with a broken display adapter
//! still yields a usable report.

use serde::Serialize;
use winreg::enums::*;
use winreg::RegKey;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    /// `nvidia`, `amd`, `intel` or `other`.
    pub vendor: String,
    pub vram_mb: u64,
    pub driver: String,
    /// Software renderers are listed but never recommended.
    pub software: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub gpus: Vec<GpuInfo>,
    /// The adapter the launcher recommends, normally the discrete GPU.
    pub primary: Option<GpuInfo>,
    pub multi_gpu: bool,
    pub ram_mb: u64,
    pub cpu: String,
    pub os: String,
    pub build: String,
    /// True when the launcher itself runs elevated.
    pub elevated: bool,
}

fn vendor_of(device_id: &str, name: &str) -> String {
    let id = device_id.to_ascii_uppercase();
    if id.contains("VEN_10DE") {
        return "nvidia".into();
    }
    if id.contains("VEN_1002") || id.contains("VEN_1022") {
        return "amd".into();
    }
    if id.contains("VEN_8086") {
        return "intel".into();
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("NVIDIA") {
        return "nvidia".into();
    }
    if upper.contains("RADEON") || upper.contains("AMD") {
        return "amd".into();
    }
    if upper.contains("INTEL") {
        return "intel".into();
    }
    "other".into()
}

fn read_string(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name).ok()
}

fn qword_from(key: &RegKey, name: &str) -> Option<u64> {
    if let Ok(value) = key.get_value::<u64, _>(name) {
        return Some(value);
    }
    // Some drivers store the same value as REG_BINARY.
    let raw = key.get_raw_value(name).ok()?;
    match raw.bytes.len() {
        8 => {
            let mut buffer = [0u8; 8];
            buffer.copy_from_slice(&raw.bytes);
            Some(u64::from_le_bytes(buffer))
        }
        4 => {
            let mut buffer = [0u8; 4];
            buffer.copy_from_slice(&raw.bytes);
            Some(u32::from_le_bytes(buffer) as u64)
        }
        _ => None,
    }
}

/// Dedicated VRAM of one adapter instance, whichever layout the driver uses.
///
/// Modern drivers keep the value as a flattened `HardwareInformation.qwMemorySize`
/// value, older ones as a `HardwareInformation` subkey.
fn vram_bytes(key: &RegKey) -> u64 {
    if let Some(value) = qword_from(key, "HardwareInformation.qwMemorySize") {
        return value;
    }
    if let Ok(info) = key.open_subkey("HardwareInformation") {
        if let Some(value) = qword_from(&info, "qwMemorySize") {
            return value;
        }
        if let Some(value) = qword_from(&info, "MemorySize") {
            return value;
        }
    }
    if let Some(value) = qword_from(key, "HardwareInformation.MemorySize") {
        return value;
    }
    0
}

fn is_virtual(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["microsoft basic", "remote display", "microsoft remote", "virtual", "idd", "parsec", "spacedesk"]
        .iter()
        .any(|marker| lower.contains(marker))
}

fn gpu_from_key(key: &RegKey) -> Option<GpuInfo> {
    let desc = read_string(key, "DriverDesc").unwrap_or_default();
    let name = desc.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let memory = vram_bytes(key);
    Some(GpuInfo {
        vendor: vendor_of(&read_string(key, "MatchingDeviceId").unwrap_or_default(), &name),
        name,
        vram_mb: memory / (1024 * 1024),
        driver: read_string(key, "DriverVersion").unwrap_or_default(),
        software: is_virtual(&desc) || memory == 0,
    })
}

/// Enumerates display adapters.
///
/// `Control\Video\<device>\<instance>` carries the driver's own description and,
/// on current drivers, the dedicated VRAM; `Control\Class\...` is the fallback
/// used when the per-device keys are missing (name only).
fn enumerate_gpus() -> Vec<GpuInfo> {
    let mut gpus: Vec<GpuInfo> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    if let Ok(root) = hklm.open_subkey(r"SYSTEM\CurrentControlSet\Control\Video") {
        for guid in root.enum_keys().flatten() {
            let Ok(device) = root.open_subkey(&guid) else {
                continue;
            };
            for instance in device.enum_keys().flatten() {
                let Ok(key) = device.open_subkey(&instance) else {
                    continue;
                };
                if let Some(gpu) = gpu_from_key(&key) {
                    let signature = format!("{}|{}", gpu.name, gpu.vram_mb);
                    if !seen.contains(&signature) {
                        seen.push(signature);
                        gpus.push(gpu);
                    }
                }
            }
        }
    }

    if gpus.is_empty() {
        if let Ok(class) = hklm.open_subkey(
            r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
        ) {
            let mut names: Vec<String> = class
                .enum_keys()
                .flatten()
                .filter(|name| name.len() == 4 && name.chars().all(|c| c.is_ascii_digit()))
                .collect();
            names.sort();
            for name in names {
                let Ok(key) = class.open_subkey(&name) else {
                    continue;
                };
                if let Some(gpu) = gpu_from_key(&key) {
                    gpus.push(gpu);
                }
            }
        }
    }

    // Discrete adapters first, then by memory.
    gpus.sort_by(|a, b| {
        let rank = |gpu: &GpuInfo| match (gpu.software, gpu.vendor.as_str()) {
            (true, _) => 3,
            (false, "nvidia") | (false, "amd") => 0,
            (false, "intel") => 2,
            _ => 1,
        };
        rank(a).cmp(&rank(b)).then(b.vram_mb.cmp(&a.vram_mb))
    });
    gpus
}

fn os_name() -> (String, String) {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok();
    let (mut product, mut build, mut display) = (String::new(), String::new(), String::new());
    if let Some(key) = key {
        product = read_string(&key, "ProductName").unwrap_or_default();
        build = read_string(&key, "CurrentBuild").unwrap_or_default();
        display = read_string(&key, "DisplayVersion").unwrap_or_default();
    }
    let build_number: u32 = build.parse().unwrap_or(0);
    let product = if build_number >= 22000 && !product.is_empty() {
        product.replace("Windows 10", "Windows 11")
    } else if product.is_empty() {
        "Windows".to_string()
    } else {
        product
    };
    let label = if display.is_empty() {
        format!("{product} (build {build})")
    } else {
        format!("{product} {display} (build {build})")
    };
    (label, build)
}

fn cpu_name() -> String {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .ok()
        .and_then(|key| read_string(&key, "ProcessorNameString"))
        .map(|name| name.trim().to_string())
        .unwrap_or_default()
}

pub fn detect() -> HardwareInfo {
    let gpus = enumerate_gpus();
    let usable: Vec<&GpuInfo> = gpus.iter().filter(|gpu| !gpu.software).collect();
    let primary = usable
        .iter()
        .max_by_key(|gpu| gpu.vram_mb)
        .map(|gpu| (*gpu).clone())
        .or_else(|| gpus.first().cloned());
    let multi_gpu = usable.len() > 1;
    let (os, build) = os_name();
    HardwareInfo {
        gpus,
        primary,
        multi_gpu,
        ram_mb: crate::sys::physical_memory_mb(),
        cpu: cpu_name(),
        os,
        build,
        elevated: crate::sys::is_elevated(),
    }
}

/// `series-x` for large cards, `series-s` below 16 GB of VRAM.
pub fn recommended_console(vram_mb: u64) -> &'static str {
    if vram_mb >= 15 * 1024 {
        "series-x"
    } else {
        "series-s"
    }
}

/// Stream budget recommendation, mirroring the table in `docs/setup-and-quickstart.md`.
///
/// `default` means "keep the title's own budget" (`stream_budget = default`).
pub fn recommended_stream_budget(vram_mb: u64) -> &'static str {
    match vram_mb {
        0..=6144 => "1500",
        6145..=10239 => "2500",
        10240..=15359 => "3000",
        _ => "default",
    }
}

/// NVIDIA shader heap recommendation: 2 GiB for 12 GB and above, else 1 GiB.
pub fn recommended_heap_mb(vram_mb: u64) -> u32 {
    if vram_mb >= 12 * 1024 {
        2048
    } else {
        1024
    }
}
