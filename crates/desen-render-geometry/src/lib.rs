//! Pure Frame geometry preparation; no renderer, language or platform calls.
#![forbid(unsafe_code)]
pub mod boolean;
pub mod border;
pub(crate) mod conic;
pub mod geom;
pub mod paint;
pub mod path;
pub mod raster;
pub mod stroke;

/// Deterministic finite-support Gaussian weights shared by native renderers.
pub mod gaussian;
