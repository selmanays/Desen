//! Everything that touches the Objective-C runtime and the frameworks.
//! `unsafe` lives only here; every block states why it is sound.
//!
//! - [`ffi`]: the raw foreign declarations, the whole foreign surface.
//! - [`objc`]: typed message sends, owned references, run-time classes.
//! - [`foundation`]: strings, arrays, bundles, run loops and timers.

pub mod ffi;
pub mod foundation;
pub mod objc;

#[cfg(test)]
mod tests;
