//! Expression semantics (spec 05 §6–§15): evaluation, operators, `match`,
//! casts and the function library.
//!
//! The runtime drives evaluation through [`evaluate`], [`truthy_test`] and
//! [`select_match_arm`], supplying an [`Env`] for one evaluation site and
//! the [`Locals`] its enclosing lambdas, `let`s and action `each` aliases
//! bind. Boundary conversion is [`convert`]; lvalue writes resolve their
//! target with [`select::lvalue`] and apply it with [`select::update`], so
//! reads and writes agree. The checker evaluates constant calls with
//! [`evaluate_constant`]. [`ops`] holds the operators the runtime's
//! `increment`, `toggle` and `remove` reuse.
//!
//! Errors carry registry codes. Runtime failures are R codes (R7002, R7004–
//! R7008, R7201 from `Env::step`). A statically invalid construct that still
//! reaches the evaluator fails with the D code the checker reports for it
//! (an action as a value D2707, a hole D6203, an unknown function D2602, …),
//! so the runtime never has to invent a meaning for it.

mod cast;
mod constant;
pub mod env;
mod expr;
mod library;
pub mod limits;
pub mod node_map;
pub mod ops;
pub mod select;
mod text;

#[cfg(test)]
mod tests;

pub use cast::{convert, fits, type_test, zero};
pub use constant::{EVALUATION_STEPS, evaluate_constant};
pub use env::{Env, EvalError, EvalResult, Locals};
pub use library::diagnostic_value;
pub use text::{positional, text_of};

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
/// for an optional that holds a value, `false` for `false` and `none`.
///
/// An `any` value that is not a boolean counts as present: the evaluator
/// sees values, not static types, so it cannot tell a presence test from a
/// failed boolean cast.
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
