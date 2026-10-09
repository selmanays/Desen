//! Raw declarations: libobjc, libSystem and the frameworks. No other file
//! declares `extern` items, so this is the whole foreign surface.

#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case)]

use std::ffi::{c_char, c_int, c_void};
use std::marker::{PhantomData, PhantomPinned};

macro_rules! opaque {
    ($($name:ident),*) => {$(
        /// An opaque runtime type; only ever behind a pointer.
        #[repr(C)]
        pub struct $name {
            _data: [u8; 0],
            _marker: PhantomData<(*mut u8, PhantomPinned)>,
        }
    )*};
}

opaque!(Object, Class, Protocol, Ivar, Method);
opaque!(DirectoryStream);

/// Darwin's 64-bit inode `struct dirent` (SDK sys/dirent.h).
#[repr(C)]
pub struct DirectoryEntry {
    pub inode: u64,
    pub seek_offset: u64,
    pub record_length: u16,
    pub name_length: u16,
    pub kind: u8,
    pub name: [c_char; 1024],
}

// Darwin SDK sys/fcntl.h: all opens below are read-only and never create.
pub const O_NONBLOCK: c_int = 0x00000004;
pub const O_NOFOLLOW: c_int = 0x00000100;
pub const O_DIRECTORY: c_int = 0x00100000;
pub const O_CLOEXEC: c_int = 0x01000000;

/// `SEL`.
pub type RawSel = *const c_void;

/// A method implementation as `class_addMethod` takes it. Our IMPs are
/// `extern "C"`: an unwind reaching one aborts the process.
pub type Imp = unsafe extern "C" fn();

/// `objc_msgSend` and friends, cast to a concrete signature per call.
/// "C-unwind" because an Objective-C exception may unwind out of them.
pub type MsgSendFn = unsafe extern "C-unwind" fn();

/// `BOOL`: C `bool` on arm64, `signed char` on x86_64 (`OBJC_BOOL_IS_BOOL`).
#[cfg(target_arch = "aarch64")]
pub type BOOL = bool;
#[cfg(not(target_arch = "aarch64"))]
pub type BOOL = i8;

#[cfg(target_arch = "aarch64")]
pub const YES: BOOL = true;
#[cfg(not(target_arch = "aarch64"))]
pub const YES: BOOL = 1;
#[cfg(target_arch = "aarch64")]
pub const NO: BOOL = false;
#[cfg(not(target_arch = "aarch64"))]
pub const NO: BOOL = 0;

#[repr(C)]
pub struct objc_super {
    pub receiver: *mut Object,
    pub super_class: *const Class,
}

#[repr(C)]
pub struct objc_method_description {
    pub name: RawSel,
    pub types: *const c_char,
}

#[link(name = "objc")]
unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> *const Class;
    pub fn objc_getProtocol(name: *const c_char) -> *const Protocol;
    pub fn sel_registerName(name: *const c_char) -> RawSel;
    pub fn sel_getName(sel: RawSel) -> *const c_char;
    pub fn objc_allocateClassPair(superclass: *const Class, name: *const c_char, extra: usize) -> *mut Class;
    pub fn objc_registerClassPair(cls: *mut Class);
    pub fn objc_disposeClassPair(cls: *mut Class);
    pub fn class_addMethod(cls: *mut Class, name: RawSel, imp: Imp, types: *const c_char) -> BOOL;
    pub fn class_addIvar(
        cls: *mut Class,
        name: *const c_char,
        size: usize,
        log2_align: u8,
        types: *const c_char,
    ) -> BOOL;
    pub fn class_addProtocol(cls: *mut Class, protocol: *const Protocol) -> BOOL;
    pub fn class_conformsToProtocol(cls: *const Class, protocol: *const Protocol) -> BOOL;
    pub fn class_getInstanceVariable(cls: *const Class, name: *const c_char) -> *const Ivar;
    pub fn ivar_getOffset(ivar: *const Ivar) -> isize;
    pub fn class_getInstanceMethod(cls: *const Class, sel: RawSel) -> *const Method;
    pub fn method_getTypeEncoding(method: *const Method) -> *const c_char;
    pub fn protocol_getMethodDescription(
        protocol: *const Protocol,
        sel: RawSel,
        required: BOOL,
        instance: BOOL,
    ) -> objc_method_description;
    // The ARC entry points: stable ABI, faster than sending retain/release.
    pub fn objc_retain(obj: *mut Object) -> *mut Object;
    pub fn objc_release(obj: *mut Object);
    pub fn objc_autorelease(obj: *mut Object) -> *mut Object;
    pub safe fn objc_autoreleasePoolPush() -> *mut c_void;
    pub fn objc_autoreleasePoolPop(token: *mut c_void);
}

#[link(name = "objc")]
unsafe extern "C-unwind" {
    /// Declared without a signature: only the address is used.
    pub fn objc_msgSend();
    pub fn objc_msgSendSuper();
    #[cfg(target_arch = "x86_64")]
    pub fn objc_msgSend_stret();
    #[cfg(target_arch = "x86_64")]
    pub fn objc_msgSendSuper_stret();
}

// libSystem is always linked.
unsafe extern "C" {
    pub safe fn pthread_main_np() -> c_int;
    /// Fills `length` ≤ 256 bytes from the kernel's random source.
    pub fn getentropy(buffer: *mut c_void, length: usize) -> c_int;
    pub fn openat(directory: c_int, path: *const c_char, flags: c_int, ...) -> c_int;
    #[cfg_attr(target_arch = "x86_64", link_name = "fdopendir$INODE64")]
    pub fn fdopendir(fd: c_int) -> *mut DirectoryStream;
    #[cfg_attr(target_arch = "x86_64", link_name = "readdir$INODE64")]
    pub fn readdir(directory: *mut DirectoryStream) -> *mut DirectoryEntry;
    pub fn closedir(directory: *mut DirectoryStream) -> c_int;
    pub fn __error() -> *mut c_int;
}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    pub static NSRunLoopCommonModes: *mut Object;
    pub static NSCurrentLocaleDidChangeNotification: *mut Object;
    pub static NSSystemTimeZoneDidChangeNotification: *mut Object;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    pub static NSAppearanceNameAqua: *mut Object;
    pub static NSAppearanceNameDarkAqua: *mut Object;
    pub static NSPasteboardTypeString: *mut Object;
    pub static NSApplicationDidBecomeActiveNotification: *mut Object;
    pub static NSApplicationWillTerminateNotification: *mut Object;
    pub static NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification: *mut Object;
    pub static NSPasteboardURLReadingFileURLsOnlyKey: *mut Object;
}

// `UTType` (macOS 11), for the MIME types of pasted files.
#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// Secure event input (HIToolbox): no other process sees the keys
    /// typed while it is on. Every enable needs one disable.
    pub fn EnableSecureEventInput() -> i32;
    pub fn DisableSecureEventInput() -> i32;
}

/// `CFTypeRef` and friends: every Core Foundation and Core Graphics object.
pub type CFTypeRef = *const c_void;

/// `CFDictionaryKeyCallBacks` and `…ValueCallBacks`: only their address
/// is used.
#[repr(C)]
pub struct CFDictionaryCallBacks {
    _data: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFTypeDictionaryKeyCallBacks: CFDictionaryCallBacks;
    pub static kCFTypeDictionaryValueCallBacks: CFDictionaryCallBacks;
    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> usize;
    pub fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: isize,
        key_callbacks: *const CFDictionaryCallBacks,
        value_callbacks: *const CFDictionaryCallBacks,
    ) -> CFTypeRef;
    pub fn CFNumberCreate(allocator: CFTypeRef, the_type: isize, value: *const c_void) -> CFTypeRef;
    pub fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> u8;
    pub fn CFDataGetLength(data: CFTypeRef) -> isize;
    pub fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
}

pub type CGDataProviderReleaseDataCallback =
    unsafe extern "C" fn(info: *mut c_void, data: *const c_void, size: usize);

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub static kCGColorSpaceSRGB: CFTypeRef;
    pub fn CGColorSpaceCreateWithName(name: CFTypeRef) -> CFTypeRef;
    pub fn CGColorSpaceCopyName(space: CFTypeRef) -> CFTypeRef;
    pub fn CGColorSpaceCopyPropertyList(space: CFTypeRef) -> CFTypeRef;
    pub fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release: Option<CGDataProviderReleaseDataCallback>,
    ) -> CFTypeRef;
    pub fn CGDataProviderCopyData(provider: CFTypeRef) -> CFTypeRef;
    pub fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CFTypeRef,
        bitmap_info: u32,
        provider: CFTypeRef,
        decode: *const f64,
        should_interpolate: bool,
        intent: i32,
    ) -> CFTypeRef;
    pub fn CGImageGetWidth(image: CFTypeRef) -> usize;
    pub fn CGImageGetHeight(image: CFTypeRef) -> usize;
    pub fn CGImageGetBitsPerComponent(image: CFTypeRef) -> usize;
    pub fn CGImageGetBitsPerPixel(image: CFTypeRef) -> usize;
    pub fn CGImageGetBytesPerRow(image: CFTypeRef) -> usize;
    pub fn CGImageGetBitmapInfo(image: CFTypeRef) -> u32;
    pub fn CGImageGetColorSpace(image: CFTypeRef) -> CFTypeRef;
    pub fn CGImageGetDataProvider(image: CFTypeRef) -> CFTypeRef;
    pub fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CFTypeRef,
        bitmap_info: u32,
    ) -> CFTypeRef;
    pub fn CGContextScaleCTM(context: CFTypeRef, sx: f64, sy: f64);
    pub fn CGEventCreateScrollWheelEvent2(
        source: CFTypeRef,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> CFTypeRef;
    pub fn CGEventSetIntegerValueField(event: CFTypeRef, field: u32, value: i64);
    pub fn CGEventSetLocation(event: CFTypeRef, location: CGPoint);
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    pub static kIOSurfaceWidth: CFTypeRef;
    pub static kIOSurfaceHeight: CFTypeRef;
    pub static kIOSurfaceBytesPerElement: CFTypeRef;
    pub static kIOSurfacePixelFormat: CFTypeRef;
    pub static kIOSurfaceColorSpace: CFTypeRef;
    pub fn IOSurfaceCreate(properties: CFTypeRef) -> CFTypeRef;
    pub fn IOSurfaceGetTypeID() -> usize;
    /// Returns a `kern_return_t`, 0 on success.
    pub fn IOSurfaceLock(buffer: CFTypeRef, options: u32, seed: *mut u32) -> i32;
    pub fn IOSurfaceUnlock(buffer: CFTypeRef, options: u32, seed: *mut u32) -> i32;
    pub fn IOSurfaceGetBaseAddress(buffer: CFTypeRef) -> *mut c_void;
    pub fn IOSurfaceGetBytesPerRow(buffer: CFTypeRef) -> usize;
    pub fn IOSurfaceGetWidth(buffer: CFTypeRef) -> usize;
    pub fn IOSurfaceGetHeight(buffer: CFTypeRef) -> usize;
    pub fn IOSurfaceGetPixelFormat(buffer: CFTypeRef) -> u32;
    /// Returns a `Boolean`.
    pub fn IOSurfaceIsInUse(buffer: CFTypeRef) -> u8;
    pub fn IOSurfaceSetValue(buffer: CFTypeRef, key: CFTypeRef, value: CFTypeRef);
    pub fn IOSurfaceCopyValue(buffer: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    pub static kCAGravityTopLeft: *mut Object;
    pub static kCAGravityBottomLeft: *mut Object;
    pub static kCAFilterNearest: *mut Object;
}
