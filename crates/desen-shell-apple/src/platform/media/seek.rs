//! A real BOOL seek completion block; Arc lifetimes and revisions survive
//! asynchronous callbacks without retaining a view, player or raw Rust borrow.
use super::super::ffi::BOOL;
use super::super::{
    ffi,
    objc::{Encode, bool_of},
};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
#[derive(Default)]
pub(crate) struct Lifetime {
    pub closed: AtomicBool,
    pub revision: AtomicU64,
}
pub(crate) struct CompletionState {
    pub lifetime: Arc<Lifetime>,
    pub revision: u64,
    pub result: Mutex<Option<bool>>,
}
impl CompletionState {
    pub(crate) fn new(lifetime: Arc<Lifetime>, revision: u64) -> Arc<Self> {
        Arc::new(Self { lifetime, revision, result: Mutex::new(None) })
    }
    pub(crate) fn take(&self) -> Option<bool> {
        self.result.lock().ok()?.take()
    }
}
#[repr(C)]
struct Descriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut Literal, *const Literal),
    dispose: unsafe extern "C" fn(*const Literal),
    signature: *const c_char,
}
#[repr(C)]
struct Literal {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut Literal, BOOL),
    descriptor: *const Descriptor,
    state: *const CompletionState,
}
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct Completion(*mut Literal);
// SAFETY: Clang block argument encoding, with the separate exact BOOL invoke.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}
// SAFETY: immutable descriptor and signature have static lifetime.
unsafe impl Sync for Descriptor {}
#[cfg(any(target_arch = "aarch64", not(target_os = "macos")))]
const SIGNATURE: &std::ffi::CStr = c"v12@?0B8";
#[cfg(not(any(target_arch = "aarch64", not(target_os = "macos"))))]
const SIGNATURE: &std::ffi::CStr = c"v12@?0c8";
static DESCRIPTOR: Descriptor = Descriptor {
    reserved: 0,
    size: std::mem::size_of::<Literal>(),
    copy,
    dispose,
    signature: SIGNATURE.as_ptr(),
};
unsafe extern "C" fn copy(dst: *mut Literal, src: *const Literal) {
    // SAFETY: copied literal contains the source Arc allocation; the stack
    // owner remains alive during Block_copy, and each heap copy owns a count.
    unsafe {
        (*dst).state = (*src).state;
        Arc::increment_strong_count((*dst).state);
    }
}
unsafe extern "C" fn dispose(block: *const Literal) {
    // SAFETY: exactly the Arc count installed for this block's heap copy.
    unsafe {
        Arc::decrement_strong_count((*block).state);
    }
}
unsafe extern "C" fn invoke(block: *mut Literal, finished: BOOL) {
    // SAFETY: a live copied block owns its CompletionState until dispose.
    let state = unsafe { &*(*block).state };
    if !state.lifetime.closed.load(Ordering::Acquire)
        && let Ok(mut slot) = state.result.lock()
    {
        *slot = Some(bool_of(finished));
    }
}
pub(crate) fn with_completion<R>(state: &Arc<CompletionState>, f: impl FnOnce(Completion) -> R) -> R {
    let mut literal = Literal {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke,
        descriptor: &DESCRIPTOR,
        state: Arc::as_ptr(state),
    };
    f(Completion(&raw mut literal))
}
