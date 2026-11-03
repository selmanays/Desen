//! The C ABI the page's JavaScript calls (no wasm-bindgen).
//!
//! Protocol, all integers are wasm `i32`/`f64`:
//! 1. `desen_create()` returns an instance handle. The export is defined by
//!    [`export_create!`](crate::export_create) where the concrete core and
//!    renderer are known.
//! 2. To send bytes the page calls `desen_alloc(len)`, writes `len` bytes at
//!    the returned pointer and passes pointer and length to `desen_send` (a
//!    wire message) or `desen_load` (a package archive). Both take ownership
//!    of the buffer; `desen_free` releases a buffer the page did not pass on.
//! 3. `desen_send`, `desen_load` and `desen_tick` return the length of the
//!    encoded output; `desen_output_ptr` points at it. It stays valid until
//!    the next call on the same handle. `desen_update` takes a JSON request
//!    and a buffer of bytes it is about, and its output is the JSON answer
//!    ([`crate::update`]).
//! 4. After a tick that reports a frame, `desen_pixels_ptr` and
//!    `desen_pixels_len` describe the straight-alpha RGBA8 pixels the page
//!    copies into its canvas.
//! 5. `desen_destroy` frees the instance.
//!
//! Pointers into the module's memory move when memory grows, so the page
//! re-reads them after every call.

use crate::shell::Shell;
use crate::wire::WIRE_VERSION;

/// Boxes `shell` and returns its handle for the page.
pub fn into_handle(shell: Shell) -> *mut Shell {
    Box::into_raw(Box::new(shell))
}

/// Defines the `desen_create` export: `$shell` is an expression producing
/// the [`Shell`](crate::shell::Shell) each new instance runs.
#[macro_export]
macro_rules! export_create {
    ($shell:expr) => {
        /// Creates an instance and returns its handle.
        #[unsafe(no_mangle)]
        pub extern "C" fn desen_create() -> *mut $crate::shell::Shell {
            $crate::platform::into_handle($shell)
        }
    };
}

// The module's instances run the engine with the CPU renderer for the
// window and for cursor images.
crate::export_create!(Shell::new(
    Box::new(desen_core::engine::Engine::new()),
    Box::new(desen_render_cpu::Renderer::new()),
    Box::new(desen_render_cpu::Renderer::new()),
));

/// The wire format version the module speaks.
#[unsafe(no_mangle)]
pub extern "C" fn desen_wire_version() -> u32 {
    u32::from(WIRE_VERSION)
}

/// Allocates a zeroed buffer of `len` bytes for the page to fill.
#[unsafe(no_mangle)]
pub extern "C" fn desen_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>()
}

/// Takes back a buffer from [`desen_alloc`].
///
/// # Safety
/// `ptr` and `len` must be exactly a pointer returned by [`desen_alloc`] and
/// the length passed to it, and the buffer must not have been released or
/// handed to another export.
unsafe fn take_buffer(ptr: *mut u8, len: usize) -> Box<[u8]> {
    // SAFETY: by this function's contract the pointer and length describe a
    // live `Box<[u8]>` that `desen_alloc` leaked with `Box::into_raw`, so
    // rebuilding the box from the same fat pointer is sound and unique.
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) }
}

/// Releases a buffer from [`desen_alloc`] that was not passed on.
///
/// # Safety
/// As for `take_buffer`: `ptr` and `len` come from one [`desen_alloc`] call
/// and the buffer was not released or passed on before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller upholds `take_buffer`'s contract.
    drop(unsafe { take_buffer(ptr, len) });
}

/// Borrows the instance behind a handle.
///
/// # Safety
/// `handle` must come from `desen_create`, not be destroyed, and not be
/// borrowed elsewhere; the page is single-threaded and calls one export
/// at a time.
unsafe fn instance<'a>(handle: *mut Shell) -> Option<&'a mut Shell> {
    // SAFETY: by this function's contract a non-null handle points at a live
    // `Shell` boxed by `into_handle`, and no other reference to it exists
    // while an export runs.
    unsafe { handle.as_mut() }
}

/// Frees an instance.
///
/// # Safety
/// `handle` must come from `desen_create` and not be destroyed yet; it must
/// not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_destroy(handle: *mut Shell) {
    if !handle.is_null() {
        // SAFETY: a live handle is a `Box<Shell>` leaked by `into_handle`,
        // and the caller promises not to use it again.
        drop(unsafe { Box::from_raw(handle) });
    }
}

/// Sends one wire message; returns the output length.
///
/// # Safety
/// `handle` as for `desen_destroy` (still live); `ptr` and `len` as for
/// [`desen_free`]. The buffer is consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_send(handle: *mut Shell, ptr: *mut u8, len: usize) -> usize {
    // SAFETY: the caller passes a buffer from `desen_alloc` exactly once.
    let bytes = unsafe { take_buffer(ptr, len) };
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.send_encoded(&bytes).len(),
        None => 0,
    }
}

/// Sends `load` with the package archive in the buffer (no hash, no
/// bindings); returns the output length.
///
/// # Safety
/// As for [`desen_send`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_load(handle: *mut Shell, t: f64, ptr: *mut u8, len: usize) -> usize {
    // SAFETY: the caller passes a buffer from `desen_alloc` exactly once.
    let archive = Vec::from(unsafe { take_buffer(ptr, len) });
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.load(t, archive).len(),
        None => 0,
    }
}

/// Answers one release-check request (JSON) about the bytes in the
/// second buffer, which may be empty; returns the output length.
///
/// # Safety
/// As for [`desen_send`], for both buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_update(
    handle: *mut Shell,
    ptr: *mut u8,
    len: usize,
    bytes_ptr: *mut u8,
    bytes_len: usize,
) -> usize {
    // SAFETY: the caller passes two buffers from `desen_alloc`, each once.
    let (request, bytes) = unsafe { (take_buffer(ptr, len), take_buffer(bytes_ptr, bytes_len)) };
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.update(&request, &bytes).len(),
        None => 0,
    }
}

/// Sends `tick`; returns the output length.
///
/// # Safety
/// `handle` is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_tick(handle: *mut Shell, t: f64) -> usize {
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.tick(t).len(),
        None => 0,
    }
}

/// Repaints an admitted media resource with premultiplied RGBA8 pixels.
/// This is a shell/renderer call, not a Core message. `id_lo` and `id_hi`
/// carry one u64 without JavaScript f64 precision loss. The pixel buffer is
/// consumed exactly once even for a rejected/removed resource.
///
/// # Safety
/// `handle` is live; `ptr` and `len` satisfy [`desen_free`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_media(
    handle: *mut Shell,
    id_lo: u32,
    id_hi: u32,
    width: u32,
    height: u32,
    ptr: *mut u8,
    len: usize,
) -> usize {
    // SAFETY: the caller passes a buffer from desen_alloc exactly once.
    let pixels = Vec::from(unsafe { take_buffer(ptr, len) });
    let image =
        desen_frame::ImageResource { id: u64::from(id_lo) | (u64::from(id_hi) << 32), width, height, pixels };
    // SAFETY: the caller passes a live exclusively borrowed handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.media(image).len(),
        None => 0,
    }
}

/// Validates one bounded DSM1 metadata snapshot before platform decoding.
/// The result is JSON, not a Core message or renderer output.
///
/// # Safety
/// `handle` is live; `ptr` and `len` satisfy [`desen_free`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_media_admit(handle: *mut Shell, ptr: *mut u8, len: usize) -> usize {
    // SAFETY: the caller passes one exact desen_alloc receipt, consumed once.
    let bytes = unsafe { take_buffer(ptr, len) };
    // SAFETY: the caller passes a live exclusively borrowed instance handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.admit_media(&bytes).len(),
        None => 0,
    }
}

/// The last output's bytes.
///
/// # Safety
/// `handle` is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_output_ptr(handle: *mut Shell) -> *const u8 {
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.output().as_ptr(),
        None => std::ptr::null(),
    }
}

/// # Safety
/// `handle` is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_output_len(handle: *mut Shell) -> usize {
    // SAFETY: the caller passes a live handle.
    unsafe { instance(handle) }.map_or(0, |shell| shell.output().len())
}

/// The presented pixels: straight-alpha RGBA8 of the last frame's size.
///
/// # Safety
/// `handle` is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_pixels_ptr(handle: *mut Shell) -> *const u8 {
    // SAFETY: the caller passes a live handle.
    match unsafe { instance(handle) } {
        Some(shell) => shell.pixels().as_ptr(),
        None => std::ptr::null(),
    }
}

/// # Safety
/// `handle` is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_pixels_len(handle: *mut Shell) -> usize {
    // SAFETY: the caller passes a live handle.
    unsafe { instance(handle) }.map_or(0, |shell| shell.pixels().len())
}
