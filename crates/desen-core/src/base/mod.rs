//! Self-written foundations with no Desen semantics.
//!
//! Everything here is deterministic and platform independent: the engine
//! version pins these algorithms (spec 07 §14.7). Only exact or correctly
//! rounded IEEE-754 operations come from the platform; transcendental math
//! and number text are written here.

#[cfg(test)]
pub(crate) mod allocated;
pub mod archive;
pub mod base64;
pub(crate) mod bytes;
pub mod hash;
pub mod json;
pub mod math;
pub mod number;
pub mod rng;
pub mod sha256;
