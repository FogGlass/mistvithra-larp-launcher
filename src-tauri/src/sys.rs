//! Thin, dependency-light bindings to the handful of Win32 calls the launcher
//! needs, plus process, disk and hashing helpers.
//!
//! The launcher deliberately avoids a full Win32 binding crate: only a dozen
//! stable ABI entry points are used, and declaring them here keeps the release
//! binary small and the toolchain requirements trivial.
#![allow(non_snake_case, non_camel_case_types)]

use sha2::{Digest, Sha256};
use std::ffi::{c_void, OsStr};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn GetDiskFreeSpaceExW(
        dir: *const u16,
        free_to_caller: *mut u64,
        total: *mut u64,
        free_total: *mut u64,
    ) -> i32;
    fn GetVolumePathNameW(file: *const u16, volume: *mut u16, len: u32) -> i32;
    fn GetVolumeInformationW(
        root: *const u16,
        name: *mut u16,
        name_len: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        fs_name: *mut u16,
        fs_name_len: u32,
    ) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetPhysicallyInstalledSystemMemory(kb: *mut u64) -> i32;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
    fn Process32FirstW(snapshot: isize, entry: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(snapshot: isize, entry: *mut PROCESSENTRY32W) -> i32;
    fn CloseHandle(h: isize) -> i32;
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn TerminateProcess(process: isize, code: u32) -> i32;
    fn EnumWindows(callback: extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn PostMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    fn GetWindowTextW(hwnd: isize, text: *mut u16, max: i32) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
    fn GetTokenInformation(token: isize, class: u32, info: *mut c_void, len: u32, ret: *mut u32)
        -> i32;
}

#[link(name = "version")]
extern "system" {
    fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    fn VerQueryValueW(
        block: *const c_void,
        sub: *const u16,
        out: *mut *mut c_void,
        len: *mut u32,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> i32;
}

#[link(name = "wintrust")]
extern "system" {
    fn WinVerifyTrust(hwnd: isize, action: *const GUID, data: *mut c_void) -> i32;
    fn WTHelperProvDataFromStateData(state: isize) -> *mut CRYPT_PROVIDER_DATA;
    fn WTHelperGetProvSignerFromChain(
        data: *mut CRYPT_PROVIDER_DATA,
        signer: u32,
        counter: i32,
        counter_index: u32,
    ) -> *mut CRYPT_PROVIDER_SGNR;
    fn WTHelperGetProvCertFromChain(signer: *mut CRYPT_PROVIDER_SGNR, index: u32)
        -> *mut CRYPT_PROVIDER_CERT;
}

#[link(name = "crypt32")]
extern "system" {
    fn CertGetNameStringW(
        cert: *const c_void,
        kind: u32,
        flags: u32,
        type_para: *const c_void,
        buffer: *mut u16,
        buffer_len: u32,
    ) -> u32;
}

#[repr(C)]
struct PROCESSENTRY32W {
    dw_size: u32,
    cnt_usage: u32,
    pid: u32,
    default_heap: usize,
    module_id: u32,
    threads: u32,
    parent_pid: u32,
    pri_class_base: i32,
    flags: u32,
    exe: [u16; 260],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
struct FILETIME {
    low: u32,
    high: u32,
}

#[repr(C)]
struct WINTRUST_FILE_INFO {
    cb_struct: u32,
    path: *const u16,
    file: isize,
    known_subject: *const GUID,
}

#[repr(C)]
struct WINTRUST_DATA {
    cb_struct: u32,
    policy_callback: *mut c_void,
    sip_client: *mut c_void,
    ui_choice: u32,
    revocation: u32,
    union_choice: u32,
    file: *mut WINTRUST_FILE_INFO,
    state_action: u32,
    state_data: isize,
    url_reference: *mut u16,
    prov_flags: u32,
    ui_context: u32,
    signature_settings: *mut c_void,
}

#[repr(C)]
struct CRYPT_PROVIDER_DATA {
    cb_struct: u32,
}

#[repr(C)]
struct CRYPT_PROVIDER_SGNR {
    cb_struct: u32,
    verify_as_of: FILETIME,
    cert_chain_count: u32,
    cert_chain: *mut c_void,
    signer_type: u32,
    signer_info: *mut c_void,
    error: u32,
    counter_count: u32,
    counter_signers: *mut c_void,
    chain_context: *mut c_void,
}

#[repr(C)]
struct CRYPT_PROVIDER_CERT {
    cb_struct: u32,
    cert: *mut c_void,
}

#[repr(C)]
struct SHELLEXECUTEINFOW {
    cb_size: u32,
    mask: u32,
    hwnd: isize,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    inst_app: isize,
    id_list: *mut c_void,
    class: *const u16,
    hkey_class: isize,
    hot_key: u32,
    icon_or_monitor: isize,
    process: isize,
}

const WINTRUST_ACTION_GENERIC_VERIFY_V2: GUID = GUID {
    data1: 0x00aa_c56b,
    data2: 0xcd44,
    data3: 0x11d0,
    data4: [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee],
};

const WTD_UI_NONE: u32 = 2;
const WTD_REVOKE_NONE: u32 = 0;
const WTD_CHOICE_FILE: u32 = 1;
const WTD_STATEACTION_VERIFY: u32 = 1;
const WTD_STATEACTION_CLOSE: u32 = 2;
const WTD_SAFER_FLAG: u32 = 0x100;
const CERT_NAME_SIMPLE_DISPLAY_TYPE: u32 = 4;
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
const SEE_MASK_NOASYNC: u32 = 0x100;
const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
const TH32CS_SNAPPROCESS: u32 = 0x2;
const TOKEN_QUERY: u32 = 0x8;
const TOKEN_ELEVATION_CLASS: u32 = 20;
const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
const PROCESS_TERMINATE: u32 = 0x0001;
const SYNCHRONIZE: u32 = 0x0010_0000;
const WAIT_TIMEOUT: u32 = 0x102;
const WM_CLOSE: u32 = 0x0010;
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

/// NUL-terminated UTF-16 conversion for a string.
pub fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(Some(0)).collect()
}

/// NUL-terminated UTF-16 conversion for a path.
pub fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn last_error() -> String {
    std::io::Error::last_os_error().to_string()
}

/// Root of the volume holding `path`, as returned by the OS (e.g. `D:\` or `\\server\share\`).
fn volume_root(path: &Path) -> Option<String> {
    let wide = wide_path(path);
    let mut buffer = [0u16; 261];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
    if ok == 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buffer[..len]))
}

/// Free and total bytes of the volume that holds `path`.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let wide = wide_path(path);
    let mut free = 0u64;
    let mut total = 0u64;
    let mut free_total = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut free_total)
    };
    if ok == 0 {
        None
    } else {
        Some((free_total, total))
    }
}

/// Installed physical memory in MiB, as reported by the firmware (not the OS-visible amount).
pub fn physical_memory_mb() -> u64 {
    let mut kb = 0u64;
    let ok = unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) };
    if ok == 0 {
        0
    } else {
        kb / 1024
    }
}

/// Human readable volume description: `NTFS on a fixed drive`, `exFAT on a fixed drive`, ...
pub fn volume_kind(path: &Path) -> Option<(String, String)> {
    let root = volume_root(path)?;
    let wide = wide(&root);
    let mut fs = [0u16; 32];
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = fs.iter().position(|&c| c == 0).unwrap_or(0);
    let filesystem = String::from_utf16_lossy(&fs[..len]);
    let kind = match unsafe { GetDriveTypeW(wide.as_ptr()) } {
        2 => "removable",
        3 => "fixed",
        4 => "network",
        5 => "cdrom",
        6 => "ramdisk",
        _ => "unknown",
    };
    Some((filesystem, kind.to_string()))
}

/// Refuses a data/cache target the launcher must not write to.
///
/// LARPCITY's own data and cache have to live on a local NTFS volume: junctions and
/// symbolic links only work there, and the game writes through them.
pub fn check_local_ntfs(path: &Path) -> Result<(), String> {
    let text = path.to_string_lossy().to_string();
    if text.starts_with(r"\\") {
        return Err("不支持网络路径（UNC）。请选择本地 NTFS 盘上的文件夹。".into());
    }
    match volume_kind(path) {
        Some((fs, kind)) => {
            if kind == "network" {
                return Err("目标位于网络驱动器上。请选择本地 NTFS 盘上的文件夹。".into());
            }
            if kind == "removable" {
                return Err("目标位于可移动磁盘上。请选择固定磁盘上的文件夹。".into());
            }
            if !fs.eq_ignore_ascii_case("NTFS") {
                return Err(format!(
                    "目标卷的文件系统是 {fs}，不是 NTFS。exFAT/FAT32 不支持目录联接，请改用 NTFS 盘。"
                ));
            }
            Ok(())
        }
        None => Err("无法读取目标卷信息，请确认路径存在并且可以访问。".into()),
    }
}

/// SHA-256 of a file, lowercase hex.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("打开文件失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 256];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| format!("读取文件失败：{e}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// `a.b.c.d` file version from the Win32 version resource, or `None`.
pub fn file_version(path: &Path) -> Option<String> {
    let file_wide = wide_path(path);
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(file_wide.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    let ok = unsafe {
        GetFileVersionInfoW(
            file_wide.as_ptr(),
            0,
            size,
            data.as_mut_ptr() as *mut c_void,
        )
    };
    if ok == 0 {
        return None;
    }
    let sub = wide(r"\");
    let mut info: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let ok = unsafe {
        VerQueryValueW(
            data.as_ptr() as *const c_void,
            sub.as_ptr(),
            &mut info,
            &mut len,
        )
    };
    if ok == 0 || info.is_null() || len < 16 {
        return None;
    }
    // VS_FIXEDFILEINFO: signature, strucVersion, fileVersionMS, fileVersionLS, ...
    let words = unsafe { std::slice::from_raw_parts(info as *const u32, 4) };
    let ms = words[2];
    let ls = words[3];
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xffff,
        ls >> 16,
        ls & 0xffff
    ))
}

/// Result of an Authenticode check.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInfo {
    pub valid: bool,
    pub signer: String,
    pub status: String,
}

/// Verifies the Authenticode signature of a file and returns the signer's subject common name.
pub fn verify_signature(path: &Path) -> SignatureInfo {
    if !path.is_file() {
        return SignatureInfo {
            valid: false,
            signer: String::new(),
            status: "missing".into(),
        };
    }
    let wide = wide_path(path);
    let mut file_info = WINTRUST_FILE_INFO {
        cb_struct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        path: wide.as_ptr(),
        file: 0,
        known_subject: std::ptr::null(),
    };
    let mut data = WINTRUST_DATA {
        cb_struct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        policy_callback: std::ptr::null_mut(),
        sip_client: std::ptr::null_mut(),
        ui_choice: WTD_UI_NONE,
        revocation: WTD_REVOKE_NONE,
        union_choice: WTD_CHOICE_FILE,
        file: &mut file_info,
        state_action: WTD_STATEACTION_VERIFY,
        state_data: 0,
        url_reference: std::ptr::null_mut(),
        prov_flags: WTD_SAFER_FLAG,
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    let data_ptr = &mut data as *mut WINTRUST_DATA as *mut c_void;
    let status = unsafe {
        WinVerifyTrust(
            0,
            &WINTRUST_ACTION_GENERIC_VERIFY_V2 as *const GUID,
            data_ptr,
        )
    };

    let mut signer = String::new();
    if status == 0 && data.state_data != 0 {
        unsafe {
            let provider = WTHelperProvDataFromStateData(data.state_data);
            if !provider.is_null() {
                let chain = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
                if !chain.is_null() {
                    let cert = WTHelperGetProvCertFromChain(chain, 0);
                    if !cert.is_null() {
                        let cert_ctx = (*cert).cert;
                        if !cert_ctx.is_null() {
                            let mut buffer = [0u16; 512];
                            let written = CertGetNameStringW(
                                cert_ctx,
                                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                                0,
                                std::ptr::null(),
                                buffer.as_mut_ptr(),
                                buffer.len() as u32,
                            );
                            if written > 1 {
                                let len = (written - 1).min(buffer.len() as u32 - 1) as usize;
                                signer = String::from_utf16_lossy(&buffer[..len]);
                            }
                        }
                    }
                }
            }
        }
    }

    // Always close the state data, success or not.
    data.state_action = WTD_STATEACTION_CLOSE;
    unsafe {
        WinVerifyTrust(
            0,
            &WINTRUST_ACTION_GENERIC_VERIFY_V2 as *const GUID,
            data_ptr,
        );
    }
    if data.state_data != 0 {
        unsafe { CloseHandle(data.state_data) };
    }

    let status_text = match status {
        0 => "ok",
        _ if status > 0 => "untrusted",
        _ => "invalid",
    };
    SignatureInfo {
        valid: status == 0,
        signer,
        status: status_text.into(),
    }
}

/// Whether the current process runs with an elevated token.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: isize = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevated: u32 = 0;
        let mut returned: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            &mut elevated as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevated != 0
    }
}

/// Process ids whose image name matches `name` (case-insensitive, with or without `.exe`).
pub fn process_pids(name: &str) -> Vec<u32> {
    let wanted = name.trim_end_matches(".exe").to_ascii_lowercase();
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == -1 {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            let len = entry.exe.iter().position(|&c| c == 0).unwrap_or(0);
            let exe = String::from_utf16_lossy(&entry.exe[..len]);
            if exe.trim_end_matches(".exe").eq_ignore_ascii_case(&wanted) {
                found.push(entry.pid);
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

/// Atomically replaces `to` with `from` on the same volume.
pub fn move_replace(from: &Path, to: &Path) -> Result<(), String> {
    let from_w = wide_path(from);
    let to_w = wide_path(to);
    let ok = unsafe {
        MoveFileExW(
            from_w.as_ptr(),
            to_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(format!("替换文件失败：{}", last_error()))
    } else {
        Ok(())
    }
}

/// Preferred PowerShell: PowerShell 7 (`pwsh.exe`) when installed, else Windows PowerShell.
pub fn shell() -> PathBuf {
    for candidate in ["pwsh.exe", "powershell.exe"] {
        if let Some(found) = which(candidate) {
            return found;
        }
    }
    PathBuf::from("powershell.exe")
}

/// Locates an executable on `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Runs a program without a console window and captures its output.
pub fn run_capture(
    program: &Path,
    args: &[String],
    cwd: Option<&Path>,
    envs: &[(String, String)],
) -> Result<(i32, String, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for (key, value) in envs {
        cmd.env(key, value);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("启动 {} 失败：{e}", program.display()))?;
    let pid = child.id();
    register_helper(pid);
    let output = child
        .wait_with_output()
        .map_err(|e| format!("等待 {} 失败：{e}", program.display()));
    unregister_helper(pid);
    let output = output?;
    let code = output.status.code().unwrap_or(-1);
    Ok((
        code,
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    ))
}

/// Launches a process elevated through UAC and waits for it, returning its exit code.
///
/// `arguments` is the raw command line for `program`.
pub fn run_elevated_wait(program: &Path, arguments: &str, cwd: Option<&Path>) -> Result<i32, String> {
    let file = wide_path(program);
    let params = wide(arguments);
    let verb = wide("runas");
    let dir = cwd.map(wide_path);
    let mut info = SHELLEXECUTEINFOW {
        cb_size: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: 0,
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: params.as_ptr(),
        directory: dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
        show: 0,
        inst_app: 0,
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        hkey_class: 0,
        hot_key: 0,
        icon_or_monitor: 0,
        process: 0,
    };
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let error = std::io::Error::last_os_error();
        // 1223 = the user dismissed the UAC prompt.
        if error.raw_os_error() == Some(1223) {
            return Err("已取消管理员授权。".into());
        }
        return Err(format!("提权启动失败：{error}"));
    }
    if info.process == 0 {
        return Err("提权进程没有返回句柄。".into());
    }
    unsafe {
        WaitForSingleObject(info.process, u32::MAX);
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(info.process, &mut code);
        CloseHandle(info.process);
        if ok == 0 {
            return Err("无法读取提权进程的退出码。".into());
        }
        Ok(code as i32)
    }
}

/// PIDs of the short-lived `larp.exe` calls the launcher makes itself
/// (`nv-profile`, `config`, `zip-logs`). Without this, such a call looks exactly
/// like the game host for the ~100 ms it runs, and the UI would claim the game
/// is running.
static HELPERS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

fn register_helper(pid: u32) {
    if let Ok(mut list) = HELPERS.lock() {
        list.push(pid);
    }
}

fn unregister_helper(pid: u32) {
    if let Ok(mut list) = HELPERS.lock() {
        list.retain(|candidate| *candidate != pid);
    }
}

/// PIDs currently belonging to launcher-invoked `larp.exe` helper calls.
pub fn helper_pids() -> Vec<u32> {
    HELPERS.lock().map(|list| list.clone()).unwrap_or_default()
}

/// True while the process exists (no handle left open).
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle == 0 {
            return false;
        }
        let result = WaitForSingleObject(handle, 0);
        CloseHandle(handle);
        result == WAIT_TIMEOUT
    }
}

/// Asks every top-level window of `pid` to close (`WM_CLOSE`).
pub fn request_close(pid: u32) -> bool {
    extern "system" fn callback(hwnd: isize, lparam: isize) -> i32 {
        let target = lparam as u32;
        let mut owner = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == target {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        1 // keep enumerating
    }
    unsafe { EnumWindows(callback, pid as isize) != 0 }
}

/// Hard kill, only used when a close request is ignored.
pub fn terminate_process(pid: u32) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle == 0 {
            return false;
        }
        let ok = TerminateProcess(handle, 1);
        CloseHandle(handle);
        ok != 0
    }
}

struct TitleQuery {
    pid: u32,
    title: Option<String>,
}

extern "system" fn title_cb(hwnd: isize, lparam: isize) -> i32 {
    unsafe {
        let query = &mut *(lparam as *mut TitleQuery);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner != query.pid {
            return 1;
        }
        let mut buffer = [0u16; 512];
        let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        if len > 0 {
            query.title = Some(String::from_utf16_lossy(&buffer[..len as usize]));
            return 0; // stop enumerating
        }
        1
    }
}

/// Title of the first visible top-level window owned by `pid`.
pub fn window_title(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let mut query = TitleQuery { pid, title: None };
    unsafe {
        EnumWindows(title_cb, &mut query as *mut TitleQuery as isize);
    }
    query.title
}

struct WindowQuery<'a> {
    matcher: &'a dyn Fn(&str) -> bool,
    found: Option<(u32, String)>,
}

extern "system" fn find_cb(hwnd: isize, lparam: isize) -> i32 {
    unsafe {
        let query = &mut *(lparam as *mut WindowQuery<'_>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        let mut buffer = [0u16; 512];
        let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        if len > 0 {
            let title = String::from_utf16_lossy(&buffer[..len as usize]);
            if (query.matcher)(&title) {
                query.found = Some((owner, title));
                return 0;
            }
        }
        1
    }
}

/// First visible top-level window whose title satisfies `matcher`.
pub fn find_window(matcher: &dyn Fn(&str) -> bool) -> Option<(u32, String)> {
    let mut query = WindowQuery {
        matcher,
        found: None,
    };
    unsafe {
        EnumWindows(find_cb, &mut query as *mut WindowQuery<'_> as isize);
    }
    query.found
}

/// Reads a text file as lossy UTF-8.
///
/// LARPCITY's logs are written by a native process and can end mid-character after a
/// crash, so a strict `read_to_string` would fail on exactly the files a user
/// needs to see.
pub fn read_text(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
        Err(_) => String::new(),
    }
}

/// Recursive `(file count, total bytes)` for a directory; missing paths report zero.
pub fn dir_usage(path: &Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if meta.is_symlink() {
                // Junctions and links are counted as links, never followed: a
                // data\ or cache\ junction must not double count its target.
                files += 1;
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                files += 1;
                bytes += meta.len();
            }
        }
    }
    (files, bytes)
}

/// Deletes the contents of a directory, keeping the directory itself.
pub fn clear_directory(path: &Path) -> Result<u64, String> {
    if !path.exists() {
        return Ok(0);
    }
    let mut removed = 0u64;
    for entry in std::fs::read_dir(path).map_err(|e| format!("读取目录失败：{e}"))?.flatten() {
        let target = entry.path();
        let result = if target.is_dir() {
            std::fs::remove_dir_all(&target)
        } else {
            std::fs::remove_file(&target)
        };
        if result.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
