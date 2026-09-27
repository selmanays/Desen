//! The runtime's calls into the evaluator (`crate::eval`), in one place.

use crate::eval::{self, Env, EvalResult, Locals};
use crate::syntax::node::Node;
use crate::types::{Type, TypeEnv, Zero};
use crate::value::Value;

pub(crate) use crate::eval::select::Step;

/// Evaluates a document value at a site.
pub(crate) fn value(value: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<Value> {
    eval::evaluate(value, locals, env)
}

/// A test position (05 §8.4): `true`, or an optional holding a value.
pub(crate) fn test(test: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<bool> {
    eval::truthy_test(test, locals, env)
}

/// The index of the first arm of a `match` node that accepts (05 §10).
pub(crate) fn match_arm(node: &Node, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<Option<usize>> {
    eval::select_match_arm(node, locals, env)
}

/// The boundary conversion and `any` cast (05 §3.8, §12).
pub(crate) fn convert(value: Value, ty: &Type, types: &dyn TypeEnv) -> EvalResult<Value> {
    eval::convert(value, ty, types)
}

/// Whether a value already is a value of the type.
pub(crate) fn fits(value: &Value, ty: &Type, types: &dyn TypeEnv) -> bool {
    eval::fits(value, ty, types)
}

/// A zero value as a value (05 §2.3).
pub(crate) fn zero(zero: &Zero) -> Value {
    eval::zero(zero)
}

/// Writes through `steps` below `root` and returns the new root (06 §2.4).
pub(crate) fn update(
    root: &Value,
    steps: &[Step],
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    eval::select::update(root, steps, f)
}

/// Reads through steps; a step that does not apply gives `none` (05 §9).
pub(crate) fn read_path(root: &Value, steps: &[Step]) -> Value {
    let mut value = root.clone();
    for step in steps {
        value = eval::select::read(&value, step);
    }
    value
}
