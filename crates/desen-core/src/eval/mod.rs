//! Expression semantics (spec 05 §6–§15): evaluation, operators, `match`,
//! casts and the function library.
//!
//! The runtime drives evaluation through [`evaluate`], [`truthy_test`] and
//! [`select_match_arm`], supplying an [`Env`] for one evaluation site and
//! the [`Locals`] its enclosing lambdas, `let`s and action `each` aliases
//! bind. Boundary conversion is [`convert`]; lvalue writes resolve their
//! target with [`select::lvalue`] and apply it with [`select::update`], so
//! reads and writes agree. The checker evaluates constant calls (05 §5.9
//! item 2) with [`evaluate`] too, in an [`Env`] of its own that reads no
//! names. [`ops`] holds the operators the runtime's `increment`, `toggle`
//! and `remove` reuse. What a meaning takes from the checker's static types
//! comes through [`Env::statics`] ([`statics`]).
//!
//! Errors carry registry codes. Runtime failures are R codes (R7002, R7004–
//! R7008, R7201 from `Env::step`). A statically invalid construct that still
//! reaches the evaluator fails with the D code the checker reports for it
//! (an action as a value D2707, a hole D6203, an unknown function D2602, …),
//! so the runtime never has to invent a meaning for it. In the same way a
//! construct this engine build does not implement fails with the R7403 that
//! rejects its package at load ([`EvalError::not_implemented`],
//! [`unimplemented_call`]).

mod cast;
pub mod env;
mod expr;
mod library;
pub mod limits;
pub mod node_map;
pub mod ops;
pub mod package_map;
pub mod select;
pub mod statics;
mod text;

#[cfg(test)]
mod tests;

pub use cast::{convert, fits, source_record, type_test, zero};
pub use env::{Env, EvalError, EvalResult, Locals};
/// What the binding adapter's typed JSON shares with the library (04 §10).
pub(crate) use library::{
    data_result_kinds, function_text_domain, hex_color, is_symbol, iso_text, owner_dependent_function,
    parse_iso, unimplemented_function,
};
pub use library::{diagnostic_value, unimplemented_call};
pub use statics::{CallStatics, NodeStatics, Statics};
pub use text::{color_text, positional, text_of};

use crate::syntax::node::Node;
use crate::value::Value;
use expr::Eval;

/// Evaluates a document value as an expression: a plain value is itself,
/// an `expr` node is computed (05 §13). Actions are the runtime's; an
/// action node here fails with D2707.
pub fn evaluate(value: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<Value> {
    Eval::new(locals, env).value(value)
}

/// Evaluates a test position (05 §8.4): `true` for the boolean `true` or
/// for an optional that holds a value, `false` for `false` and `none`. A
/// test whose static type is `any` (`NodeStatics::any_test`) casts its
/// value to boolean instead, and a failed cast is R7006 (05 §12 item 2).
pub fn truthy_test(value: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<bool> {
    Eval::new(locals, env).test(value)
}

/// For a `match` node: evaluates the subject (or tuple) once, then the
/// patterns or guards top to bottom, and returns the first arm that
/// accepts, or `None` when none does (05 §10). The arms' values are not
/// evaluated, so action matches use this as well.
pub fn select_match_arm(node: &Node, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<Option<usize>> {
    match node {
        Node::Match { subject, arms } => {
            env.step(1)?;
            Eval::new(locals, env).match_arm(subject, arms)
        }
        other => Err(EvalError::new("D6204", format!("A `{}` node is not a `match`.", other.op()))),
    }
}

pub(crate) use cast::sample_fields;

pub(crate) use library::input_format_witnesses;
