//! What every shell does the same way (spec 09 §3–§5): it drives the core
//! with the message stream, renders each Frame into a premultiplied pixel
//! buffer and turns the core's requests into what a platform acts on.
//!
//! - [`host`]: one engine instance behind a window, driven through
//!   [`host::Core`] and rendered through [`raster::Raster`].
//! - [`pixels`]: pixel buffers and damage in whole pixels.
//! - [`raster`]: the renderer boundary and the CPU renderer behind it.
//! - [`update`]: which release an installed app runs (09 §7.4).
//!
//! Platform code lives in the shell crates (`desen-shell-web`,
//! `desen-shell-macos`); this crate has none and no `unsafe`.

#![forbid(unsafe_code)]

pub mod host;
pub mod media_admission;
pub mod pixels;
pub mod raster;
pub mod update;
