//! Boundary types between the Desen core, renderers and shells.
//!
//! This crate holds data only. It is the whole vocabulary that crosses the
//! engine boundary (spec 09): the `Frame` a renderer paints, the messages a
//! shell sends to the core and the outputs the core returns. Nothing here
//! knows the Desen language: no names, paths, expressions or documents.

#![forbid(unsafe_code)]

pub mod frame;
pub mod message;
pub mod output;
pub mod text_input;

pub use frame::*;
pub use message::*;
pub use output::*;
pub use text_input::*;

mod media;
pub use media::{MediaKind, MediaOpen, MediaSettings, MediaSource};
