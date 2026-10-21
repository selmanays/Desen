//! The macOS shell (spec 09): a window whose view shows the frames of one
//! engine instance and turns AppKit's events into the message stream.
//!
//! - [`runtime`]: everything that needs no platform, shared with the other
//!   native shells (`desen-shell-native`): the tick planner, the
//!   environment and its changes, the data folder, the load policy and the
//!   [`runtime::session::Session`] that ties them to the shared host.
//! - [`args`]: the command line.
//! - [`cursors`]: the cursors AppKit shows and what the shell shows for a
//!   `cursor` request.
//! - [`events`]: AppKit's pointer and scroll fields as the core's inputs.
//! - [`keys`]: AppKit's key fields as the core's `key` inputs.
//! - [`text_input`]: the text-input session as AppKit's input system sees
//!   it, and what its calls send (shared with the iOS shell).
//! - [`frame_bytes`], [`present`]: a frame as an image's bytes, and which
//!   buffer shows a frame and what it copies (shared with the iOS shell,
//!   `desen-shell-apple`).
//! - [`files`]: files given to the app, with the references the shell keeps
//!   (shared with the other native shells).
//! - `platform` (macOS only): the AppKit bridge, the window and the app,
//!   over the shared Apple layer (`desen_shell_apple::platform`).
//!
//! `unsafe` is denied here and forbidden in every module outside the
//! platform bridge; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod args;
pub mod cursors;
pub mod events;
pub use desen_shell_apple::{frame_bytes, present, text_input};
pub use desen_shell_native::files;
pub mod keys;
pub mod runtime;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub mod platform;
