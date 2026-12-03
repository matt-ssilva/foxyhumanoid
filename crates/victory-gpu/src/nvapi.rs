//! NVIDIA's NVAPI, loaded from the driver's `nvapi64.dll` when it is there.
//!
//! What the layer takes from it: buffers in the card's own memory that the
//! CPU maps, on Windows 10. `D3D12_HEAP_TYPE_GPU_UPLOAD` gives that only on
//! Windows 11 (build 26080 and later); NVAPI has had it since driver R465
//! (`NvAPI_D3D12_CreateCommittedResource` with
//! `NV_D3D12_RESOURCE_FLAG_CPUVISIBLE_VIDMEM`, "Windows 10 and higher"), for
//! upload buffers only: the CPU writes them through the bus, shaders read
//! them at the card's speed and never write them. A resizable BAR makes all
//! of the card's memory reachable so; without one, 256 MB.
//!
//! The interface is NVIDIA's open NVAPI (MIT); the function ids are those of
//! its `nvapi_interface.h`. Nothing of NVIDIA's is linked or shipped: the
//! driver's DLL is looked up in System32 at run time.
//!
//! `VICTORY_CVV` (a mask; 0 or unset: none) says which of the layer's upload
//! buffers go there:
//! - 1: the per-slot tables shaders read for every view (element strides and
//!   the constant buffers' host copies, [`crate::descriptor::host`]);
//! - 2: the lists' scratch chunks (constants, draw arguments);
//! - 4: [`crate::host::Host::mapped_card_buffer`]'s buffers the card does not
//!   write (`VICTORY_SEND_BAR`), where the system has no GPU upload heaps.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_CLEAR_VALUE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_UPLOAD,
    D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_RESOURCE_STATES,
    D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ID3D12Device, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, Interface};

/// `NvAPI_Initialize`.
const INITIALIZE: u32 = 0x0150_e828;
/// `NvAPI_D3D12_QueryCpuVisibleVidmem`.
const QUERY_CPU_VISIBLE_VIDMEM: u32 = 0x2632_2bc3;
/// `NvAPI_D3D12_CreateCommittedResource`.
const CREATE_COMMITTED_RESOURCE: u32 = 0x027e_98ae;
/// `NV_D3D12_RESOURCE_FLAG_CPUVISIBLE_VIDMEM`.
const FLAG_CPUVISIBLE_VIDMEM: u32 = 2;

/// Which of the layer's upload buffers [`VICTORY_CVV`](self) puts in card memory.
pub(crate) const TABLES: u32 = 1;
pub(crate) const SCRATCH: u32 = 2;
pub(crate) const MAPPED: u32 = 4;

type QueryInterface = unsafe extern "C" fn(u32) -> *mut c_void;
type Initialize = unsafe extern "C" fn() -> i32;
type QueryVidmem = unsafe extern "C" fn(*mut c_void, *mut u64, *mut u64) -> i32;
type CreateCommitted = unsafe extern "C" fn(
    *mut c_void,
    *const D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_FLAGS,
    *const D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_STATES,
    *const D3D12_CLEAR_VALUE,
    *const ResourceParams,
    *const GUID,
    *mut *mut c_void,
    *mut bool,
) -> i32;

/// `NV_RESOURCE_PARAMS_V1`.
#[repr(C)]
struct ResourceParams {
    version: u32,
    flags: u32,
}

struct Api {
    query_vidmem: Option<QueryVidmem>,
    create: Option<CreateCommitted>,
}

/// Buffers made in card memory so far, and their bytes.
pub(crate) static MADE: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Asked for and refused (by the driver or for want of room).
pub(crate) static REFUSED: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_CVV`: see the module's documentation.
pub(crate) fn wanted(what: u32) -> bool {
    static MASK: OnceLock<u32> = OnceLock::new();
    let mask = *MASK.get_or_init(|| {
        std::env::var("VICTORY_CVV")
            .ok()
            .and_then(|v| {
                let v = v.trim();
                match v.strip_prefix("0x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => v.parse().ok(),
                }
            })
            .unwrap_or(0)
    });
    mask & what != 0
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
        let dll: Vec<u16> = "nvapi64.dll".encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name; System32 only.
        let module = unsafe { LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            tracing::info!("NVAPI: no nvapi64.dll (not an NVIDIA driver)");
            return None;
        }
        // SAFETY: a loaded module and a NUL-terminated name.
        let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }?;
        // SAFETY: NVAPI's one export has this signature.
        let query: QueryInterface = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryInterface>(query) };
        let get = |id: u32| {
            // SAFETY: asks the driver for a function by its id; null if it has none.
            let p = unsafe { query(id) };
            (!p.is_null()).then_some(p)
        };
        // SAFETY: the id is `NvAPI_Initialize`'s, whose signature this is.
        let init = unsafe { std::mem::transmute::<*mut c_void, Initialize>(get(INITIALIZE)?) };
        // SAFETY: no arguments; may be called more than once.
        let status = unsafe { init() };
        if status != 0 {
            tracing::info!(status, "NVAPI: initialisation failed");
            return None;
        }
        Some(Api {
            // SAFETY: the ids are these functions' (nvapi_interface.h).
            query_vidmem: get(QUERY_CPU_VISIBLE_VIDMEM).map(|p| unsafe { std::mem::transmute::<*mut c_void, QueryVidmem>(p) }),
            // SAFETY: as above.
            create: get(CREATE_COMMITTED_RESOURCE).map(|p| unsafe { std::mem::transmute::<*mut c_void, CreateCommitted>(p) }),
        })
    })
    .as_ref()
}

/// The card memory the CPU can map, all of it and what is free, in bytes.
pub(crate) fn cpu_visible_vidmem(device: &ID3D12Device) -> Option<(u64, u64)> {
    let query = api()?.query_vidmem?;
    let (mut total, mut free) = (0u64, 0u64);
    // SAFETY: a live device and two out pointers.
    let status = unsafe { query(device.as_raw(), &raw mut total, &raw mut free) };
    (status == 0).then_some((total, free))
}

/// Says once in the log what NVAPI offers on this PC.
pub(crate) fn log_once(device: &ID3D12Device) {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let api = api();
        match cpu_visible_vidmem(device) {
            Some((total, free)) => tracing::info!(
                "NVAPI: card memory the CPU maps (Windows 10 path, VICTORY_CVV): {} MB, {} MB free; buffer creation there {}",
                total >> 20,
                free >> 20,
                if api.is_some_and(|a| a.create.is_some()) { "offered" } else { "not offered" }
            ),
            None => tracing::info!(nvapi = api.is_some(), "NVAPI: card memory the CPU maps not known (VICTORY_CVV has no effect)"),
        }
    });
}

/// An upload buffer of `size` bytes in card memory, mapped for the CPU (to
/// write only: a read crosses the bus a few bytes at a time), in the generic
/// read state shaders, copies and indirect arguments read.
pub(crate) fn upload_buffer(device: &ID3D12Device, size: u64) -> Option<(ID3D12Resource, *mut u8)> {
    let Some(create) = api().and_then(|a| a.create) else {
        REFUSED.fetch_add(1, Ordering::Relaxed);
        return None;
    };
    // Leave a quarter of what the CPU can map free for the driver and the rest.
    if let Some((total, free)) = cpu_visible_vidmem(device)
        && free.saturating_sub(size) < total / 4
    {
        REFUSED.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let params = ResourceParams {
        version: size_of::<ResourceParams>() as u32 | 1 << 16,
        flags: FLAG_CPUVISIBLE_VIDMEM,
    };
    let iid = ID3D12Resource::IID;
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: a live device, descriptions on the stack, the resource's interface id
    // and an out pointer; no clear value for a buffer.
    let status = unsafe {
        create(
            device.as_raw(),
            &raw const heap,
            D3D12_HEAP_FLAG_NONE,
            &raw const desc,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            std::ptr::null(),
            &raw const params,
            &raw const iid,
            &raw mut out,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || out.is_null() {
        if REFUSED.fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::warn!(status, size, "NVAPI: no upload buffer in card memory");
        }
        return None;
    }
    // SAFETY: an owned reference the driver handed out.
    let buffer = unsafe { ID3D12Resource::from_raw(out) };
    let mut data = std::ptr::null_mut();
    // SAFETY: a live upload buffer, mapped whole.
    if unsafe { buffer.Map(0, None, Some(&mut data)) }.is_err() || data.is_null() {
        REFUSED.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    MADE[0].fetch_add(1, Ordering::Relaxed);
    MADE[1].fetch_add(size, Ordering::Relaxed);
    Some((buffer, data.cast()))
}
