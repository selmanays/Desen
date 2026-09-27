//! Constant evaluation for the checker (spec 05 §5.9 item 2): a constant
//! call is evaluated once at check time, without a running package.

use std::rc::Rc;

use super::env::{Env, EvalError, EvalResult, Locals};
use super::evaluate;
use crate::types::TypeEnv;
use crate::value::Value;

/// EVALUATION_STEPS (07 §16): the budget of one evaluation.
pub const EVALUATION_STEPS: u64 = 10_000_000;

/// An environment with no package: only literals, constant calls and
/// lambdas over their parameters can be evaluated in it.
struct ConstantEnv<'t> {
    types: &'t dyn TypeEnv,
    steps: u64,
}

fn not_constant(what: &str) -> EvalError {
    EvalError::new(
        "D2605",
        format!("{what} is not a constant, so the call cannot be evaluated at check time."),
    )
}

impl Env for ConstantEnv<'_> {
    fn var(&mut self, name: &str) -> EvalResult<Value> {
        Err(not_constant(&format!("`${name}`")))
    }

    fn self_thing(&mut self) -> EvalResult<Value> {
        Err(not_constant("`self`"))
    }

    fn parent_thing(&mut self) -> EvalResult<Value> {
        Err(not_constant("`parent`"))
    }

    fn event(&mut self) -> EvalResult<Value> {
        Err(not_constant("`event`"))
    }

    fn event_call(&mut self, field: &str, _args: &[Value]) -> EvalResult<Value> {
        Err(not_constant(&format!("`event.{field}(…)`")))
    }

    fn thing_named(&mut self, name: &str, _keys: &[Value]) -> EvalResult<Value> {
        Err(not_constant(&format!("`@{name}`")))
    }

    fn thing_by_id(&mut self, _id: &Value) -> EvalResult<Value> {
        Err(not_constant("`@{…}`"))
    }

    fn variable(&mut self, collection: &str, entry: &str) -> EvalResult<Value> {
        Err(not_constant(&format!("`var({collection}.{entry})`")))
    }

    fn capability(&mut self, _thing: &Value, segments: &[Rc<str>]) -> EvalResult<(Value, usize)> {
        Err(not_constant(&format!("The read `{}`", segments.join("."))))
    }

    fn readout_call(&mut self, _thing: &Value, path: &str, _args: &[Value]) -> EvalResult<Value> {
        Err(not_constant(&format!("The readout `{path}`")))
    }

    fn state_of(&mut self, _thing: &Value, name: &str) -> EvalResult<Value> {
        Err(not_constant(&format!("`.${name}`")))
    }

    fn thing_parent(&mut self, _thing: &Value) -> EvalResult<Value> {
        Err(not_constant("`.parent`"))
    }

    fn types(&self) -> &dyn TypeEnv {
        self.types
    }

    fn now(&mut self) -> EvalResult<f64> {
        Err(not_constant("`now`"))
    }

    fn uid(&mut self) -> EvalResult<Value> {
        Err(not_constant("`uid`"))
    }

    fn check_value(&mut self, _key: &str, _source: &str) -> EvalResult<Value> {
        Err(not_constant("`check-value`"))
    }

    fn step(&mut self, cost: u64) -> EvalResult<()> {
        self.steps = self.steps.saturating_add(cost);
        if self.steps > EVALUATION_STEPS {
            Err(EvalError::new("R7201", "The evaluation ran out of its step budget."))
        } else {
            Ok(())
        }
    }
}

/// Evaluates a constant (05 §5.9) — a literal, a list or record of
/// constants, or a constant call — with named types from `types`. Anything
/// that needs a running package fails with D2605; a call that fails
/// reports its R code, which the checker turns into D2605.
pub fn evaluate_constant(value: &Value, types: &dyn TypeEnv) -> EvalResult<Value> {
    evaluate(value, &mut Locals::new(), &mut ConstantEnv { types, steps: 0 })
}
