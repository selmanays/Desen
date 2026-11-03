//! The web shell: WebAssembly plus a small JavaScript glue (spec 09).
//!
//! - [`wire`]: the binary format between the page and the module.
//! - [`shell`]: one engine instance behind the page: it decodes messages,
//!   drives a [`shell::Core`], renders frames with a [`shell::Raster`] and
//!   encodes the outputs.
//! - [`update`]: the release check's shared decisions as JSON for the page.
//! - [`platform`]: the C ABI the page calls.
//!
//! `unsafe` is allowed only in the `platform` module, each block with a
//! `// SAFETY:` comment; every other module forbids it.

#![deny(unsafe_code)]

pub mod media_admission;
pub mod pixels;
pub mod raster;
pub mod shell;
pub mod update;
pub mod wire;

#[allow(unsafe_code)]
pub mod platform;
