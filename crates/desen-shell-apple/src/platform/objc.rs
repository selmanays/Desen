//! The Objective-C runtime core: selectors, classes, typed message sends,
//! owned references, autorelease pools and run-time class definition.
//!
//! Invariants every caller relies on:
//! - A message is sent only with the exact C signature of the method
//!   (arm64 passes variadic arguments differently, so `objc_msgSend` is never
//!   called as a variadic function).
//! - Every object pointer passed on is nil or a live object.
//! - UI framework objects (AppKit, UIKit) are touched only on the main
//!   thread ([`MainThread`]).

use std::ffi::{CStr, CString, c_void};
use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};

use super::ffi::{self, BOOL, Class, MsgSendFn, Object, RawSel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotMainThread,
    MissingClass(&'static CStr),
    MissingProtocol(&'static CStr),
    ClassExists(&'static CStr),
    AddMethod(&'static CStr),
    AddIvar(&'static CStr),
    AddProtocol(&'static CStr),
    MissingIvar(&'static CStr),
    /// A call that must return an object returned nil.
    Nil(&'static str),
    /// The system lacks an API this shell needs.
    Unavailable(&'static str),
    /// A type encoding contained a NUL byte.
    Encoding,
    /// The object was closed for good and does no more work.
    Closed(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotMainThread => f.write_str("the UI framework is used off the main thread"),
            Error::MissingClass(name) => write!(f, "no class {name:?}"),
            Error::MissingProtocol(name) => write!(f, "no protocol {name:?}"),
            Error::ClassExists(name) => write!(f, "a class {name:?} exists already"),
            Error::AddMethod(name) => write!(f, "cannot add the method {name:?}"),
            Error::AddIvar(name) => write!(f, "cannot add the instance variable {name:?}"),
            Error::AddProtocol(name) => write!(f, "cannot adopt the protocol {name:?}"),
            Error::MissingIvar(name) => write!(f, "no instance variable {name:?}"),
            Error::Nil(call) => write!(f, "{call} returned nil"),
            Error::Unavailable(what) => write!(f, "this system lacks {what}"),
            Error::Encoding => f.write_str("a type encoding holds a NUL byte"),
            Error::Closed(what) => write!(f, "{what} is closed"),
        }
    }
}

/// Proof that the current thread is the main thread; `!Send`, `!Sync`.
#[derive(Debug, Clone, Copy)]
pub struct MainThread(PhantomData<*mut ()>);

impl MainThread {
    pub fn get() -> Result<MainThread, Error> {
        if ffi::pthread_main_np() != 0 { Ok(MainThread(PhantomData)) } else { Err(Error::NotMainThread) }
    }
}

/// `SEL`: an interned, immortal selector.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sel(RawSel);

impl Sel {
    pub fn register(name: &CStr) -> Sel {
        // SAFETY: `name` is NUL-terminated; the runtime copies it when it
        // interns a new selector and never returns NULL.
        Sel(unsafe { ffi::sel_registerName(name.as_ptr()) })
    }

    /// For [`sel!`]: registers once, then reads the cache.
    pub fn cached(cache: &AtomicPtr<c_void>, name: &'static CStr) -> Sel {
        let hit = cache.load(Ordering::Relaxed);
        if !hit.is_null() {
            return Sel(hit);
        }
        let sel = Sel::register(name);
        cache.store(sel.0.cast_mut(), Ordering::Relaxed);
        sel
    }

    /// The null selector, for a nullable `SEL` argument.
    pub fn null() -> Sel {
        Sel(std::ptr::null())
    }

    pub fn name(self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        // SAFETY: a registered selector's name is a NUL-terminated string
        // that lives as long as the selector, which is the whole process.
        unsafe { CStr::from_ptr(ffi::sel_getName(self.0)) }.to_string_lossy().into_owned()
    }
}

/// A cached selector: `sel!(c"setTitle:")`.
#[macro_export]
macro_rules! sel {
    ($name:literal) => {{
        static CACHE: ::std::sync::atomic::AtomicPtr<::std::ffi::c_void> =
            ::std::sync::atomic::AtomicPtr::new(::std::ptr::null_mut());
        $crate::platform::objc::Sel::cached(&CACHE, $name)
    }};
}
pub use crate::sel;

/// A registered class. Classes are never unloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassRef(NonNull<Class>);

// SAFETY: a registered class lives for the whole process and the runtime's
// class queries are thread-safe; the pointer is only ever read.
unsafe impl Send for ClassRef {}
// SAFETY: as for `Send`.
unsafe impl Sync for ClassRef {}

impl ClassRef {
    pub fn get(name: &'static CStr) -> Result<ClassRef, Error> {
        // SAFETY: `name` is NUL-terminated; the lookup has no other contract.
        let ptr = unsafe { ffi::objc_getClass(name.as_ptr()) };
        NonNull::new(ptr.cast_mut()).map(ClassRef).ok_or(Error::MissingClass(name))
    }

    pub fn as_ptr(self) -> *const Class {
        self.0.as_ptr()
    }

    /// A class is an object; class methods are sent to this.
    pub fn as_object(self) -> *mut Object {
        self.0.as_ptr().cast()
    }

    pub fn conforms_to(self, protocol: &'static CStr) -> bool {
        // SAFETY: `protocol` is NUL-terminated.
        let proto = unsafe { ffi::objc_getProtocol(protocol.as_ptr()) };
        // SAFETY: the class is registered; a NULL protocol returns NO.
        !proto.is_null() && bool_of(unsafe { ffi::class_conformsToProtocol(self.as_ptr(), proto) })
    }

    /// Whether instances answer `sel` (`+instancesRespondToSelector:`).
    pub fn instances_respond_to(self, sel: Sel) -> bool {
        // SAFETY: `+instancesRespondToSelector:` takes a SEL and returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"instancesRespondToSelector:"), (sel,)) })
    }
}

/// A type that crosses a message send by value.
///
/// # Safety
/// The type's C ABI (size, alignment, register class) is that of the C type
/// `ENCODING` describes, and `STRET` is true exactly when x86_64 returns it
/// in memory (larger than 16 bytes).
pub unsafe trait Encode: Copy {
    const ENCODING: &'static str;
    const STRET: bool = false;
}

macro_rules! encode {
    ($($t:ty => $e:literal),* $(,)?) => {$(
        // SAFETY: the Rust type has the C layout the encoding names.
        unsafe impl Encode for $t { const ENCODING: &'static str = $e; }
    )*};
}

encode! {
    () => "v", bool => "B", i8 => "c", i16 => "s", u16 => "S", i32 => "i", u32 => "I",
    isize => "q", usize => "Q", i64 => "q", u64 => "Q", f32 => "f", f64 => "d",
    *mut Object => "@", *const Object => "@", Sel => ":", *const Class => "#",
    *mut c_void => "^v", *const c_void => "^v", *mut u16 => "^S", *const u16 => "^S",
    *const std::ffi::c_char => "*",
    *const *mut Object => "^@",
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NSPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NSSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

impl NSRect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect { origin: NSPoint { x, y }, size: NSSize { width, height } }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

/// `NSEdgeInsets`: top, left, bottom, right.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NSEdgeInsets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

/// `UIEdgeInsets`: the same four CGFloats under UIKit's name.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UIEdgeInsets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

encode! {
    NSPoint => "{CGPoint=dd}",
    NSSize => "{CGSize=dd}",
    NSRange => "{_NSRange=QQ}",
    *mut NSRange => "^{_NSRange=QQ}",
}

// SAFETY: four f64s, 32 bytes: x86_64 returns it in memory.
unsafe impl Encode for NSRect {
    const ENCODING: &'static str = "{CGRect={CGPoint=dd}{CGSize=dd}}";
    const STRET: bool = cfg!(target_arch = "x86_64");
}

// SAFETY: four f64s, 32 bytes: x86_64 returns it in memory.
unsafe impl Encode for NSEdgeInsets {
    const ENCODING: &'static str = "{NSEdgeInsets=dddd}";
    const STRET: bool = cfg!(target_arch = "x86_64");
}

// SAFETY: four f64s, 32 bytes: x86_64 returns it in memory.
unsafe impl Encode for UIEdgeInsets {
    const ENCODING: &'static str = "{UIEdgeInsets=dddd}";
    const STRET: bool = cfg!(target_arch = "x86_64");
}

/// The argument tuple of a message.
///
/// # Safety
/// `invoke` calls `f` with the receiver, the selector and the tuple's
/// fields as the C signature `(id, SEL, A...) -> R`.
pub unsafe trait Args {
    /// # Safety
    /// `f` is a message-send trampoline and the receiver's method for `sel`
    /// has exactly the C signature `(A...) -> R`.
    unsafe fn invoke<R: Encode>(f: MsgSendFn, receiver: *mut Object, sel: Sel, args: Self) -> R;
}

macro_rules! args {
    ($($a:ident),*) => {
        // SAFETY: the transmute only changes the fn pointer's signature to
        // the one the caller of `invoke` vouches for.
        unsafe impl<$($a: Encode),*> Args for ($($a,)*) {
            #[allow(non_snake_case)]
            unsafe fn invoke<R: Encode>(f: MsgSendFn, receiver: *mut Object, sel: Sel, ($($a,)*): Self) -> R {
                type Typed<R $(, $a)*> = unsafe extern "C-unwind" fn(*mut Object, Sel $(, $a)*) -> R;
                // SAFETY: fn pointers have one size; the caller vouches that
                // the method has this signature.
                let f = unsafe { std::mem::transmute::<MsgSendFn, Typed<R $(, $a)*>>(f) };
                // SAFETY: as above.
                unsafe { f(receiver, sel $(, $a)*) }
            }
        }
    };
}

args!();
args!(A);
args!(A, B);
args!(A, B, C);
args!(A, B, C, D);
args!(A, B, C, D, E);
args!(A, B, C, D, E, F);
args!(A, B, C, D, E, F, G);
args!(A, B, C, D, E, F, G, H);
args!(A, B, C, D, E, F, G, H, I);
args!(A, B, C, D, E, F, G, H, I, J);

// `R` picks the trampoline only on x86_64.
#[cfg_attr(not(target_arch = "x86_64"), allow(clippy::extra_unused_type_parameters))]
fn send_fn<R: Encode>() -> MsgSendFn {
    #[cfg(target_arch = "x86_64")]
    if R::STRET {
        return ffi::objc_msgSend_stret as MsgSendFn;
    }
    ffi::objc_msgSend as MsgSendFn
}

// `R` picks the trampoline only on x86_64.
#[cfg_attr(not(target_arch = "x86_64"), allow(clippy::extra_unused_type_parameters))]
fn send_super_fn<R: Encode>() -> MsgSendFn {
    #[cfg(target_arch = "x86_64")]
    if R::STRET {
        return ffi::objc_msgSendSuper_stret as MsgSendFn;
    }
    ffi::objc_msgSendSuper as MsgSendFn
}

/// Sends `sel` to `receiver`.
///
/// # Safety
/// `receiver` is a live object (never nil when `R` is a struct); its method
/// for `sel` has exactly the C signature `(A...) -> R`; the arguments meet
/// the method's documented preconditions; AppKit receivers are on the main
/// thread.
pub unsafe fn send<A: Args, R: Encode>(receiver: *mut Object, sel: Sel, args: A) -> R {
    // SAFETY: forwarded to the caller.
    unsafe { A::invoke(send_fn::<R>(), receiver, sel, args) }
}

/// Sends `sel` to `receiver` starting the lookup at `superclass`.
///
/// # Safety
/// As for [`send`]; `superclass` is the direct superclass of the class
/// whose method is calling.
pub unsafe fn send_super<A: Args, R: Encode>(
    receiver: *mut Object,
    superclass: ClassRef,
    sel: Sel,
    args: A,
) -> R {
    let sup = ffi::objc_super { receiver, super_class: superclass.as_ptr() };
    // SAFETY: `objc_msgSendSuper` takes `struct objc_super *` where
    // `objc_msgSend` takes `id`; `sup` outlives the call.
    unsafe { A::invoke(send_super_fn::<R>(), (&raw const sup).cast_mut().cast(), sel, args) }
}

/// An Objective-C object type.
///
/// # Safety
/// `Self` is zero-sized and a pointer to it is an object of that class.
pub unsafe trait Message {
    fn as_object(&self) -> *mut Object {
        (self as *const Self).cast_mut().cast()
    }
}

// SAFETY: `Object` is the opaque object type itself.
unsafe impl Message for Object {}

/// Declares opaque, zero-sized object types.
#[macro_export]
macro_rules! object_type {
    ($($name:ident),*) => {$(
        #[repr(C)]
        pub struct $name {
            _obj: $crate::platform::ffi::Object,
        }
        // SAFETY: zero-sized, only ever behind a pointer to the object.
        unsafe impl $crate::platform::objc::Message for $name {}
    )*};
}
pub use crate::object_type;

/// A strong (+1) reference, released on drop.
pub struct Id<T: Message> {
    ptr: NonNull<T>,
}

impl<T: Message> Id<T> {
    /// Takes over a +1 reference (`alloc`, `new`, `copy`, `mutableCopy`,
    /// `init…`, `Create`).
    ///
    /// # Safety
    /// `ptr` is nil or an owned +1 reference to a live `T`.
    pub unsafe fn from_owned(ptr: *mut T) -> Option<Id<T>> {
        NonNull::new(ptr).map(|ptr| Id { ptr })
    }

    /// Retains a +0 reference (every other getter).
    ///
    /// # Safety
    /// `ptr` is nil or a live `T`.
    pub unsafe fn retain(ptr: *mut T) -> Option<Id<T>> {
        let ptr = NonNull::new(ptr)?;
        // SAFETY: the object is live.
        unsafe { ffi::objc_retain(ptr.as_ptr().cast()) };
        Some(Id { ptr })
    }

    pub fn as_ptr(&self) -> *mut T {
        self.ptr.as_ptr()
    }

    /// Hands the reference to the current pool, for returning a +0 object
    /// from a method.
    pub fn autorelease(self) -> *mut T {
        let ptr = self.ptr.as_ptr();
        std::mem::forget(self);
        // SAFETY: we own one reference and give it to the pool.
        unsafe { ffi::objc_autorelease(ptr.cast()) };
        ptr
    }
}

impl<T: Message> Deref for Id<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the object is live while we hold a reference; `T` is
        // zero-sized, so no bytes are claimed.
        unsafe { self.ptr.as_ref() }
    }
}

impl<T: Message> Clone for Id<T> {
    fn clone(&self) -> Self {
        // SAFETY: the object is live; the clone owns the new reference.
        unsafe { ffi::objc_retain(self.ptr.as_ptr().cast()) };
        Id { ptr: self.ptr }
    }
}

impl<T: Message> Drop for Id<T> {
    fn drop(&mut self) {
        // SAFETY: we own exactly one reference.
        unsafe { ffi::objc_release(self.ptr.as_ptr().cast()) }
    }
}

/// Runs `f` inside an autorelease pool. A closure (not a guard) keeps
/// pushes and pops strictly nested.
pub fn autoreleasepool<R>(f: impl FnOnce() -> R) -> R {
    let token = ffi::objc_autoreleasePoolPush();
    let result = f();
    // SAFETY: `token` came from the push above on this thread, and every
    // pool pushed inside `f` was popped by its own closure.
    unsafe { ffi::objc_autoreleasePoolPop(token) };
    result
}

/// A method implementation: `extern "C" fn(*mut Object, Sel, A...) -> R`.
///
/// # Safety
/// `encoding` describes the fn's C signature and `imp` returns it.
pub unsafe trait MethodImp: Copy {
    fn encoding() -> String;
    fn imp(self) -> ffi::Imp;
}

macro_rules! method_imp {
    ($($a:ident),*) => {
        // SAFETY: the encoding is built from the same types as the fn.
        unsafe impl<R: Encode $(, $a: Encode)*> MethodImp for extern "C" fn(*mut Object, Sel $(, $a)*) -> R {
            fn encoding() -> String {
                let mut s = String::from(R::ENCODING);
                s.push_str("@:");
                $(s.push_str($a::ENCODING);)*
                s
            }
            fn imp(self) -> ffi::Imp {
                // SAFETY: fn pointers have one size; the runtime calls it
                // back with the signature `encoding` describes.
                unsafe { std::mem::transmute::<Self, ffi::Imp>(self) }
            }
        }
    };
}

method_imp!();
method_imp!(A);
method_imp!(A, B);
method_imp!(A, B, C);
method_imp!(A, B, C, D);
method_imp!(A, B, C, D, E);

/// One method of a class defined at run time.
pub struct Method {
    pub sel: &'static CStr,
    pub types: String,
    pub imp: ffi::Imp,
}

/// A method from a typed IMP: the encoding comes from the fn's own types.
pub fn method<F: MethodImp>(sel: &'static CStr, f: F) -> Method {
    Method { sel, types: F::encoding(), imp: f.imp() }
}

/// Defines a class at run time. Dropping it unregistered disposes it.
pub struct ClassBuilder {
    cls: NonNull<Class>,
    name: &'static CStr,
}

impl ClassBuilder {
    pub fn new(name: &'static CStr, superclass: ClassRef) -> Result<ClassBuilder, Error> {
        // SAFETY: the superclass is registered; `name` is NUL-terminated.
        let cls = unsafe { ffi::objc_allocateClassPair(superclass.as_ptr(), name.as_ptr(), 0) };
        NonNull::new(cls).map(|cls| ClassBuilder { cls, name }).ok_or(Error::ClassExists(name))
    }

    /// # Safety
    /// Every caller that sends `method.sel` to an instance uses the C
    /// signature `method.types` describes, which `method.imp` has and which
    /// matches the declaration when it overrides an inherited method or
    /// implements a protocol method.
    pub unsafe fn add_method(&mut self, method: &Method) -> Result<(), Error> {
        let types = CString::new(method.types.as_str()).map_err(|_| Error::Encoding)?;
        // SAFETY: the class is allocated and not yet registered; the
        // runtime copies `types`.
        let added = unsafe {
            ffi::class_addMethod(self.cls.as_ptr(), Sel::register(method.sel).0, method.imp, types.as_ptr())
        };
        if bool_of(added) { Ok(()) } else { Err(Error::AddMethod(method.sel)) }
    }

    pub fn add_ivar<T: Encode>(&mut self, name: &'static CStr) -> Result<(), Error> {
        let types = CString::new(T::ENCODING).map_err(|_| Error::Encoding)?;
        let log2_align = std::mem::align_of::<T>().trailing_zeros() as u8;
        // SAFETY: the class is allocated and not yet registered.
        let added = unsafe {
            ffi::class_addIvar(
                self.cls.as_ptr(),
                name.as_ptr(),
                std::mem::size_of::<T>(),
                log2_align,
                types.as_ptr(),
            )
        };
        if bool_of(added) { Ok(()) } else { Err(Error::AddIvar(name)) }
    }

    pub fn add_protocol(&mut self, name: &'static CStr) -> Result<(), Error> {
        // SAFETY: `name` is NUL-terminated.
        let proto = unsafe { ffi::objc_getProtocol(name.as_ptr()) };
        if proto.is_null() {
            return Err(Error::MissingProtocol(name));
        }
        // SAFETY: the class is allocated; the protocol is registered.
        let added = unsafe { ffi::class_addProtocol(self.cls.as_ptr(), proto) };
        if bool_of(added) { Ok(()) } else { Err(Error::AddProtocol(name)) }
    }

    pub fn register(self) -> ClassRef {
        let cls = self.cls;
        std::mem::forget(self);
        // SAFETY: allocated by `new` and registered exactly once.
        unsafe { ffi::objc_registerClassPair(cls.as_ptr()) };
        ClassRef(cls)
    }

    pub fn name(&self) -> &'static CStr {
        self.name
    }
}

impl Drop for ClassBuilder {
    fn drop(&mut self) {
        // SAFETY: never registered and no instances exist.
        unsafe { ffi::objc_disposeClassPair(self.cls.as_ptr()) }
    }
}

/// The byte offset of an instance variable, looked up once per class.
pub fn ivar_offset(cls: ClassRef, name: &'static CStr) -> Result<isize, Error> {
    // SAFETY: the class is registered; `name` is NUL-terminated.
    let ivar = unsafe { ffi::class_getInstanceVariable(cls.as_ptr(), name.as_ptr()) };
    if ivar.is_null() {
        return Err(Error::MissingIvar(name));
    }
    // SAFETY: `ivar` belongs to a registered class.
    Ok(unsafe { ffi::ivar_getOffset(ivar) })
}

/// The type encoding the method `cls` (or a superclass) has for `sel`.
pub fn inherited_method_types(cls: ClassRef, sel: &'static CStr) -> Option<String> {
    // SAFETY: the class is registered; `sel` is NUL-terminated.
    let method = unsafe { ffi::class_getInstanceMethod(cls.as_ptr(), Sel::register(sel).0) };
    if method.is_null() {
        return None;
    }
    // SAFETY: a method's encoding is a NUL-terminated string owned by the
    // runtime for the class's lifetime.
    let types = unsafe { ffi::method_getTypeEncoding(method) };
    if types.is_null() {
        return None;
    }
    // SAFETY: as above.
    Some(unsafe { CStr::from_ptr(types) }.to_string_lossy().into_owned())
}

/// The type encoding a protocol declares for an instance method, if the
/// runtime knows it.
pub fn protocol_method_types(protocol: &'static CStr, sel: &'static CStr, required: bool) -> Option<String> {
    // SAFETY: `protocol` is NUL-terminated.
    let proto = unsafe { ffi::objc_getProtocol(protocol.as_ptr()) };
    if proto.is_null() {
        return None;
    }
    // SAFETY: the protocol is registered.
    let desc = unsafe {
        ffi::protocol_getMethodDescription(proto, Sel::register(sel).0, to_bool(required), ffi::YES)
    };
    if desc.types.is_null() {
        return None;
    }
    // SAFETY: a non-NULL `types` is a NUL-terminated string owned by the
    // protocol, which is never freed.
    Some(unsafe { CStr::from_ptr(desc.types) }.to_string_lossy().into_owned())
}

/// Drops the frame offsets of a method type encoding ("v24@0:8@16" → "v@:@").
pub fn strip_offsets(types: &str) -> String {
    types.chars().filter(|c| !c.is_ascii_digit()).collect()
}

pub fn bool_of(b: BOOL) -> bool {
    b != ffi::NO
}

pub fn to_bool(b: bool) -> BOOL {
    if b { ffi::YES } else { ffi::NO }
}

pub fn nil() -> *mut Object {
    null_mut()
}
