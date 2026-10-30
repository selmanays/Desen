//! AppKit's raw declarations, with Carbon's secure input and the Core
//! Graphics events only macOS has. Everything else of the foreign surface
//! is the shared Apple layer's (`desen_shell_apple::platform::ffi`),
//! re-exported here; no other file declares `extern` items.

#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case)]

pub use desen_shell_apple::platform::ffi::*;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    /// Installed SDK metadata from the owner-built Objective-C bridge.
    pub fn desen_file_promise_provider_protocol() -> *const Protocol;
    pub static NSAppearanceNameAqua: *mut Object;
    pub static NSAppearanceNameDarkAqua: *mut Object;
    pub static NSPasteboardTypeString: *mut Object;
    pub static NSPasteboardTypeFileURL: *mut Object;
    pub static NSApplicationDidBecomeActiveNotification: *mut Object;
    pub static NSApplicationWillTerminateNotification: *mut Object;
    pub static NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification: *mut Object;
    pub static NSPasteboardURLReadingFileURLsOnlyKey: *mut Object;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// Secure event input (HIToolbox): no other process sees the keys
    /// typed while it is on. Every enable needs one disable.
    pub fn EnableSecureEventInput() -> i32;
    pub fn DisableSecureEventInput() -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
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
