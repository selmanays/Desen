//! The macOS shell (spec 09): a window whose view shows the frames of one
//! engine instance and turns AppKit's events into the message stream.
//!
//! - [`runtime`]: everything that needs no platform: the tick planner, the
//!   environment and its changes, the data folder, the load policy and the
//!   [`runtime::session::Session`] that ties them to the shared host.
//! - [`args`]: the command line.
//! - [`cursors`]: the cursors AppKit shows and what the shell shows for a
//!   `cursor` request.
//! - [`events`]: AppKit's pointer and scroll fields as the core's inputs.
//! - [`keys`]: AppKit's key fields as the core's `key` inputs.
//! - [`text_input`]: the text-input session as AppKit's input system sees
//!   it, and what its calls send.
//! - [`frame_bytes`]: a frame as an image's bytes.
//! - [`present`]: which buffer shows a frame and what it copies.
//! - [`files`]: files given to the app, with the references the shell keeps.
//! - `platform` (macOS only): the AppKit bridge, the window and the app.
//!
//! `unsafe` is denied here and forbidden in every module outside the
//! platform bridge; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod args;
pub mod cursors;
pub mod events;
pub mod file_save;
pub mod files;
pub mod frame_bytes;
pub mod keys;
pub mod present;
pub mod runtime;
pub mod text_input;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub mod platform;
