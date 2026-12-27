use std::ffi::c_void;
use std::sync::OnceLock;

type DirectInput8CreateFn = unsafe extern "system" fn(
    hinst: *mut c_void,
    dw_version: u32,
    riidltf: *const c_void,
    ppv_out: *mut *mut c_void,
    punk_outer: *mut c_void,
) -> i32;

const E_FAIL: i32 = 0x8000_4005u32 as i32;

#[cfg(windows)]
extern "system" {
    fn GetSystemDirectoryW(lp_buffer: *mut u16, u_size: u32) -> u32;
    fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
}

static REAL_DIRECT_INPUT8_CREATE: OnceLock<Option<DirectInput8CreateFn>> = OnceLock::new();

#[cfg(windows)]
fn resolve_real_dinput8() -> Option<DirectInput8CreateFn> {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let mut path_str = String::from_utf16_lossy(&buf[..len]);
    if !path_str.ends_with('\\') {
        path_str.push('\\');
    }
    path_str.push_str("dinput8.dll");
    let wide: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let proc = unsafe { GetProcAddress(module, b"DirectInput8Create\0".as_ptr()) };
    if proc.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute::<*mut c_void, DirectInput8CreateFn>(proc) })
}

#[cfg(not(windows))]
fn resolve_real_dinput8() -> Option<DirectInput8CreateFn> {
    None
}

#[no_mangle]
pub unsafe extern "system" fn DirectInput8Create(
    hinst: *mut c_void,
    dw_version: u32,
    riidltf: *const c_void,
    ppv_out: *mut *mut c_void,
    punk_outer: *mut c_void,
) -> i32 {
    crate::ensure_started();
    let func = REAL_DIRECT_INPUT8_CREATE.get_or_init(resolve_real_dinput8);
    match func {
        Some(f) => f(hinst, dw_version, riidltf, ppv_out, punk_outer),
        None => E_FAIL,
    }
}

#[no_mangle]
pub extern "C" fn ds1_ap_proxy_marker() -> u32 {
    0x4453_3141
}
