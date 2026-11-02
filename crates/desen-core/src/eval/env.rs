//! The boundary between expression evaluation and the running package.
//!
//! The evaluator knows expressions, operators, `match`, casts and the
//! function library. Everything that depends on the thing tree — names that
//! are not local, `self`, `event`, capability reads, thing lookups, the
//! clock and `uid()` — comes through `Env`, which the runtime implements for
//! one evaluation site (a line's thing and layer, 03 §1.4). The checker has
//! already resolved every name statically and forbids shadowing (05 §6.1
//! item 4), so looking a name up at runtime along the site's lexical chain
//! finds the same declaration.

use std::rc::Rc;

use super::statics::NodeStatics;
use crate::reactive::ReadTicket;
use crate::syntax::node::Node;
use crate::types::TypeEnv;
use crate::value::{HandleRef, SourceRef, Value};

/// A runtime evaluation failure (07 §15). `code` is the registry code, for
/// example `"R7004"`; `message` is one English sentence (10 §2.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalError {
    pub code: &'static str,
    pub message: String,
}

impl EvalError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        EvalError { code, message: message.into() }
    }

    /// A construct of language 1 that this engine build does not implement,
    /// such as "The action `navigate`". Loading rejects a package whose code
    /// uses one with this R7403 at each use (`compile::support`, 09 §7.3
    /// item 5), so a running program never fails with it; the checker's
    /// constant calls can.
    pub fn not_implemented(construct: &str) -> Self {
        EvalError::new("R7403", format!("{construct} is not implemented by this engine build."))
    }
}

pub type EvalResult<T> = Result<T, EvalError>;

/// The last represented epoch boundary. Division can round an exact
/// boundary just below its index; compare the adjacent product before
/// flooring it a second time.
pub(crate) fn stepped_time(time: f64, step: f64) -> f64 {
    let index = (time / step).floor();
    let value = index * step;
    let next = (index + 1.0) * step;
    if value > time {
        (index - 1.0) * step
    } else if next <= time && next > value {
        next
    } else {
        value
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static LOCAL_STORAGE_GROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Names bound inside a value: lambda parameters, `let`s and action `each`
/// aliases (05 §6.1 items 1–2). Frames are pushed and popped by whoever
/// evaluates the enclosing construct; lookup goes from the innermost frame
/// outwards and falls back to `Env::var`.
#[derive(Debug, Clone, Default)]
pub struct Locals {
    frames: Vec<usize>,
    bindings: Vec<(Rc<str>, Value)>,
}

impl Locals {
    pub fn new() -> Self {
        Locals::default()
    }

    pub fn push_frame(&mut self) {
        self.frames.push(self.bindings.len());
    }

    pub fn pop_frame(&mut self) {
        if let Some(start) = self.frames.pop() {
            self.bindings.truncate(start);
        }
    }

    /// Binds `name` in the innermost frame, opening one if none is open.
    pub fn bind(&mut self, name: Rc<str>, value: Value) {
        if self.frames.is_empty() {
            self.push_frame();
        }
        let Some(&start) = self.frames.last() else { return };
        match self.bindings[start..].iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => {
                #[cfg(test)]
                let before = self.bindings.capacity();
                self.bindings.push((name, value));
                #[cfg(test)]
                if self.bindings.capacity() != before {
                    LOCAL_STORAGE_GROWS.with(|n| n.set(n.get() + 1));
                }
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.bindings.iter().rev().find(|(n, _)| &**n == name).map(|(_, v)| v)
    }

    /// Test oracle borrows lexical frames and values; never clones handles.
    #[cfg(test)]
    pub(crate) fn oracle_bindings(&self) -> (&[usize], &[(Rc<str>, Value)]) {
        (&self.frames, &self.bindings)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &Value> {
        self.bindings.iter().map(|(_, value)| value)
    }

    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.frames.capacity() * std::mem::size_of::<usize>()
            + self.bindings.capacity() * std::mem::size_of::<(Rc<str>, Value)>()
            + self
                .bindings
                .iter()
                .map(|(name, value)| Value::text_bytes(name, seen) + value.heap_bytes(seen))
                .sum::<usize>()
    }

    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Drops frames above `depth`; used to unwind after a failure.
    pub fn truncate(&mut self, depth: usize) {
        if let Some(&start) = self.frames.get(depth) {
            self.bindings.truncate(start);
            self.frames.truncate(depth);
        }
    }
}

/// A normal variable value with an optional deferred dependency reservation.
#[derive(Debug)]
pub struct VarRead {
    pub value: Value,
    pub(crate) ticket: Option<ReadTicket>,
}

impl VarRead {
    pub fn whole(value: Value) -> Self {
        Self { value, ticket: None }
    }
}

/// What the evaluator needs from the running package for one site.
pub trait Env {
    /// `$name` when no local binds it: `structure.each` aliases, then
    /// declarations, along the site's lexical chain (05 §6.1 items 3–4).
    fn var(&mut self, name: &str) -> EvalResult<Value>;

    /// Reads a selector's target in the same order as an ordinary variable.
    fn var_read(&mut self, name: &str) -> EvalResult<VarRead> {
        self.var(name).map(VarRead::whole)
    }

    /// Unsupported selectors keep the ordinary full dependency.
    fn refine_var_read(&mut self, _read: &mut VarRead, _key: Option<&Rc<str>>) {}

    /// `self` (05 §6.2).
    fn self_thing(&mut self) -> EvalResult<Value>;

    /// `parent`: `none` on a screen root.
    fn parent_thing(&mut self) -> EvalResult<Value>;

    /// `event`: the running key's payload (05 §6.7). Payload fields that are
    /// plain values are members of the returned record.
    fn event(&mut self) -> EvalResult<Value>;

    /// A payload field called with arguments: `event.position(viewport)`
    /// (06 §4.2).
    fn event_call(&mut self, field: &str, args: &[Value]) -> EvalResult<Value>;

    /// `@name[k…]` (05 §6.3–§6.4): a thing or `none`.
    fn thing_named(&mut self, name: &str, keys: &[Value]) -> EvalResult<Value>;

    /// `@{id}` (05 §6.5): a thing or `none`.
    fn thing_by_id(&mut self, id: &Value) -> EvalResult<Value>;

    /// `var(collection.entry)` (05 §6.8).
    fn variable(&mut self, collection: &str, entry: &str) -> EvalResult<Value>;

    /// A capability read on a thing value (05 §6.9): the longest prefix of
    /// `segments` that names a schema entry is read, and the number of
    /// segments it used is returned with the value; the evaluator applies
    /// the rest as member accesses.
    fn capability(&mut self, thing: &Value, segments: &[Rc<str>]) -> EvalResult<(Value, usize)>;

    /// A parametric readout call: `t.geometry.space.bounds(viewport)`.
    fn readout_call(&mut self, thing: &Value, path: &str, args: &[Value]) -> EvalResult<Value>;

    /// `t.$x` (05 §6.6).
    fn state_of(&mut self, thing: &Value, name: &str) -> EvalResult<Value>;

    /// `t.parent` (05 §6.2 item 3): a thing or `none`.
    fn thing_parent(&mut self, thing: &Value) -> EvalResult<Value>;

    /// Reads a live request field (05 §3.5).
    fn handle_field(&mut self, _handle: &HandleRef, _field: &str) -> EvalResult<Value> {
        Err(EvalError::new("R7006", "A live handle has no value in this environment."))
    }

    /// Reads one live source field; a source never carries a field snapshot.
    fn source_field(&mut self, _source: &SourceRef, _field: &str) -> EvalResult<Value> {
        Err(EvalError::new("R7011", "The source has no owning runtime in this environment."))
    }

    /// A qualified value name is an asset, never a symbol (05 §5.3).
    fn qualified_asset(&mut self, package: &str, name: &str) -> EvalResult<Value> {
        Err(EvalError::not_implemented(&format!("The dependency name `{package}::{name}`")))
    }

    /// Decodes available file bytes through the environment's resource owner.
    /// Runtime scopes override this to share the same image catalog as paint.
    fn file_image(&mut self, file: &crate::value::FileRef) -> EvalResult<Value> {
        Ok(file
            .bytes()
            .and_then(|bytes| crate::value::ImageRef::from_encoded(bytes.to_vec()).ok())
            .map_or(Value::None, Value::Image))
    }

    /// Named types for casts and type tests.
    fn types(&self) -> &dyn TypeEnv;

    /// A cast may need the owning lexical package for an asset symbol.
    fn convert(&self, value: Value, ty: &crate::types::Type) -> EvalResult<Value> {
        super::cast::convert(value, ty, self.types())
    }

    /// What the checker's static types say about `node` (`statics`). The
    /// running package has its checker's table; a value no checker typed
    /// has no facts.
    fn statics(&self, node: &Node) -> Option<&NodeStatics> {
        let _ = node;
        None
    }

    /// The task's time in epoch ms (07 §5.6).
    fn now(&mut self) -> EvalResult<f64>;

    /// A stepped clock. Reactive environments retain its dependency;
    /// ordinary evaluation uses the fixed task time.
    fn now_step(&mut self, step: f64) -> EvalResult<f64> {
        Ok(stepped_time(self.now()?, step))
    }

    /// The next `uid()` text (07 §14.5).
    fn uid(&mut self) -> EvalResult<Value>;

    /// `check-value(key, source)` (05 §15.9); the checker implements it.
    fn check_value(&mut self, key: &str, source: &str) -> EvalResult<Value>;

    /// `expand(document, root, scope)` (05 §15.9, 08 §9): the root's
    /// `desen::CanvasNode` and the bytes of canonical text compiled for it,
    /// 0 when the engine had them compiled (05 §14.8 item 1). The runtime
    /// implements it.
    fn expand(&mut self, document: &Value, root: &str, scope: &Value) -> EvalResult<(Value, u64)>;

    /// `examples(document, root)` (05 §15.9): the names of the root's
    /// examples and the bytes of canonical text compiled for them, 0 when
    /// the engine had them compiled (05 §14.8 item 1). The runtime
    /// implements it.
    fn examples(&mut self, document: &Value, root: &str) -> EvalResult<(Value, u64)>;

    /// `run-command(document, command, selection, page)` (05 §15.9, 08
    /// §8.1 item 1): the result record and the bytes of canonical text it
    /// checked (05 §14.8 item 1). The editor implements it.
    fn run_command(
        &mut self,
        document: &Value,
        command: &Value,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> EvalResult<(Value, u64)>;

    /// Charges `cost` VM steps (05 §13.4, 07 §4.4); fails with R7201 when
    /// the budget is spent.
    fn step(&mut self, cost: u64) -> EvalResult<()>;
}
