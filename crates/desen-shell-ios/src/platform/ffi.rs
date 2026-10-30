//! UIKit's raw declarations, with the game controller framework's for an
//! attached keyboard or mouse. Everything else of the foreign surface is
//! the shared Apple layer's (`desen_shell_apple::platform::ffi`),
//! re-exported here; no other file declares `extern` items.

#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case)]

use std::ffi::{c_char, c_int};

pub use desen_shell_apple::platform::ffi::*;

// libSystem (crt_externs.h): the process's own arguments.
unsafe extern "C" {
    pub safe fn _NSGetArgc() -> *mut c_int;
    pub safe fn _NSGetArgv() -> *mut *mut *mut c_char;
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    /// Never returns: the app ends with its process.
    pub fn UIApplicationMain(
        argc: c_int,
        argv: *mut *mut c_char,
        principal: *mut Object,
        delegate: *mut Object,
    ) -> c_int;
    pub safe fn UIAccessibilityIsReduceMotionEnabled() -> BOOL;
    pub safe fn UIAccessibilityIsReduceTransparencyEnabled() -> BOOL;
    pub static UIAccessibilityReduceMotionStatusDidChangeNotification: *mut Object;
    pub static UIAccessibilityReduceTransparencyStatusDidChangeNotification: *mut Object;
    pub static UIContentSizeCategoryDidChangeNotification: *mut Object;
    pub static UIKeyboardWillChangeFrameNotification: *mut Object;
    pub static UIKeyboardFrameEndUserInfoKey: *mut Object;
    pub static UITextContentTypeName: *mut Object;
    pub static UITextContentTypeGivenName: *mut Object;
    pub static UITextContentTypeFamilyName: *mut Object;
    pub static UITextContentTypeEmailAddress: *mut Object;
    pub static UITextContentTypeUsername: *mut Object;
    pub static UITextContentTypePassword: *mut Object;
    pub static UITextContentTypeNewPassword: *mut Object;
    pub static UITextContentTypeOneTimeCode: *mut Object;
    pub static UITextContentTypeTelephoneNumber: *mut Object;
    pub static UITextContentTypeOrganizationName: *mut Object;
    pub static UITextContentTypeFullStreetAddress: *mut Object;
    pub static UITextContentTypePostalCode: *mut Object;
    pub static UITextContentTypeAddressCity: *mut Object;
    pub static UITextContentTypeCountryName: *mut Object;
    pub static UITextContentTypeURL: *mut Object;
    /// iOS 17.
    pub static UITextContentTypeBirthdate: *mut Object;
}

// `GCKeyboard` and `GCMouse` (iOS 14): whether a keyboard or a pointer is
// attached.
#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {
    pub static GCKeyCodeLeftControl: isize;
    pub static GCKeyCodeRightControl: isize;
    pub static GCKeyCodeLeftShift: isize;
    pub static GCKeyCodeRightShift: isize;
    pub static GCKeyCodeLeftAlt: isize;
    pub static GCKeyCodeRightAlt: isize;
    pub static GCKeyCodeLeftGUI: isize;
    pub static GCKeyCodeRightGUI: isize;
    pub static GCKeyboardDidConnectNotification: *mut Object;
    pub static GCKeyboardDidDisconnectNotification: *mut Object;
    pub static GCMouseDidConnectNotification: *mut Object;
    pub static GCMouseDidDisconnectNotification: *mut Object;
}

// Native MIME→UTType identifiers for actual platform file representations.
#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}
