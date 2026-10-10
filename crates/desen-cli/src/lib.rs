//! Shared CLI operations and native distribution capabilities.

#![deny(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
pub mod distribution;
pub mod files;
#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod platform;
