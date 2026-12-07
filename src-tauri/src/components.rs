//! Official GPU runtime components: status, download, signature gate, manual install.
//!
//! Every file is downloaded from the vendor's own distribution channel, checked
//! with WinVerifyTrust and only then copied into the running install:
//!
//! * D3D12 Agility SDK — the official NuGet package (`Microsoft.Direct3D.D3D12`),
//!   a zip that holds `build/native/bin/x64/*.dll`.
//!   https://www.nuget.org/packages/Microsoft.Direct3D.D3D12
//! * NVIDIA DLSS / Frame Generation / Ray Reconstruction — the DLLs committed in
//!   the official NVIDIA/DLSS repository at a pinned tag.
//!   https://github.com/NVIDIA/DLSS
//! * AMD FidelityFX FSR — `Kits/FidelityFX/signedbin` of the official GPUOpen
//!   FidelityFX SDK repository at a pinned tag.
//!   https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK

use crate::config::Config;
use crate::sys;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct ComponentSpec {
    pub kind: &'static str,
    pub title: &'static str,
    pub vendor: &'static str,
    /// Folder under `bin\`.
    pub subdir: &'static str,
    /// File names that make the component ready.
    pub files: &'static [&'static str],
    /// `(destination name, absolute URL)` for components shipped as single files.
    pub direct: &'static [(&'static str, &'static str)],
    /// Official package archive (zip/.nupkg), when the component ships as one.
    pub archive: Option<&'static str>,
    /// `(member name suffix, destination name)` inside the archive.
    pub members: &'static [(&'static str, &'static str)],
    /// Expected Authenticode subject substring.
    pub signer: &'static str,
    pub page: &'static str,
    pub pinned: &'static str,
    pub license: &'static str,
}

pub const SPECS: &[ComponentSpec] = &[
    ComponentSpec {
        kind: "agility",
        title: "D3D12 Agility SDK",
        vendor: "Microsoft",
        subdir: "D3D12",
        files: &["D3D12Core.dll", "d3d12SDKLayers.dll"],
        direct: &[],
        archive: Some(
            "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg",
        ),
        members: &[
            ("bin/x64/D3D12Core.dll", "D3D12Core.dll"),
            ("bin/x64/d3d12SDKLayers.dll", "d3d12SDKLayers.dll"),
        ],
        signer: "Microsoft",
        page: "https://www.nuget.org/packages/Microsoft.Direct3D.D3D12",
        pinned: "1.620.2",
        license: "MIT / Microsoft redistributable",
    },
    ComponentSpec {
        kind: "dlss",
        title: "NVIDIA DLSS + Frame Generation",
        vendor: "NVIDIA",
        subdir: "dlss",
        files: &["nvngx_dlss.dll", "nvngx_dlssg.dll", "nvngx_dlssd.dll"],
        direct: &[
            (
                "nvngx_dlss.dll",
                "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/nvngx_dlss.dll",
            ),
            (
                "nvngx_dlssg.dll",
                "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/nvngx_dlssg.dll",
            ),
            (
                "nvngx_dlssd.dll",
                "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/nvngx_dlssd.dll",
            ),
        ],
        archive: None,
        members: &[],
        signer: "NVIDIA",
        page: "https://github.com/NVIDIA/DLSS",
        pinned: "v310.9.16",
        license: "NVIDIA RTX SDKs License",
    },
    ComponentSpec {
        kind: "fsr",
        title: "AMD FidelityFX FSR",
        vendor: "AMD",
        subdir: "fsr",
        files: &[
            "amd_fidelityfx_loader_dx12.dll",
            "amd_fidelityfx_upscaler_dx12.dll",
            "amd_fidelityfx_framegeneration_dx12.dll",
        ],
        direct: &[
            (
                "amd_fidelityfx_loader_dx12.dll",
                "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_loader_dx12.dll",
            ),
            (
                "amd_fidelityfx_upscaler_dx12.dll",
                "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_upscaler_dx12.dll",
            ),
            (
                "amd_fidelityfx_framegeneration_dx12.dll",
                "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_framegeneration_dx12.dll",
            ),
        ],
        archive: None,
        members: &[],
        signer: "Advanced Micro Devices",
        page: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK",
        pinned: "v2.4.0",
        license: "FidelityFX SDK license (binary redistribution permitted)",
    },
];

pub fn spec(kind: &str) -> Option<&'static ComponentSpec> {
    SPECS.iter().find(|spec| spec.kind == kind)
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ComponentFile {
    pub name: String,
    pub present: bool,
    pub size: u64,
    pub signed: bool,
    pub signer: String,
    pub version: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
    pub kind: String,
    pub title: String,
    pub vendor: String,
    pub dir: String,
    pub default_dir: String,
    pub custom: bool,
    pub ready: bool,
    pub verified: bool,
    pub version: String,
    pub files: Vec<ComponentFile>,
    pub page: String,
    pub pinned: String,
    pub license: String,
}

/// Folder the component is written to: the override when set, else `bin\<subdir>`.
pub fn target_dir(config: &Config, install: &Path, spec: &ComponentSpec) -> PathBuf {
    if let Some(custom) = config.component_dirs.get(spec.kind) {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom.trim());
        }
    }
    install.join("bin").join(spec.subdir)
}

fn marketing_version(raw: &str) -> String {
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[0], parts[1])
    } else {
        raw.to_string()
    }
}

/// Current state of one component, including a signature check of what is there.
pub fn status(config: &Config, install: &Path, spec: &ComponentSpec) -> ComponentStatus {
    let dir = target_dir(config, install, spec);
    let default_dir = install.join("bin").join(spec.subdir);
    let mut files = Vec::new();
    let mut ready = true;
    let mut verified = true;
    let mut version = String::new();
    for name in spec.files {
        let path = dir.join(name);
        let present = path.is_file();
        let mut signed = false;
        let mut signer = String::new();
        let mut size = 0;
        let mut file_version = String::new();
        if present {
            size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            let info = sys::verify_signature(&path);
            signed = info.valid;
            signer = info.signer;
            if !signed {
                verified = false;
            }
            file_version = sys::file_version(&path).unwrap_or_default();
        } else {
            ready = false;
        }
        if name.eq_ignore_ascii_case("D3D12Core.dll") || name.eq_ignore_ascii_case("nvngx_dlss.dll") {
            version = file_version.clone();
        }
        files.push(ComponentFile {
            name: name.to_string(),
            present,
            size,
            signed,
            signer,
            version: file_version,
        });
    }
    if version.is_empty() {
        version = spec.pinned.to_string();
    }
    ComponentStatus {
        kind: spec.kind.to_string(),
        title: spec.title.to_string(),
        vendor: spec.vendor.to_string(),
        dir: dir.to_string_lossy().to_string(),
        default_dir: default_dir.to_string_lossy().to_string(),
        custom: config
            .component_dirs
            .get(spec.kind)
            .is_some_and(|value| !value.trim().is_empty()),
        ready,
        verified: ready && verified,
        version: marketing_version(&version),
        files,
        page: spec.page.to_string(),
        pinned: spec.pinned.to_string(),
        license: spec.license.to_string(),
    }
}

pub fn all_status(config: &Config, install: Option<&Path>) -> Vec<ComponentStatus> {
    match install {
        Some(install) => SPECS.iter().map(|spec| status(config, install, spec)).collect(),
        None => SPECS
            .iter()
            .map(|spec| ComponentStatus {
                kind: spec.kind.to_string(),
                title: spec.title.to_string(),
                vendor: spec.vendor.to_string(),
                dir: String::new(),
                default_dir: String::new(),
                custom: false,
                ready: false,
                verified: false,
                version: String::new(),
                files: spec
                    .files
                    .iter()
                    .map(|name| ComponentFile {
                        name: name.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                page: spec.page.to_string(),
                pinned: spec.pinned.to_string(),
                license: spec.license.to_string(),
            })
            .collect(),
    }
}

/// Verifies the vendor signature of a downloaded file.
pub fn verify_vendor(path: &Path, spec: &ComponentSpec) -> Result<String, String> {
    let info = sys::verify_signature(path);
    if !info.valid {
        return Err(format!(
            "{} 的数字签名无效（{}），已拒绝写入。",
            path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            info.status
        ));
    }
    if info.signer.is_empty() {
        return Ok(String::new());
    }
    if !info.signer.contains(spec.signer) {
        return Err(format!(
            "{} 的签名主体是 “{}”，不是 {}，已拒绝写入。",
            path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            info.signer,
            spec.vendor
        ));
    }
    Ok(info.signer)
}

fn copy_verified(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let temp = PathBuf::from(format!("{}.new", target.display()));
    std::fs::copy(source, &temp).map_err(|e| format!("写入临时文件失败：{e}"))?;
    match sys::move_replace(&temp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(error)
        }
    }
}

/// Copies the component's files from a folder the user picked.
pub fn install_from_dir(
    spec: &ComponentSpec,
    target: &Path,
    source: &Path,
) -> Result<Vec<String>, String> {
    let mut originals: Vec<PathBuf> = Vec::new();
    collect_files(source, &mut originals, 0);
    let mut installed = Vec::new();
    for name in spec.files {
        let Some(found) = originals
            .iter()
            .find(|path| path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name)))
        else {
            return Err(format!("指定目录里找不到 {name}。"));
        };
        verify_vendor(found, spec)?;
        copy_verified(found, &target.join(name))?;
        installed.push(name.to_string());
    }
    Ok(installed)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 || out.len() > 4000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out, depth + 1);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Downloads and installs one component. `progress` receives `(label, fraction)`.
pub async fn install(
    client: &reqwest::Client,
    spec: &'static ComponentSpec,
    target: &Path,
    scratch: &Path,
    mut progress: impl FnMut(String, f64),
) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(target).map_err(|e| format!("创建组件目录失败：{e}"))?;
    std::fs::create_dir_all(scratch).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let mut installed = Vec::new();

    if let Some(url) = spec.archive {
        let archive = scratch.join(format!("{}-package.zip", spec.kind));
        progress(format!("{}：下载官方包", spec.title), 0.05);
        download_to(client, url, &archive).await?;
        let entries = extract_members(&archive, spec)?;
        let _ = std::fs::remove_file(&archive);
        for (index, (name, path)) in entries.iter().enumerate() {
            progress(
                format!("{}：校验 {}", spec.title, name),
                0.5 + 0.5 * (index as f64 / entries.len().max(1) as f64),
            );
            verify_vendor(path, spec)?;
            copy_verified(path, &target.join(name))?;
            installed.push(name.clone());
        }
        return Ok(installed);
    }

    let count = spec.direct.len().max(1) as f64;
    for (index, (name, url)) in spec.direct.iter().enumerate() {
        let temp = scratch.join(format!("{}-{}", spec.kind, name));
        progress(
            format!("{}：下载 {name}", spec.title),
            index as f64 / count,
        );
        download_to(client, url, &temp).await?;
        let signer = verify_vendor(&temp, spec)?;
        copy_verified(&temp, &target.join(name))?;
        let _ = std::fs::remove_file(&temp);
        installed.push(name.to_string());
        crate::logs::log_line(
            None,
            &format!("component: {} {} verified by {signer}", spec.kind, name),
        );
    }
    progress(format!("{}：完成", spec.title), 1.0);
    Ok(installed)
}

async fn download_to(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
) -> Result<(), String> {
    let response = client
        .get(url)
        .header("User-Agent", "Mistvithra-LARPCITY-Launcher")
        .send()
        .await
        .map_err(|e| format!("下载失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("下载失败：HTTP {}", response.status().as_u16()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("读取下载内容失败：{e}"))?;
    std::fs::write(dest, &bytes).map_err(|e| format!("写入下载文件失败：{e}"))
}

/// Pulls the allow-listed members out of a package zip.
fn extract_members(
    archive: &Path,
    spec: &'static ComponentSpec,
) -> Result<Vec<(String, PathBuf)>, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("打开官方包失败：{e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("官方包不是有效 zip：{e}"))?;
    let staging = archive.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("创建解包目录失败：{e}"))?;
    let mut out = Vec::new();
    for index in 0..zip.len() {
        let mut entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let Some((_, dest_name)) = spec
            .members
            .iter()
            .find(|(suffix, _)| name.ends_with(suffix))
        else {
            continue;
        };
        let target = staging.join(*dest_name);
        let mut buffer = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut buffer)
            .map_err(|e| format!("解压 {} 失败：{e}", entry.name()))?;
        std::fs::write(&target, buffer).map_err(|e| format!("写入解包文件失败：{e}"))?;
        out.push((dest_name.to_string(), target));
    }
    if out.len() != spec.members.len() {
        return Err(format!(
            "官方包里缺少预期的文件（找到 {} / {}）。",
            out.len(),
            spec.members.len()
        ));
    }
    Ok(out)
}
