//! Expression semantics (spec 05 §6–§15): evaluation, operators, `match`,
//! casts and the function library.

pub mod env;

pub use env::{Env, EvalError, EvalResult, Locals};
