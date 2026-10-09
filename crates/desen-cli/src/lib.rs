//! Pure file operations shared with the npm CLI's WebAssembly host.

#![deny(unsafe_code)]

pub mod files;
#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod platform;
