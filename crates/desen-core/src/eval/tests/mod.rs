//! Tests of expression semantics and the function library, run against a
//! fake environment.

mod archive;
mod command;
mod editor_bridge;
mod editor_effects;
mod editor_fonts;
mod editor_interfaces;
mod editor_keys;
mod editor_open_records;
mod editor_repeat;
mod editor_replay;
mod editor_symbols;
mod editor_thing_id;
mod examples;
mod expressions;
mod library;
mod package;
mod playground;
mod properties;
mod select;

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{Env, EvalError, EvalResult, Locals, NodeStatics, Statics, evaluate};
use crate::base::rng::SplitMix64;
use crate::types::engine::EngineTypes;
use crate::types::{NamedType, Type, TypeEnv, TypeName};
use crate::value::{Record, ThingRef, Value};

/// A thing of the fake running package.
#[derive(Default, Clone)]
pub(super) struct FakeThing {
    pub id: Option<String>,
    pub name: String,
    pub parent: Option<u32>,
    /// Capability paths to their values.
    pub capabilities: BTreeMap<String, Value>,
    /// `.$x` declarations.
    pub state: BTreeMap<String, Value>,
    /// `geometry.space.bounds` of this thing.
    pub bounds: Option<Value>,
    /// `geometry.space.content` of this thing.
    pub content: Option<Value>,
}

pub(super) struct Types {
    engine: EngineTypes,
    local: BTreeMap<TypeName, NamedType>,
}

impl TypeEnv for Types {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        if name.is_engine() { self.engine.named(name) } else { self.local.get(name) }
    }
}

impl Types {
    pub fn new() -> Self {
        Types { engine: EngineTypes::new(), local: BTreeMap::new() }
    }

    pub fn with(mut self, name: &str, definition: Type) -> Self {
        let type_name = TypeName::local(name);
        self.local.insert(type_name.clone(), NamedType { name: type_name, key: None, definition });
        self
    }
}

pub(super) struct FakeEnv {
    pub vars: BTreeMap<String, Value>,
    pub things: Vec<FakeThing>,
    pub self_index: u32,
    pub event: Value,
    pub steps: u64,
    pub budget: u64,
    pub clock: f64,
    pub rng: SplitMix64,
    pub types: Types,
    /// The checker's facts about nodes of the evaluated values.
    pub statics: Statics,
    /// Every test position has the static type `any`.
    pub any_tests: bool,
    /// The facts `any_tests` gives a node that has none recorded.
    any_test: NodeStatics,
}

impl FakeEnv {
    pub fn new() -> Self {
        let root = FakeThing { name: "root".into(), ..FakeThing::default() };
        FakeEnv {
            vars: BTreeMap::new(),
            things: vec![root],
            self_index: 0,
            event: Value::None,
            steps: 0,
            budget: u64::MAX,
            clock: 0.0,
            rng: SplitMix64::new(7),
            types: Types::new(),
            statics: Statics::default(),
            any_tests: false,
            any_test: NodeStatics { any_test: true, ..NodeStatics::default() },
        }
    }

    pub fn var(mut self, name: &str, value: Value) -> Self {
        self.vars.insert(name.to_string(), value);
        self
    }

    /// Adds a thing and returns its reference.
    pub fn add_thing(&mut self, thing: FakeThing) -> Value {
        self.things.push(thing);
        Value::Thing(ThingRef { index: self.things.len() as u32 - 1, generation: 0 })
    }

    fn thing(&self, value: &Value) -> EvalResult<&FakeThing> {
        match value {
            Value::Thing(r) => self
                .things
                .get(r.index as usize)
                .ok_or_else(|| EvalError::new("R7011", "The thing is detached.")),
            _ => Err(EvalError::new("R7006", "Not a thing.")),
        }
    }

    fn reference(index: u32) -> Value {
        Value::Thing(ThingRef { index, generation: 0 })
    }
}

impl Env for FakeEnv {
    fn var(&mut self, name: &str) -> EvalResult<Value> {
        self.vars.get(name).cloned().ok_or_else(|| EvalError::new("D1006", format!("No `${name}`.")))
    }

    fn self_thing(&mut self) -> EvalResult<Value> {
        Ok(Self::reference(self.self_index))
    }

    fn parent_thing(&mut self) -> EvalResult<Value> {
        let parent = self.things.get(self.self_index as usize).and_then(|t| t.parent);
        Ok(parent.map_or(Value::None, Self::reference))
    }

    fn event(&mut self) -> EvalResult<Value> {
        Ok(self.event.clone())
    }

    fn event_call(&mut self, field: &str, args: &[Value]) -> EvalResult<Value> {
        match (field, args) {
            ("position", [Value::Symbol(space)]) => {
                let offset = if &**space == "viewport" { 0.0 } else { 100.0 };
                Ok(point(10.0 + offset, 20.0 + offset))
            }
            _ => Err(EvalError::new("D2505", "No such payload call.")),
        }
    }

    fn thing_named(&mut self, name: &str, _keys: &[Value]) -> EvalResult<Value> {
        Ok(self.things.iter().position(|t| t.name == name).map_or(Value::None, |i| Self::reference(i as u32)))
    }

    fn thing_by_id(&mut self, id: &Value) -> EvalResult<Value> {
        let Value::Text(id) = id else { return Err(EvalError::new("R7006", "An id is a text.")) };
        Ok(self
            .things
            .iter()
            .position(|t| t.id.as_deref() == Some(&**id))
            .map_or(Value::None, |i| Self::reference(i as u32)))
    }

    fn variable(&mut self, collection: &str, entry: &str) -> EvalResult<Value> {
        Ok(Value::text(&format!("{collection}.{entry}")))
    }

    fn capability(&mut self, thing: &Value, segments: &[Rc<str>]) -> EvalResult<(Value, usize)> {
        let thing = self.thing(thing)?;
        for used in (1..=segments.len()).rev() {
            let path = segments[..used].join(".");
            if let Some(value) = thing.capabilities.get(&path) {
                return Ok((value.clone(), used));
            }
        }
        Err(EvalError::new("D2102", format!("No capability `{}`.", segments.join("."))))
    }

    fn readout_call(&mut self, thing: &Value, path: &str, args: &[Value]) -> EvalResult<Value> {
        let thing = self.thing(thing)?;
        match path {
            "geometry.space.bounds" => Ok(thing.bounds.clone().unwrap_or(Value::None)),
            "geometry.space.content" => Ok(thing.content.clone().unwrap_or(Value::None)),
            // Converting moves points by 1000 per call, enough to see it ran.
            "geometry.space.convert" => match args.first() {
                Some(Value::Record(p)) => {
                    let x = p.get("x").cloned().unwrap_or(Value::None);
                    let y = p.get("y").cloned().unwrap_or(Value::None);
                    match (x, y) {
                        (Value::Number(x), Value::Number(y)) => Ok(point(x + 1000.0, y + 1000.0)),
                        _ => Ok(Value::None),
                    }
                }
                _ => Ok(Value::None),
            },
            _ => Err(EvalError::new("D2505", format!("No readout `{path}`."))),
        }
    }

    fn state_of(&mut self, thing: &Value, name: &str) -> EvalResult<Value> {
        Ok(self.thing(thing)?.state.get(name).cloned().unwrap_or(Value::None))
    }

    fn thing_parent(&mut self, thing: &Value) -> EvalResult<Value> {
        Ok(self.thing(thing)?.parent.map_or(Value::None, Self::reference))
    }

    fn types(&self) -> &dyn TypeEnv {
        &self.types
    }

    fn statics(&self, node: &crate::syntax::node::Node) -> Option<&NodeStatics> {
        self.statics.get(node).or(self.any_tests.then_some(&self.any_test))
    }

    fn now(&mut self) -> EvalResult<f64> {
        Ok(self.clock)
    }

    fn uid(&mut self) -> EvalResult<Value> {
        Ok(Value::text(&self.rng.next_uid()))
    }

    fn expand(&mut self, document: &Value, root: &str, scope: &Value) -> EvalResult<(Value, u64)> {
        crate::runtime::expand(document, root, scope)
    }

    fn examples(&mut self, document: &Value, root: &str) -> EvalResult<(Value, u64)> {
        crate::runtime::examples(document, root)
    }

    fn run_command(
        &mut self,
        document: &Value,
        command: &Value,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> EvalResult<(Value, u64)> {
        crate::editor::run_command(document, command, selection, page)
    }

    fn check_value(&mut self, key: &str, source: &str) -> EvalResult<Value> {
        let (value, diagnostics) = match crate::syntax::parse_value(key, source) {
            Ok(value) => (value, Vec::new()),
            Err(found) => (Value::None, found.iter().map(super::diagnostic_value).collect()),
        };
        Ok(record(&[("value", value), ("diagnostics", Value::list(diagnostics))]))
    }

    fn step(&mut self, cost: u64) -> EvalResult<()> {
        self.steps += cost;
        if self.steps > self.budget {
            Err(EvalError::new("R7201", "The step budget is spent."))
        } else {
            Ok(())
        }
    }
}

pub(super) fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect::<Record>())
}

pub(super) fn point(x: f64, y: f64) -> Value {
    record(&[("x", Value::Number(x)), ("y", Value::Number(y))])
}

pub(super) fn rect(x: f64, y: f64, width: f64, height: f64) -> Value {
    record(&[
        ("x", Value::Number(x)),
        ("y", Value::Number(y)),
        ("width", Value::Number(width)),
        ("height", Value::Number(height)),
    ])
}

pub(super) fn num(x: f64) -> Value {
    Value::Number(x)
}

pub(super) fn text(t: &str) -> Value {
    Value::text(t)
}

pub(super) fn sym(t: &str) -> Value {
    Value::symbol(t)
}

pub(super) fn list(items: Vec<Value>) -> Value {
    Value::list(items)
}

/// Parses `source` as an expression.
pub(super) fn parse(source: &str) -> Value {
    match crate::syntax::parse_expr(source) {
        Ok(value) => value,
        Err(diagnostics) => panic!("`{source}` does not parse: {diagnostics:?}"),
    }
}

/// Evaluates `source` in `env`.
pub(super) fn run_in(env: &mut FakeEnv, source: &str) -> EvalResult<Value> {
    evaluate(&parse(source), &mut Locals::new(), env)
}

/// Evaluates `source` in an empty environment.
pub(super) fn run(source: &str) -> EvalResult<Value> {
    run_in(&mut FakeEnv::new(), source)
}

/// Evaluates `source` and fails the test on an error.
pub(super) fn ok(source: &str) -> Value {
    match run(source) {
        Ok(value) => value,
        Err(error) => panic!("`{source}` failed: {error:?}"),
    }
}

/// The error code `source` fails with.
pub(super) fn code(source: &str) -> &'static str {
    match run(source) {
        Ok(value) => panic!("`{source}` gave {value:?} instead of failing"),
        Err(error) => error.code,
    }
}

mod editor_playground_replay;
