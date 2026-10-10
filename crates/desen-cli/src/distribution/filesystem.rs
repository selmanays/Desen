//! Atomic directory names from the platform filesystem API. A checked
//! package is installed whole; the visible source is never partly populated.

use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn names(from: &Path, to: &Path) -> Result<(std::ffi::CString, std::ffi::CString), String> {
    use std::os::unix::ffi::OsStrExt;
    let from = std::ffi::CString::new(from.as_os_str().as_bytes()).map_err(|_| "invalid source path")?;
    let to = std::ffi::CString::new(to.as_os_str().as_bytes()).map_err(|_| "invalid destination path")?;
    Ok((from, to))
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn renamex_np(from: *const std::ffi::c_char, to: *const std::ffi::c_char, flags: u32) -> std::ffi::c_int;
}

#[cfg(target_os = "macos")]
fn rename(from: &Path, to: &Path, swap: bool) -> Result<(), String> {
    let (from, to) = names(from, to)?;
    // SAFETY: both arguments are live NUL-terminated paths. The SDK's
    // RENAME_SWAP (2) exchanges names atomically; RENAME_EXCL (4) refuses
    // an existing target. Unsupported filesystems return an error.
    let result = unsafe { renamex_np(from.as_ptr(), to.as_ptr(), if swap { 2 } else { 4 }) };
    if result == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}

#[cfg(target_os = "linux")]
fn rename(from: &Path, to: &Path, swap: bool) -> Result<(), String> {
    use std::ffi::{c_char, c_int, c_void};
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    type Rename = unsafe extern "C" fn(c_int, *const c_char, c_int, *const c_char, u32) -> c_int;
    let (from, to) = names(from, to)?;
    // SAFETY: RTLD_DEFAULT (null on Linux) searches the already loaded libc.
    // This optional lookup lets older libc report an explicit limitation.
    let symbol = unsafe { dlsym(std::ptr::null_mut(), c"renameat2".as_ptr()) };
    if symbol.is_null() {
        return Err("this system does not provide atomic registry directory replacement".into());
    }
    // SAFETY: libc exports renameat2 with this documented C signature.
    let rename = unsafe { std::mem::transmute::<*mut c_void, Rename>(symbol) };
    // SAFETY: AT_FDCWD is -100; live path strings and RENAME_EXCHANGE (2)
    // or RENAME_NOREPLACE (1) request one atomic kernel operation.
    let result = unsafe { rename(-100, from.as_ptr(), -100, to.as_ptr(), if swap { 2 } else { 1 }) };
    if result == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn rename(from: &Path, to: &Path, swap: bool) -> Result<(), String> {
    let _ = (from, to, swap);
    Err("this platform does not provide atomic registry directory replacement".into())
}

pub(super) fn exclusive(from: &Path, to: &Path) -> Result<(), String> {
    rename(from, to, false)
}
pub(super) fn exchange(from: &Path, to: &Path) -> Result<(), String> {
    rename(from, to, true)
}
