//! Everything that touches the Objective-C runtime and the frameworks.
//! `unsafe` lives only here; every block states why it is sound.
//!
//! - [`ffi`]: the raw foreign declarations, the whole foreign surface.
//! - [`objc`]: typed message sends, owned references, run-time classes.
//! - [`foundation`]: strings, arrays, bundles, run loops and timers.
//! - [`appkit`]: the application, menus, the window, events, settings.
//! - [`quartz`]: the hosted layer, frame images, read-backs.
//! - [`view`]: `DesenView`, which owns the session and shows its frames.

pub mod appkit;
pub mod ffi;
pub mod foundation;
pub mod objc;
pub mod quartz;
pub mod view;

#[cfg(test)]
mod tests;
