//! Self-written foundations with no Desen semantics.
//!
//! Everything here is deterministic and platform independent: the engine
//! version pins these algorithms (spec 07 §14.7), so no module calls the
//! platform's libm or C library.

pub mod archive;
pub mod json;
pub mod math;
pub mod number;
pub mod rng;
pub mod sha256;
