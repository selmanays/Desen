//! What the macOS and iOS shells share below their UI frameworks: the
//! Objective-C runtime, Foundation, Core Graphics, IOSurface and Quartz
//! Core, frames shown through reused IOSurfaces and HTTP through
//! `NSURLSession`. The shared native semantics projection uses the target
//! AppKit/UIKit SDK; window/input integration stays in its shell crate.
//!
//! - [`present`]: which buffer shows a frame and what it copies.
//! - [`frame_bytes`]: a frame as an image's bytes.
//! - [`text_input`]: the text-input session as AppKit's and UIKit's text
//!   input clients see it.
//! - `platform` (Apple targets): the frameworks.
//!
//! `unsafe` is denied here and forbidden in every module outside
//! `platform`; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod frame_bytes;
pub mod present;
pub mod text_input;

#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
pub mod platform;
