//! Raw declarations every Apple platform has: libobjc, libSystem,
//! Foundation, Core Foundation, Security, Core Graphics, IOSurface and Quartz Core.
//! No other file of this crate declares `extern` items. The shared SDK
//! semantics translation unit links the target AppKit/UIKit framework; each
//! shell still owns its window and input declarations.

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

/// `SEL`.
pub type RawSel = *const c_void;

/// A method implementation as `class_addMethod` takes it. Our IMPs are
/// `extern "C"`: an unwind reaching one aborts the process.
pub type Imp = unsafe extern "C" fn();

/// `objc_msgSend` and friends, cast to a concrete signature per call.
/// "C-unwind" because an Objective-C exception may unwind out of them.
pub type MsgSendFn = unsafe extern "C-unwind" fn();

/// `BOOL`: C `bool` on arm64 and on every iOS target, `signed char` on
/// x86_64 macOS (`OBJC_BOOL_IS_BOOL`, SDK objc.h).
#[cfg(any(target_arch = "aarch64", not(target_os = "macos")))]
pub type BOOL = bool;
#[cfg(not(any(target_arch = "aarch64", not(target_os = "macos"))))]
pub type BOOL = i8;

#[cfg(any(target_arch = "aarch64", not(target_os = "macos")))]
pub const YES: BOOL = true;
#[cfg(not(any(target_arch = "aarch64", not(target_os = "macos"))))]
pub const YES: BOOL = 1;
#[cfg(any(target_arch = "aarch64", not(target_os = "macos")))]
pub const NO: BOOL = false;
#[cfg(not(any(target_arch = "aarch64", not(target_os = "macos"))))]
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

// The owner-built Objective-C translation unit references the real SDK
// protocols. The returned objects have loaded-image lifetime; no retain occurs.
unsafe extern "C" {
    pub fn _Block_copy(block: *const c_void) -> *mut c_void;
    pub fn _Block_release(block: *const c_void);
    pub fn desen_url_session_data_protocol() -> *const Protocol;
    pub fn desen_url_session_download_protocol() -> *const Protocol;
    pub fn desen_url_session_websocket_protocol() -> *const Protocol;
    pub fn desen_cookie_storage_new(
        backing: *mut Object,
        context: *mut c_void,
        changed: unsafe extern "C" fn(*mut c_void),
        release: unsafe extern "C" fn(*mut c_void),
    ) -> *mut Object;
    pub fn desen_cookie_snapshot(storage: *mut Object) -> *mut Object;
    pub fn desen_cookie_restore(storage: *mut Object, bytes: *const u8, length: usize) -> c_int;
}

#[link(name = "objc")]
unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> *const Class;
    #[cfg(test)]
    pub fn objc_getMetaClass(name: *const c_char) -> *mut Class;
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
    /// The class of a block on the stack (libclosure): only its address
    /// is used.
    pub static _NSConcreteStackBlock: [*const c_void; 32];
    pub safe fn pthread_main_np() -> c_int;
    /// Fills `length` ≤ 256 bytes from the kernel's random source.
    pub fn getentropy(buffer: *mut c_void, length: usize) -> c_int;
}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    pub static NSRunLoopCommonModes: *mut Object;
    pub static NSCurrentLocaleDidChangeNotification: *mut Object;
    pub static NSSystemTimeZoneDidChangeNotification: *mut Object;
}

// `UTType` (macOS 11, iOS 14), for the MIME types of given files.
#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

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
    pub static kCFBooleanTrue: CFTypeRef;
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
    pub fn CFDataGetTypeID() -> usize;
    pub fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: isize) -> CFTypeRef;
    pub fn CFDataGetLength(data: CFTypeRef) -> isize;
    pub fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    pub fn CFStreamCreateBoundPair(
        allocator: CFTypeRef,
        input: *mut *mut c_void,
        output: *mut *mut c_void,
        buffer: isize,
    );
    pub fn CFWriteStreamOpen(stream: *mut c_void) -> u8;
    pub fn CFWriteStreamWrite(stream: *mut c_void, bytes: *const u8, length: isize) -> isize;
    pub fn CFWriteStreamClose(stream: *mut c_void);
    pub fn CFReadStreamClose(stream: *mut c_void);
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    pub static kSecClass: CFTypeRef;
    pub static kSecClassGenericPassword: CFTypeRef;
    pub static kSecAttrService: CFTypeRef;
    pub static kSecAttrAccount: CFTypeRef;
    pub static kSecValueData: CFTypeRef;
    pub static kSecReturnData: CFTypeRef;
    pub static kSecMatchLimit: CFTypeRef;
    pub static kSecMatchLimitOne: CFTypeRef;
    pub static kSecUseAuthenticationUI: CFTypeRef;
    pub static kSecUseAuthenticationUIFail: CFTypeRef;
    pub static kSecAttrAccessible: CFTypeRef;
    pub static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: CFTypeRef;
    pub fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> i32;
    pub fn SecItemUpdate(query: CFTypeRef, attributes: CFTypeRef) -> i32;
    pub fn SecItemAdd(attributes: CFTypeRef, result: *mut CFTypeRef) -> i32;
    pub fn SecItemDelete(query: CFTypeRef) -> i32;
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

// Native media C APIs. The Objective-C player/loader ownership is in media/.
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    pub static AVPlayerItemDidPlayToEndTimeNotification: *mut Object;
    pub static AVURLAssetReferenceRestrictionsKey: *mut Object;
    pub static AVURLAssetHTTPCookiesKey: *mut Object;
    pub static AVURLAssetPreferPreciseDurationAndTimingKey: *mut Object;
    pub static AVPlayerItemFailedToPlayToEndTimeNotification: *mut Object;
    pub fn desen_asset_resource_loader_protocol() -> *const Protocol;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn CMTimeMakeWithSeconds(seconds: f64, preferred_timescale: i32)
    -> super::media::time::CMTime;
    pub(crate) fn CMTimeGetSeconds(time: super::media::time::CMTime) -> f64;
    pub(crate) fn CMTimeCompare(left: super::media::time::CMTime, right: super::media::time::CMTime) -> i32;
    pub(crate) static kCMTimeZero: super::media::time::CMTime;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub static kCVPixelBufferPixelFormatTypeKey: CFTypeRef;
    pub static kCVImageBufferAlphaChannelModeKey: CFTypeRef;
    pub static kCVImageBufferAlphaChannelMode_StraightAlpha: CFTypeRef;
    pub static kCVImageBufferAlphaChannelMode_PremultipliedAlpha: CFTypeRef;
    pub fn CVBufferRelease(buffer: *mut c_void);
    pub fn CVBufferGetAttachment(buffer: *mut c_void, key: CFTypeRef, mode: *mut u32) -> CFTypeRef;
    pub fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    pub fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    pub fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
    pub fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    pub fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
    pub fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
    pub fn CVPixelBufferGetDataSize(buffer: *mut c_void) -> usize;
    pub fn CVPixelBufferGetPixelFormatType(buffer: *mut c_void) -> u32;
}
unsafe extern "C" {
    pub fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    pub fn dispatch_release(object: *mut c_void);
}

// SDK-backed semantic element translation unit; ids are real Foundation
// strings so interior NUL custom names/labels remain lossless.
unsafe extern "C" {
    pub fn DAXCreate(
        view: *mut Object,
        context: *mut c_void,
        dispatch: unsafe extern "C" fn(*mut c_void, u64, *mut Object, *mut Object, *mut Object) -> BOOL,
    ) -> *mut c_void;
    pub fn DAXUpsert(owner: *mut c_void, id: *mut Object, token: u64, snapshot: *mut Object);
    pub fn DAXRemove(owner: *mut c_void, id: *mut Object);
    pub fn DAXRoots(owner: *mut c_void) -> *mut Object;
    pub fn DAXFocused(owner: *mut c_void) -> *mut Object;
    pub fn DAXSetRootsAndFocus(owner: *mut c_void, roots: *mut Object, focus: *mut Object);
    pub fn DAXSetInputTarget(owner: *mut c_void, target: *mut Object);
    pub fn DAXSetDensity(owner: *mut c_void, density: f64);
    pub fn DAXNotify(owner: *mut c_void, changed: BOOL, focus_changed: BOOL);
    pub fn DAXClose(owner: *mut c_void);
    pub fn DAXRelease(owner: *mut c_void);
    pub fn DAXAnnounce(owner: *mut c_void, text: *mut Object, assertive: BOOL);
}
