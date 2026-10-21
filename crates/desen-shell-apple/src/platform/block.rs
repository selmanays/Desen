//! Blocks the shells hand to the frameworks as completion handlers, in
//! Clang's block ABI: a block keeps one object alive, carries one word of
//! context, and calls a Rust function with both and what the framework
//! passes: two objects ([`with_completion`]), one ([`with_handler`]) or
//! none ([`with_done`]). Each signature has its own literal and
//! descriptor; none is cast to another.
//!
//! The block starts on the caller's stack; a framework that keeps it
//! copies it to the heap (`Block_copy`), and the copy helper retains the
//! object for that copy, the dispose helper releases it. The stack block's
//! own reference ends when [`with_completion`] returns.

use std::ffi::{CStr, c_char, c_void};

use super::ffi::{self, Object};
use super::objc::Encode;

/// `BLOCK_HAS_COPY_DISPOSE` and `BLOCK_HAS_SIGNATURE` (Block_private.h).
const HAS_COPY_DISPOSE: i32 = 1 << 25;
const HAS_SIGNATURE: i32 = 1 << 30;

/// What a completion runs: the kept object, the context and the
/// framework's two arguments. It runs on whatever thread the framework
/// calls back on.
pub type Call = extern "C" fn(kept: *mut Object, context: usize, first: *mut Object, second: *mut Object);

#[repr(C)]
struct Descriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(dst: *mut Literal, src: *const Literal),
    dispose: unsafe extern "C" fn(block: *const Literal),
    signature: *const c_char,
}

/// The block literal: the ABI's header, then what it captures.
#[repr(C)]
pub struct Literal {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(block: *mut Literal, first: *mut Object, second: *mut Object),
    descriptor: *const Descriptor,
    kept: *mut Object,
    /// Plain data: `Block_copy` copies it with the literal.
    context: usize,
    call: Call,
}

/// A block argument: `void (^)(id, id)`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Completion(*mut Literal);

// SAFETY: a block is an object pointer; `@?` is its encoding.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
    const STRET: bool = false;
}

const SIGNATURE: &CStr = c"v24@?0@8@16";

// SAFETY: the descriptor is immutable and its pointer is to a static C
// string; the runtime only reads it.
unsafe impl Sync for Descriptor {}

static DESCRIPTOR: Descriptor =
    Descriptor { reserved: 0, size: size_of::<Literal>(), copy, dispose, signature: SIGNATURE.as_ptr() };

unsafe extern "C" fn invoke(block: *mut Literal, first: *mut Object, second: *mut Object) {
    // SAFETY: the runtime invokes a live block of ours.
    let block = unsafe { &*block };
    (block.call)(block.kept, block.context, first, second);
}

unsafe extern "C" fn copy(dst: *mut Literal, src: *const Literal) {
    // SAFETY: `Block_copy` moved the literal into `dst` and calls this
    // once for it; the kept object is live while `src` is.
    unsafe {
        (*dst).kept = (*src).kept;
        ffi::objc_retain((*dst).kept);
    }
}

unsafe extern "C" fn dispose(block: *const Literal) {
    // SAFETY: the runtime disposes a heap copy once; its retain from
    // `copy` ends here.
    unsafe { ffi::objc_release((*block).kept) };
}

/// Runs `f` with a completion block that keeps `kept` alive for every
/// copy the framework makes and calls `call` with it and `context`.
///
/// # Safety
/// `kept` is a live object; `call` is safe on any thread with the objects
/// the framework passes.
pub unsafe fn with_completion<R>(
    kept: *mut Object,
    context: usize,
    call: Call,
    f: impl FnOnce(Completion) -> R,
) -> R {
    // SAFETY: the caller vouches for `kept`; the stack block holds this
    // reference until the end of this function.
    unsafe { ffi::objc_retain(kept) };
    let mut literal = Literal {
        // The stack block class's address is all that is used.
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: HAS_COPY_DISPOSE | HAS_SIGNATURE,
        reserved: 0,
        invoke,
        descriptor: &DESCRIPTOR,
        kept,
        context,
        call,
    };
    let result = f(Completion(&mut literal));
    // SAFETY: the stack block's reference from above; a heap copy holds
    // its own.
    unsafe { ffi::objc_release(kept) };
    result
}

/// What a one-argument handler runs: the kept object, the context and the
/// framework's argument, on the thread the framework calls back on.
pub type Call1 = extern "C" fn(kept: *mut Object, context: usize, argument: *mut Object);

#[repr(C)]
struct Descriptor1 {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(dst: *mut Literal1, src: *const Literal1),
    dispose: unsafe extern "C" fn(block: *const Literal1),
    signature: *const c_char,
}

/// A one-argument block literal: the ABI's header, then what it captures.
#[repr(C)]
pub struct Literal1 {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(block: *mut Literal1, argument: *mut Object),
    descriptor: *const Descriptor1,
    kept: *mut Object,
    context: usize,
    call: Call1,
}

/// A block argument: `void (^)(id)`, such as a `UIAction` handler.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Handler(*mut Literal1);

// SAFETY: a block is an object pointer; `@?` is its encoding.
unsafe impl Encode for Handler {
    const ENCODING: &'static str = "@?";
    const STRET: bool = false;
}

const SIGNATURE1: &CStr = c"v16@?0@8";

// SAFETY: as `Descriptor`.
unsafe impl Sync for Descriptor1 {}

static DESCRIPTOR1: Descriptor1 = Descriptor1 {
    reserved: 0,
    size: size_of::<Literal1>(),
    copy: copy1,
    dispose: dispose1,
    signature: SIGNATURE1.as_ptr(),
};

unsafe extern "C" fn invoke1(block: *mut Literal1, argument: *mut Object) {
    // SAFETY: the runtime invokes a live block of ours.
    let block = unsafe { &*block };
    (block.call)(block.kept, block.context, argument);
}

unsafe extern "C" fn copy1(dst: *mut Literal1, src: *const Literal1) {
    // SAFETY: as `copy`.
    unsafe {
        (*dst).kept = (*src).kept;
        ffi::objc_retain((*dst).kept);
    }
}

unsafe extern "C" fn dispose1(block: *const Literal1) {
    // SAFETY: as `dispose`.
    unsafe { ffi::objc_release((*block).kept) };
}

/// Runs `f` with a one-argument block that keeps `kept` alive for every
/// copy the framework makes and calls `call` with it, `context` and the
/// framework's argument.
///
/// # Safety
/// `kept` is a live object; `call` is safe on the thread the framework
/// calls back on.
pub unsafe fn with_handler<R>(
    kept: *mut Object,
    context: usize,
    call: Call1,
    f: impl FnOnce(Handler) -> R,
) -> R {
    // SAFETY: the caller vouches for `kept`; the stack block holds this
    // reference until the end of this function.
    unsafe { ffi::objc_retain(kept) };
    let mut literal = Literal1 {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: HAS_COPY_DISPOSE | HAS_SIGNATURE,
        reserved: 0,
        invoke: invoke1,
        descriptor: &DESCRIPTOR1,
        kept,
        context,
        call,
    };
    let result = f(Handler(&mut literal));
    // SAFETY: the stack block's reference from above.
    unsafe { ffi::objc_release(kept) };
    result
}

/// What a no-argument completion runs: the kept object and the context.
pub type Call0 = extern "C" fn(kept: *mut Object, context: usize);

#[repr(C)]
struct Descriptor0 {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(dst: *mut Literal0, src: *const Literal0),
    dispose: unsafe extern "C" fn(block: *const Literal0),
    signature: *const c_char,
}

/// A no-argument block literal: the ABI's header, then what it captures.
#[repr(C)]
pub struct Literal0 {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(block: *mut Literal0),
    descriptor: *const Descriptor0,
    kept: *mut Object,
    context: usize,
    call: Call0,
}

/// A block argument: `void (^)(void)`, such as an animator's completion.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Done(*mut Literal0);

// SAFETY: a block is an object pointer; `@?` is its encoding.
unsafe impl Encode for Done {
    const ENCODING: &'static str = "@?";
    const STRET: bool = false;
}

const SIGNATURE0: &CStr = c"v8@?0";

// SAFETY: as `Descriptor`.
unsafe impl Sync for Descriptor0 {}

static DESCRIPTOR0: Descriptor0 = Descriptor0 {
    reserved: 0,
    size: size_of::<Literal0>(),
    copy: copy0,
    dispose: dispose0,
    signature: SIGNATURE0.as_ptr(),
};

unsafe extern "C" fn invoke0(block: *mut Literal0) {
    // SAFETY: the runtime invokes a live block of ours.
    let block = unsafe { &*block };
    (block.call)(block.kept, block.context);
}

unsafe extern "C" fn copy0(dst: *mut Literal0, src: *const Literal0) {
    // SAFETY: as `copy`.
    unsafe {
        (*dst).kept = (*src).kept;
        ffi::objc_retain((*dst).kept);
    }
}

unsafe extern "C" fn dispose0(block: *const Literal0) {
    // SAFETY: as `dispose`.
    unsafe { ffi::objc_release((*block).kept) };
}

/// Runs `f` with a no-argument block that keeps `kept` alive for every
/// copy the framework makes and calls `call` with it and `context`.
///
/// # Safety
/// `kept` is a live object; `call` is safe on the thread the framework
/// calls back on.
pub unsafe fn with_done<R>(kept: *mut Object, context: usize, call: Call0, f: impl FnOnce(Done) -> R) -> R {
    // SAFETY: the caller vouches for `kept`; the stack block holds this
    // reference until the end of this function.
    unsafe { ffi::objc_retain(kept) };
    let mut literal = Literal0 {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: HAS_COPY_DISPOSE | HAS_SIGNATURE,
        reserved: 0,
        invoke: invoke0,
        descriptor: &DESCRIPTOR0,
        kept,
        context,
        call,
    };
    let result = f(Done(&mut literal));
    // SAFETY: the stack block's reference from above.
    unsafe { ffi::objc_release(kept) };
    result
}
