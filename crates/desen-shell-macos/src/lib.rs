//! The macOS shell (spec 09): a window whose view shows the frames of one
//! engine instance and turns AppKit's events into the message stream.
//!
//! - [`runtime`]: everything that needs no platform: the tick planner, the
//!   environment and its changes, the data folder, the load policy and the
//!   [`runtime::session::Session`] that ties them to the shared host.
//!
//! `unsafe` is denied here and forbidden in every module outside the
//! platform bridge; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod runtime;
