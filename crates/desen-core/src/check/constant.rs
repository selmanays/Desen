//! Constant calls (spec 05 §5.9 item 2): the checker evaluates a call whose
//! arguments are all constants once, with the engine's own evaluator and
//! the facts its walk recorded about the call's nodes (`eval::statics`), so
//! the call runs as it would at runtime. A call that fails is D2605; a `T?`
//! result that is present has type `T`.
//!
//! A constant that uses what this engine build does not carry, a function
//! `eval::unimplemented_call` names or a dependency's name, is not
//! evaluated: the build could not tell whether it fails, so it gives no
//! D2605 and its result is unknown (docs/mvp-subset.md, Diagnostics).

use std::cell::Cell;
use std::rc::Rc;

use super::env::PackageTypes;
use crate::eval::{Env, EvalError, EvalResult, Locals, NodeStatics, Statics, evaluate, unimplemented_call};
use crate::syntax::node::Node;
use crate::syntax::normal::for_each_child;
use crate::types::TypeEnv;
use crate::value::Value;

/// Steps a constant call may take before the checker gives up on it.
const STEP_BUDGET: u64 = 100_000;

#[derive(Default)]
pub(crate) struct Budget(Cell<u64>);

impl Budget {
    pub(crate) fn step(&self, cost: u64) -> EvalResult<()> {
        self.0.set(self.0.get().saturating_add(cost));
        if self.0.get() > STEP_BUDGET {
            return Err(EvalError::new("R7201", "The constant takes too many steps."));
        }
        Ok(())
    }
}

/// What evaluating a constant call gave.
pub(crate) enum Outcome {
    Value(Value),
    /// The call fails at every run: the evaluator's message.
    Fails(String),
    /// Not known at check time (a name, the clock, the budget, what this
    /// engine build does not carry).
    Unknown,
}

/// An environment with no site: a constant reads no name, thing, event or
/// clock, so each of those is an error that makes the call unknown.
type VariableReader<'r> = &'r mut dyn FnMut(&str, &str) -> EvalResult<Value>;

struct ConstEnv<'t, 'r, 'b> {
    types: &'t PackageTypes,
    statics: &'t Statics,
    budget: &'b Budget,
    variables: Option<VariableReader<'r>>,
}

fn not_constant() -> EvalError {
    EvalError::new("D2605", "Not a constant.")
}

impl Env for ConstEnv<'_, '_, '_> {
    fn var(&mut self, _: &str) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn self_thing(&mut self) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn parent_thing(&mut self) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn event(&mut self) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn event_call(&mut self, _: &str, _: &[Value]) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn thing_named(&mut self, _: &str, _: &[Value]) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn thing_by_id(&mut self, _: &Value) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn variable(&mut self, collection: &str, entry: &str) -> EvalResult<Value> {
        match self.variables.as_mut() {
            Some(read) => read(collection, entry),
            None => Err(not_constant()),
        }
    }

    fn capability(&mut self, _: &Value, _: &[Rc<str>]) -> EvalResult<(Value, usize)> {
        Err(not_constant())
    }

    fn readout_call(&mut self, _: &Value, _: &str, _: &[Value]) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn state_of(&mut self, _: &Value, _: &str) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn thing_parent(&mut self, _: &Value) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn types(&self) -> &dyn TypeEnv {
        self.types
    }

    fn statics(&self, node: &Node) -> Option<&NodeStatics> {
        self.statics.get(node)
    }

    fn now(&mut self) -> EvalResult<f64> {
        Err(not_constant())
    }

    fn uid(&mut self) -> EvalResult<Value> {
        Err(not_constant())
    }

    fn check_value(&mut self, key: &str, source: &str) -> EvalResult<Value> {
        Ok(super::check_value(key, source).to_value())
    }

    fn expand(&mut self, _: &Value, _: &str, _: &Value) -> EvalResult<(Value, u64)> {
        Err(not_constant())
    }

    fn examples(&mut self, _: &Value, _: &str) -> EvalResult<(Value, u64)> {
        Err(not_constant())
    }

    fn run_command(
        &mut self,
        _: &Value,
        _: &Value,
        _: Option<&Value>,
        _: Option<&Value>,
    ) -> EvalResult<(Value, u64)> {
        Err(not_constant())
    }

    fn step(&mut self, cost: u64) -> EvalResult<()> {
        self.budget.step(cost)
    }
}

/// Whether a constant uses a function this engine build does not carry
/// or a dependency's name.
fn unimplemented(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(unimplemented),
        Value::Record(record) => record.iter().any(|(_, item)| unimplemented(item)),
        Value::Expr(node) => match &**node {
            Node::Call { function, args } if unimplemented_call(function, args).is_some() => true,
            Node::Qualified { .. } => true,
            node => {
                let mut found = false;
                for_each_child(node, &mut |child| found = found || unimplemented(child));
                found
            }
        },
        _ => false,
    }
}

/// Evaluates a constant call with the facts recorded about its nodes.
pub(crate) fn evaluate_constant(call: &Value, types: &PackageTypes, statics: &Statics) -> Outcome {
    evaluate_with(call, types, statics, None, &Budget::default())
}

pub(super) fn evaluate_tokens(
    call: &Value,
    types: &PackageTypes,
    statics: &Statics,
    variables: &mut dyn FnMut(&str, &str) -> EvalResult<Value>,
    budget: &Budget,
) -> Outcome {
    evaluate_with(call, types, statics, Some(variables), budget)
}

fn evaluate_with(
    call: &Value,
    types: &PackageTypes,
    statics: &Statics,
    variables: Option<VariableReader<'_>>,
    budget: &Budget,
) -> Outcome {
    if unimplemented(call) {
        return Outcome::Unknown;
    }
    let mut env = ConstEnv { types, statics, budget, variables };
    let mut locals = Locals::new();
    match evaluate(call, &mut locals, &mut env) {
        Ok(value) => Outcome::Value(value),
        // Runtime failures are the call's own; a D code or the step budget
        // means it could not be judged here.
        Err(e) if e.code.starts_with('R') && e.code != "R7201" => Outcome::Fails(e.message),
        Err(_) => Outcome::Unknown,
    }
}
