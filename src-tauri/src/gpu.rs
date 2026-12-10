//! Graphics adapter enumeration through DXGI (`EnumAdapters1`).
//!
//! The registry-based detection in `hardware.rs` describes the machine in
//! general; this module answers the narrower question the updater asks: which
//! build line belongs to the GPU that will actually render the game.

use serde::Serialize;
use std::ffi::c_void;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: u64,
    /// Microsoft Basic Render Driver and other software adapters.
    pub software: bool,
}

pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_INTEL: u32 = 0x8086;
pub const VENDOR_MICROSOFT: u32 = 0x1414;

/// Which build line an adapter needs, `None` when it is not one of the three.
pub fn line_of(adapter: &Adapter) -> Option<&'static str> {
    if adapter.software {
        return None;
    }
    match adapter.vendor_id {
        VENDOR_NVIDIA => Some(crate::config::LINE_NV),
        VENDOR_AMD => Some(crate::config::LINE_AMD),
        VENDOR_INTEL => {
            // Intel integrated parts (UHD / Iris) are not ARC builds.
            let name = adapter.name.to_ascii_lowercase();
            if name.contains("arc") {
                Some(crate::config::LINE_ARC)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Pick the line the machine should use: the adapter with the most dedicated
/// memory wins, which prefers a discrete card over an integrated one.
pub fn select_line(adapters: &[Adapter]) -> Option<&'static str> {
    adapters
        .iter()
        .filter_map(|adapter| line_of(adapter).map(|line| (line, adapter.vram_mb)))
        .max_by_key(|(_, vram)| *vram)
        .map(|(line, _)| line)
}

/// Live enumeration; an empty list means DXGI could not be queried.
pub fn adapters() -> Vec<Adapter> {
    match unsafe { enumerate() } {
        Ok(list) => list,
        Err(error) => {
            eprintln!("dxgi: enumeration failed: {error}");
            Vec::new()
        }
    }
}

/// Detected line, `None` when no adapter maps to NV / AMD / ARC.
pub fn detect_line() -> Option<&'static str> {
    select_line(&adapters())
}

// ---------------------------------------------------------------- DXGI FFI --

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_IDXGIFACTORY1: Guid = Guid {
    data1: 0x770a_ae78,
    data2: 0xf26f,
    data3: 0x4dba,
    data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
};

#[repr(C)]
struct Luid {
    low: u32,
    high: i32,
}

/// `DXGI_ADAPTER_DESC1`; `usize` matches `SIZE_T` on x64.
#[repr(C)]
struct AdapterDesc1 {
    description: [u16; 128],
    vendor_id: u32,
    device_id: u32,
    sub_sys_id: u32,
    revision: u32,
    dedicated_video_memory: usize,
    dedicated_system_memory: usize,
    shared_system_memory: usize,
    adapter_luid: Luid,
    flags: u32,
}

const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
/// `DXGI_ERROR_NOT_FOUND`: the normal way enumeration ends.
const DXGI_ERROR_NOT_FOUND: i32 = 0x887A_0002u32 as i32;

type EnumAdapters1Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
type GetDesc1Fn = unsafe extern "system" fn(*mut c_void, *mut AdapterDesc1) -> i32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

#[link(name = "dxgi")]
extern "system" {
    fn CreateDXGIFactory1(riid: *const Guid, out: *mut *mut c_void) -> i32;
}

unsafe fn vtable(this: *mut c_void) -> *const *const c_void {
    *(this as *const *const *const c_void)
}

unsafe fn enumerate() -> Result<Vec<Adapter>, String> {
    let mut factory: *mut c_void = std::ptr::null_mut();
    let hr = CreateDXGIFactory1(&IID_IDXGIFACTORY1, &mut factory);
    if hr < 0 || factory.is_null() {
        return Err(format!("CreateDXGIFactory1 failed (0x{hr:08X})"));
    }

    let mut result = Vec::new();
    // IDXGIFactory1::EnumAdapters1 is slot 12; IDXGIAdapter1::GetDesc1 is slot 10.
    let enum_adapters: EnumAdapters1Fn = std::mem::transmute(*vtable(factory).add(12));

    for index in 0.. {
        let mut adapter: *mut c_void = std::ptr::null_mut();
        let hr = enum_adapters(factory, index, &mut adapter);
        if hr == DXGI_ERROR_NOT_FOUND || adapter.is_null() {
            break;
        }
        if hr < 0 {
            break;
        }
        let get_desc: GetDesc1Fn = std::mem::transmute(*vtable(adapter).add(10));
        let mut desc: AdapterDesc1 = std::mem::zeroed();
        if get_desc(adapter, &mut desc) >= 0 {
            let len = desc
                .description
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(desc.description.len());
            let name = String::from_utf16_lossy(&desc.description[..len]);
            let software = desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0
                || desc.vendor_id == VENDOR_MICROSOFT
                || name.to_ascii_lowercase().contains("microsoft basic render");
            result.push(Adapter {
                name,
                vendor_id: desc.vendor_id,
                device_id: desc.device_id,
                vram_mb: (desc.dedicated_video_memory as u64) / (1024 * 1024),
                software,
            });
        }
        let release: ReleaseFn = std::mem::transmute(*vtable(adapter).add(2));
        release(adapter);
    }

    let release: ReleaseFn = std::mem::transmute(*vtable(factory).add(2));
    release(factory);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, vendor: u32, vram_mb: u64) -> Adapter {
        Adapter {
            name: name.into(),
            vendor_id: vendor,
            device_id: 0,
            vram_mb,
            software: false,
        }
    }

    #[test]
    fn maps_vendor_ids_to_lines() {
        assert_eq!(
            line_of(&adapter("NVIDIA GeForce RTX 5050", VENDOR_NVIDIA, 8192)),
            Some("nv")
        );
        assert_eq!(
            line_of(&adapter("AMD Radeon RX 7800 XT", VENDOR_AMD, 16384)),
            Some("amd")
        );
        assert_eq!(
            line_of(&adapter("Intel(R) Arc(TM) A770", VENDOR_INTEL, 8192)),
            Some("arc")
        );
    }

    #[test]
    fn intel_integrated_is_not_arc() {
        assert_eq!(line_of(&adapter("Intel(R) UHD Graphics 770", VENDOR_INTEL, 0)), None);
        assert_eq!(
            line_of(&adapter("Intel(R) Iris(R) Xe Graphics", VENDOR_INTEL, 0)),
            None
        );
    }

    #[test]
    fn software_adapters_are_ignored() {
        let mut basic = adapter("Microsoft Basic Render Driver", VENDOR_MICROSOFT, 0);
        assert_eq!(line_of(&basic), None);
        basic.vendor_id = VENDOR_NVIDIA;
        basic.software = true;
        assert_eq!(line_of(&basic), None);
    }

    #[test]
    fn the_discrete_card_decides_the_line() {
        let hybrid = vec![
            adapter("Intel(R) UHD Graphics 770", VENDOR_INTEL, 0),
            adapter("NVIDIA GeForce RTX 5050", VENDOR_NVIDIA, 8192),
        ];
        assert_eq!(select_line(&hybrid), Some("nv"));

        let amd = vec![
            adapter("NVIDIA GeForce GTX 1650", VENDOR_NVIDIA, 4096),
            adapter("AMD Radeon RX 7800 XT", VENDOR_AMD, 16384),
        ];
        assert_eq!(select_line(&amd), Some("amd"));
    }

    #[test]
    fn unsupported_machines_report_nothing() {
        let unsupported = vec![
            adapter("Microsoft Basic Render Driver", VENDOR_MICROSOFT, 0),
            adapter("Intel(R) UHD Graphics 630", VENDOR_INTEL, 0),
        ];
        assert_eq!(select_line(&unsupported), None);
    }
}
