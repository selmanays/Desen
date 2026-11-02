//! `expand` (spec 08 §9.1–§9.2, 05 §15.9): a page's tree as the canvas draws
//! it, opened by this runtime in its canvas mode.
//!
//! The document is compiled as 08 §11.1 says (`compile::faulty`) and mounted
//! from its root like a running package, with the scope in place of an
//! engine: the root's arguments, the local states, the data sources' values
//! and statuses, forced readouts, the modes, the environment, the clock and
//! the `uid()` seed (`world::Canvas`). No handler, trigger, handle delivery,
//! timer, lifecycle event or motion runs. Node ids are the runtime
//! identities the same mount gives (08 §6.2).
//!
//! Compiled documents are cached by the content of their canonical files
//! and by the document as written, whose check they carry, so `expand`
//! stays pure: the same document, root and scope give the same node.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::scope::{Cx, Scope};
use super::world::{Canvas, CanvasEnvironment, G, Site, SlotId};
use super::{NoHost, Runtime, apply_update, evaluate, globals, mount, props, write_environment};
use crate::base::bytes::Count;
use crate::base::hash::{WordMap, WordSet};
use crate::base::rng::SplitMix64;
use crate::base::sha256::Digest;
use crate::compile::{Def, DefId, LayerKind, Program};
use crate::diag::Diagnostic;
use crate::eval::diagnostic_value;
use crate::eval::package_map::{Unfit, written_value};
use crate::eval::{EvalError, EvalResult, Locals};
use crate::reactive::NodeId;
use crate::syntax::document::Package;
use crate::types::{Type, TypeName};
use crate::value::{List, Record, ThingRef, Value};
use desen_frame::message::EnvironmentValues;

/// How many compiled documents the cache keeps, the most recent first.
const CACHE_SIZE: usize = 8;

/// A document compiled for the canvas.
struct Compiled {
    program: Rc<Program>,
    /// The check diagnostics of the document as written.
    diagnostics: Rc<[Diagnostic]>,
    /// The bytes the program and diagnostics hold, once weighed.
    bytes: std::cell::OnceCell<usize>,
}

impl Compiled {
    /// The bytes it holds, its own allocation and its program's included,
    /// weighed once.
    fn bytes(&self) -> usize {
        *self.bytes.get_or_init(|| {
            let mut total = 0;
            self.parts(&mut |_, bytes| total += bytes);
            total
        })
    }

    /// What it holds, part by part, as `bytes` sums them.
    fn parts(&self, part: &mut dyn FnMut(&'static str, usize)) {
        use std::mem::size_of;
        let Compiled { program, diagnostics, bytes: _ } = self;
        // An `Rc`'s allocation holds its two counts and its value.
        let counts = 2 * size_of::<usize>();
        part("compiled", counts + size_of::<Compiled>());
        part("program box", counts + size_of::<Program>());
        part("program", program.heap_bytes(&mut WordSet::default(), Count::Most));
        part(
            "diagnostics",
            counts + diagnostics.iter().map(|d| size_of::<Diagnostic>() + d.heap_bytes()).sum::<usize>(),
        );
    }
}

struct Cached {
    input: Value,
    key: Digest,
    document: Package,
    compiled: Rc<Compiled>,
}

/// EMBED_DEPTH (07 §16, 08 §9.1 item 7): how many canvases may nest. An
/// `expand` evaluated on a canvas opens one canvas more, as a sub-engine
/// nests; past this the nested `expand` fails with R7213 and its canvas
/// shows nothing.
pub(crate) use super::EMBED_DEPTH;

thread_local! {
    static CACHE: RefCell<Vec<Cached>> = const { RefCell::new(Vec::new()) };
    /// How many `expand` calls are running on this thread, the outermost first.
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Empties this thread's compile cache.
#[cfg(test)]
pub(crate) fn clear_cache() {
    CACHE.with(|cache| cache.borrow_mut().clear());
}

#[cfg(test)]
thread_local! {
    /// How many times `expand` opened a tree on this thread.
    pub(crate) static EXPANDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static COMPILE_PRINTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static OWNED_TREE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TREE_CLONES: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
}

#[cfg(test)]
fn count_tree_clones(kind: usize, len: usize) {
    TREE_CLONES.with(|count| {
        let mut value = count.get();
        value[kind] += len;
        count.set(value);
    });
}

#[cfg(test)]
pub(crate) fn take_tree_clones() -> [usize; 3] {
    TREE_CLONES.with(|count| count.replace([0; 3]))
}

#[cfg(test)]
pub(crate) fn with_owned_tree<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            OWNED_TREE.with(|flag| flag.set(self.0));
        }
    }
    let _reset = Reset(OWNED_TREE.with(|flag| flag.replace(true)));
    f()
}

/// Counts one running `expand` for as long as it lives.
struct Nested;

impl Nested {
    fn enter() -> EvalResult<Nested> {
        let depth = DEPTH.with(std::cell::Cell::get);
        if depth >= EMBED_DEPTH {
            return Err(EvalError::new(
                "R7213",
                format!("A canvas would nest more than {EMBED_DEPTH} canvases; this one shows nothing."),
            ));
        }
        DEPTH.with(|d| d.set(depth + 1));
        Ok(Nested)
    }
}

impl Drop for Nested {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}

/// `expand(document, root, scope)`: every root copy as a `desen::CanvasNode`, the
/// bytes of canonical text compiled for it, 0 when the cache had it
/// (05 §14.8 item 1), and the environment readouts the drawing read from
/// `engine`. `engine` is the environment of the engine that calls it, which
/// the scope's `environment` fields override one by one; without one,
/// DEFAULT_ENVIRONMENT (08 §9.1 item 3, 07 §17). `drawings` are the
/// calling engine's kept drawings, if it keeps any.
pub(crate) fn expand(
    document: &Value,
    root: &str,
    scope: &Value,
    engine: Option<&EnvironmentValues>,
    drawings: Option<&mut Drawings>,
) -> EvalResult<(Value, u64, Vec<&'static str>)> {
    let _nested = Nested::enter()?;
    #[cfg(test)]
    EXPANDS.with(|n| n.set(n.get() + 1));
    let scope = read_scope(scope)?;
    let (compiled, bytes) = compile(document)?;
    let program = compiled.program.clone();
    let def = root_def(&program, root)?;
    let example = example(&program, def, root, &field(&scope, "example"))?;
    let axes = program.axes();
    let modes = as_record(&field(&scope, "modes"))
        .map(|modes| {
            modes
                .iter()
                .filter(|(axis, mode)| axes.contains(axis) && matches!(mode, Value::Symbol(_)))
                .map(|(axis, mode)| (axis.clone(), mode.clone()))
                .collect()
        })
        .unwrap_or_default();
    let map = |name: &str| as_record(&field(&scope, name)).cloned().unwrap_or_default();
    let canvas = Canvas {
        environments: map("environments"),
        contexts: BTreeMap::new(),
        context_reads: BTreeMap::new(),
        arguments: map("arguments"),
        states: map("states"),
        example_states: BTreeMap::new(),
        data: map("data"),
        statuses: map("statuses"),
        forced: map("forced"),
        modes,
        example,
        missing: false,
        mounting: 0,
        mount_reads: BTreeSet::new(),
        roots: BTreeMap::new(),
    };
    let now = match field(&scope, "now") {
        Value::Time(t) => t,
        _ => 0.0,
    };
    let seed = match field(&scope, "seed") {
        Value::Number(x) if x >= 0.0 && x.fract() == 0.0 && x < 18_446_744_073_709_551_616.0 => x as u64,
        _ => return Err(EvalError::new("R7005", "`scope.seed` must be a whole number from 0.")),
    };
    let mut environment = engine.cloned().unwrap_or_else(globals::default_environment);
    let update = globals::environment_update(&field(&scope, "environment"));
    apply_update(&mut environment, &update);

    let key = Key { root: Rc::from(root), scope, environment, depth: DEPTH.with(std::cell::Cell::get) };
    let mut drawings = drawings;
    if let Some(mut found) = drawings.as_deref_mut().and_then(|kept| kept.take(&key)) {
        found.take_scope(&key);
        let known = drawings.as_deref().and_then(|kept| kept.document_bytes(document));
        // A drawing that cannot follow the document is opened again.
        match follow(found, document, &compiled, &update, known) {
            Ok(drawing) => {
                let out = (drawing.node.clone(), bytes, drawing.reads.clone());
                if let Some(kept) = drawings {
                    kept.keep(drawing);
                }
                return Ok(out);
            }
            Err(_why) => {
                #[cfg(test)]
                UNFOLLOWED.with(|why| why.borrow_mut().push(_why));
            }
        }
    }

    #[cfg(test)]
    OPENS.with(|n| n.set(n.get() + 1));
    let mut rt = Runtime::with_program(program.clone());
    rt.w.canvas = Some(Box::new(canvas));
    rt.w.rng = SplitMix64::new(seed);
    rt.w.last_time = now;
    let mut host = NoHost;
    let mut cx = Cx { w: &mut rt.w, host: &mut host };
    let g = &mut rt.g;
    write_environment(&mut cx, g, &key.environment);
    let slot = mount::add_slot(&mut cx, g, None, None, def);
    let mounted = line_nodes(&rt.w);
    let mut cx = Cx { w: &mut rt.w, host: &mut host };
    let opened = open(&mut cx, &mut rt.g, slot, &compiled.diagnostics);
    let node = opened.value();
    let reads = environment_reads(&rt.w, &rt.g, &update);
    // A drawing that reported or drew a `uid()` is given out once: an
    // update would not report again, nor draw in the order opening does.
    if let Some(kept) = drawings
        && rt.w.reported.is_empty()
        && rt.w.rng == SplitMix64::new(seed)
    {
        rt.w.exact = true;
        let mut anchors = WordSet::default();
        key.scope.heap_bytes(&mut anchors);
        let handles = scope_handles(&key.scope);
        let document_bytes = kept
            .document_bytes(document)
            .unwrap_or_else(|| Bound::whole(document.heap_bytes(&mut WordSet::default())));
        let mut drawing = Drawing {
            key,
            document: document.clone(),
            compiled,
            runtime: rt,
            opened,
            #[cfg(test)]
            projection_invalidated: false,
            mounted,
            node: node.clone(),
            reads: reads.clone(),
            own: Bound::whole(0),
            document_bytes,
            released: Vec::new(),
            released_tops: WordSet::default(),
            released_capacity: 0,
            anchors,
            handles,
        };
        drawing.own = Bound::whole(drawing.own_bytes());
        kept.keep(drawing);
    }
    Ok((node, bytes, reads))
}

/// What an opened drawing depends on besides its document (08 §9.1):
/// the root, the scope, the environment the engine and the scope give,
/// and how deep in canvases it is opened (item 7).
struct Key {
    root: Rc<str>,
    scope: Value,
    environment: EnvironmentValues,
    depth: usize,
}

impl Key {
    fn same(&self, other: &Key) -> bool {
        self.root == other.root
            && self.depth == other.depth
            && self.environment == other.environment
            && self.scope.same(&other.scope)
    }

    /// Whether `other` differs at most in the entries of its scope's
    /// `environments`: a drawing depends only on what it reads of them
    /// (08 §9.1, `Drawing::reads_the_same`). Both give environments, or
    /// neither: without them a root reads the engine's environment cells.
    fn same_but_environments(&self, other: &Key) -> bool {
        let rest = |scope: &Value| {
            as_record(scope).map(|r| r.iter().filter(|(name, _)| &***name != "environments").count())
        };
        self.root == other.root
            && self.depth == other.depth
            && self.environment == other.environment
            && given_environments(&self.scope) == given_environments(&other.scope)
            && match (as_record(&self.scope), as_record(&other.scope)) {
                (Some(own), Some(new)) => {
                    rest(&self.scope) == rest(&other.scope)
                        && own
                            .iter()
                            .filter(|(name, _)| &***name != "environments")
                            .all(|(name, value)| new.get(name).is_some_and(|other| other.same(value)))
                }
                _ => self.scope.same(&other.scope),
            }
    }
}

/// The `environments` of an `expand` scope, as the drawing's canvas holds
/// them: empty when the scope gives none.
fn scope_environments(scope: &Value) -> Record {
    as_record(&field(scope, "environments")).cloned().unwrap_or_default()
}

/// Whether a scope gives any `environments`.
fn given_environments(scope: &Value) -> bool {
    as_record(&field(scope, "environments")).is_some_and(|environments| !environments.is_empty())
}

/// An opened drawing kept for the next `expand` of the same key: the
/// runtime that holds it, its tree, the property line nodes its mount
/// read, and what it returned; and bounds of the bytes it holds.
pub(crate) struct Drawing {
    key: Key,
    document: Value,
    compiled: Rc<Compiled>,
    runtime: Runtime,
    opened: Opened,
    /// The diagnostic eviction also invalidates this native projection;
    /// only the next real follow consumes it, without remounting.
    #[cfg(test)]
    projection_invalidated: bool,
    mounted: BTreeSet<NodeId>,
    node: Value,
    reads: Vec<&'static str>,
    /// At least the bytes it holds besides its program and document: its
    /// runtime, scope, opened tables and tree, and the values it let go.
    own: Bound,
    /// At least the bytes its document holds.
    document_bytes: Bound,
    /// Values updates replaced while something else also held them. Each
    /// stays counted in `own` until this list alone holds it.
    released: Vec<Value>,
    /// The allocations of `released`, so each is listed once.
    released_tops: WordSet<usize>,
    /// The largest capacity `released_tops` had: removals leave its
    /// buckets in place while its `capacity()` drops.
    released_capacity: usize,
    /// The scope's allocations: values an update draws from the scope hold
    /// nothing new.
    anchors: WordSet<usize>,
    /// The request ids of the handles its scopes gave it, in order, each
    /// once. A canvas runs no action (08 §9.1 item 3), so it makes no
    /// handle of its own: these are all it holds.
    handles: Vec<u64>,
}

/// The request ids of the handles a scope holds, in order, each once.
fn scope_handles(scope: &Value) -> Vec<u64> {
    let mut handles = Vec::new();
    scope.handle_ids(&mut WordSet::default(), &mut handles);
    handles.sort_unstable();
    handles.dedup();
    handles
}

/// The bytes a projected field's key holds, counted for each reader.
fn key_bytes(key: &Rc<str>) -> usize {
    crate::base::bytes::text(key.len())
}

/// An upper bound of bytes: what a part weighed when last weighed whole,
/// with what updates added since.
#[derive(Clone, Copy, Debug)]
struct Bound {
    bytes: usize,
    weighed: usize,
}

impl Bound {
    fn whole(bytes: usize) -> Bound {
        Bound { bytes, weighed: bytes }
    }

    /// Whether what updates added since the last whole weigh is as much
    /// as that weigh: weighing it whole again then costs no more than
    /// counting those additions did.
    fn doubled(&self) -> bool {
        self.bytes > self.weighed.saturating_mul(2)
    }
}

impl Drawing {
    /// The bytes it holds besides its program and document, weighed
    /// whole, each shared part once. It never deduplicates against the
    /// program or the document: a value they share stays counted when the
    /// drawing moves to another program or document.
    fn own_bytes(&self) -> usize {
        let mut total = 0;
        self.own_parts(&mut |_, bytes| total += bytes);
        total
    }

    /// What its own part holds, part by part, as `own_bytes` sums them;
    /// its world gives its own parts by name. The drawing, its key and its
    /// runtime name every field, so a new one is not left out unweighed;
    /// its document and program are weighed as units of their own
    /// (`Units`).
    fn own_parts(&self, part: &mut dyn FnMut(&'static str, usize)) {
        use std::mem::size_of;
        #[cfg(test)]
        assert!(self.runtime.w.runs_no_task(), "a kept drawing's runtime ran a task");
        let Drawing {
            key,
            document: _,
            compiled: _,
            runtime,
            opened,
            #[cfg(test)]
                projection_invalidated: _,
            mounted,
            node,
            reads,
            own: _,
            document_bytes: _,
            released,
            released_tops: _,
            released_capacity: _,
            anchors: _,
            handles,
        } = self;
        let Key { root, scope, environment, depth: _ } = key;
        let Runtime { g, w, layout_notified_mount_seq: _, layout_listeners: _, update_enabled: _ } = runtime;
        let mut seen = WordSet::default();
        part("drawing", size_of::<Drawing>());
        part(
            "key",
            Value::text_bytes(root, &mut seen)
                + super::world::environment_bytes(environment)
                + scope.heap_bytes(&mut seen),
        );
        part(
            "graph",
            g.slot_bytes()
                + g.footprint_results(|result| match result {
                    Ok(value) => value.heap_bytes(&mut seen),
                    Err(EvalError { code: _, message }) => message.capacity(),
                })
                + g.projection_keys(key_bytes),
        );
        w.weigh_parts(&mut seen, &mut *part);
        part("node", node.heap_bytes(&mut seen));
        part("opened", opened.heap_bytes(&mut seen));
        part("mounted", Count::Most.set(mounted.len(), size_of::<NodeId>()));
        part("reads", reads.capacity() * size_of::<&'static str>());
        part("lists", self.lists_bytes());
        part("handles", handles.capacity() * size_of::<u64>());
        part("released", released.iter().map(|value| value.heap_bytes(&mut seen)).sum::<usize>());
    }

    /// The bytes of its release list and pointer sets.
    fn lists_bytes(&self) -> usize {
        self.released.capacity() * std::mem::size_of::<Value>()
            + Count::Most.table(
                self.released_capacity.max(self.released_tops.capacity()),
                std::mem::size_of::<usize>(),
            )
            + Count::Most.table(self.anchors.capacity(), std::mem::size_of::<usize>())
    }

    /// Weighs its own part whole; the values only `released` held go.
    fn weigh_own(&mut self) {
        self.released.clear();
        self.released_tops.clear();
        self.own = Bound::whole(self.own_bytes());
    }

    /// Lets go of the released values nothing else holds any more, and
    /// takes the bytes that frees off `own`.
    fn drain(&mut self) {
        let (released, tops) = (&mut self.released, &mut self.released_tops);
        loop {
            let mut freed = 0usize;
            let before = released.len();
            released.retain(|value| {
                if !value.held_once() {
                    return true;
                }
                freed = freed.saturating_add(value.sole_bytes());
                if let Some(top) = value.allocation() {
                    tops.remove(&top);
                }
                false
            });
            self.own.bytes = self.own.bytes.saturating_sub(freed);
            if released.len() == before {
                break;
            }
        }
    }

    /// Whether, under `key`'s `environments`, the drawing reads what it
    /// read under its own: each readout it took from an independent root's
    /// environment, the same value from the same place (08 §9.1). A value
    /// its root's entry gave set no dependency on the engine's cells, so one
    /// the engine gives now does not stand for it, even when equal.
    fn reads_the_same(&self, key: &Key) -> bool {
        let Some(canvas) = self.runtime.w.canvas.as_ref() else { return false };
        let environments = scope_environments(&key.scope);
        let mut contexts: BTreeMap<&Rc<str>, CanvasEnvironment> = BTreeMap::new();
        canvas.context_reads.iter().all(|((identity, path), (value, engine))| {
            let context = contexts.entry(identity).or_insert_with(|| {
                CanvasEnvironment::of(
                    identity.clone(),
                    self.runtime.w.environment_values.as_ref(),
                    environments.get(identity),
                )
            });
            context.readouts.get(path).is_some_and(|now| now.same(value))
                && globals::from_engine(path, &context.update) == *engine
        })
    }

    /// Takes the scope of an `expand` that `take` gave this drawing for:
    /// from now on its runtime reads that scope's environments, as a tree
    /// opened with it would, and its own scope is released. What it holds
    /// more is added to its own part.
    fn take_scope(&mut self, key: &Key) {
        if self.key.scope.same(&key.scope) {
            return;
        }
        self.drain();
        let lists = self.lists_bytes();
        let mut anchors = WordSet::default();
        let mut made = key.scope.heap_bytes(&mut anchors);
        let environments = scope_environments(&key.scope);
        made += environments.heap_bytes(&mut anchors.clone());
        if let Some(canvas) = self.runtime.w.canvas.as_mut() {
            canvas.environments = environments;
            // Each copy finds its root's environment in the new scope.
            canvas.contexts.clear();
        }
        let handles = self.handles.capacity();
        for id in scope_handles(&key.scope) {
            if let Err(at) = self.handles.binary_search(&id) {
                self.handles.insert(at, id);
            }
        }
        made += (self.handles.capacity() - handles) * std::mem::size_of::<u64>();
        let scope = std::mem::replace(&mut self.key.scope, key.scope.clone());
        self.anchors = anchors;
        self.release(scope);
        made += self.lists_bytes().saturating_sub(lists);
        self.own.bytes = self.own.bytes.saturating_add(made);
        if self.own.doubled() {
            self.weigh_own();
        }
    }

    /// Lists a value an update replaced; it is let go once nothing else
    /// holds it.
    fn release(&mut self, value: Value) {
        if let Some(top) = value.allocation()
            && self.released_tops.insert(top)
        {
            self.released_capacity = self.released_capacity.max(self.released_tops.capacity());
            self.released.push(value);
        }
    }
}

/// The drawings an engine keeps from its `expand` calls (08 §9.1), the
/// most recently used first. They are a cache, kept only for speed:
/// whatever they hold can be opened again. Their bytes are bounded from
/// above: each drawing's own part, and each program and document they
/// hold once. The engine fits them to the memory it holds itself,
/// counted from below, after every `expand` call and at the end of every
/// task (`World::fit_drawings`): together they never weigh more, the most
/// recently used kept first, with no limit a design or a designer sets. A
/// canvas runtime keeps none: what a nested drawing gives is held by the
/// outer drawing's nodes.
#[derive(Default)]
pub(crate) struct Drawings {
    kept: Vec<Drawing>,
}

impl Drawings {
    /// Walks only actual retained runtime owners. Refreshing their native
    /// bound must not drain release work or fit/drop a drawing.
    #[cfg(test)]
    pub(super) fn oracle_each_runtime(&mut self, visit: fn(&mut Runtime), invalidate_projection: bool) {
        for drawing in &mut self.kept {
            visit(&mut drawing.runtime);
            drawing.projection_invalidated |= invalidate_projection;
            drawing.own = Bound::whole(drawing.own_bytes());
        }
    }

    /// Keeps, the most recently used first, each drawing that still fits
    /// `room` bytes with those kept before it, and lets go of the others.
    /// A drawing costs its own part, and its program and document unless a
    /// drawing kept before it holds the same one.
    #[cfg(test)]
    pub(crate) fn within(&mut self, room: usize) -> &mut Drawings {
        self.drain();
        self.fit(room)
    }

    /// `within` for drawings already drained.
    pub(crate) fn fit(&mut self, room: usize) -> &mut Drawings {
        let mut units = Units::default();
        self.kept.retain(|drawing| {
            let cost = units.cost(drawing);
            if units.held.saturating_add(cost) > room {
                return false;
            }
            units.add(drawing, cost);
            true
        });
        // A slot left empty is a drawing's size held for none.
        self.kept.shrink_to_fit();
        self
    }

    /// Lets go of each kept drawing that holds a handle `unheld` names,
    /// keeping the order of the others.
    pub(crate) fn let_go_holding(&mut self, unheld: impl Fn(u64) -> bool) {
        self.kept.retain(|drawing| !drawing.handles.iter().any(|&id| unheld(id)));
    }

    /// The bytes the kept drawings hold at most.
    pub(crate) fn held(&self) -> usize {
        let mut units = Units::default();
        for drawing in &self.kept {
            let cost = units.cost(drawing);
            units.add(drawing, cost);
        }
        units.held
    }

    /// Lets go of the released values nothing but the drawings' release
    /// lists holds any more, however many lists hold one, and takes the
    /// bytes that frees off each drawing that listed it.
    pub(crate) fn drain(&mut self) {
        loop {
            // Which drawings list each released allocation.
            let mut listed: WordMap<usize, Vec<usize>> = WordMap::default();
            for (at, drawing) in self.kept.iter().enumerate() {
                for value in &drawing.released {
                    if let Some(top) = value.allocation() {
                        listed.entry(top).or_default().push(at);
                    }
                }
            }
            let mut free: WordMap<usize, Vec<usize>> = WordMap::default();
            for drawing in &self.kept {
                for value in &drawing.released {
                    if let Some(top) = value.allocation()
                        && let Some(lists) = listed.get(&top)
                        && value.holders() == lists.len()
                    {
                        free.insert(top, lists.clone());
                    }
                }
            }
            if free.is_empty() {
                return;
            }
            // Each such value goes from every list; its bytes are what
            // letting go of the last list's hold frees.
            let mut bytes: WordMap<usize, usize> = WordMap::default();
            for drawing in &mut self.kept {
                let (released, tops) = (&mut drawing.released, &mut drawing.released_tops);
                released.retain(|value| {
                    let Some(top) = value.allocation().filter(|top| free.contains_key(top)) else {
                        return true;
                    };
                    tops.remove(&top);
                    if value.holders() == 1 {
                        bytes.insert(top, value.sole_bytes());
                    }
                    false
                });
            }
            for (top, lists) in &free {
                let freed = bytes.get(top).copied().unwrap_or(0);
                for &at in lists {
                    if let Some(drawing) = self.kept.get_mut(at) {
                        drawing.own.bytes = drawing.own.bytes.saturating_sub(freed);
                    }
                }
            }
        }
    }

    /// The bound of a kept drawing's document, if one holds `document`.
    fn document_bytes(&self, document: &Value) -> Option<Bound> {
        let at = document.allocation()?;
        self.kept.iter().find(|drawing| drawing.document.allocation() == Some(at)).map(|d| d.document_bytes)
    }

    /// Each kept drawing's bounds: its own part, its document and its
    /// program.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> Vec<(usize, usize, usize)> {
        self.kept.iter().map(|d| (d.own.bytes, d.document_bytes.bytes, d.compiled.bytes())).collect()
    }

    /// What the kept drawings hold now, weighed whole: each one's own part,
    /// each document allocation they hold once and each program once.
    #[cfg(test)]
    pub(crate) fn whole(&self) -> usize {
        let (mut documents, mut programs) = (WordSet::default(), WordSet::default());
        let mut total = 0;
        for drawing in &self.kept {
            total += drawing.own_bytes() + drawing.document.heap_bytes(&mut documents);
            if programs.insert(Rc::as_ptr(&drawing.compiled) as usize) {
                total += drawing.compiled.bytes();
            }
        }
        total
    }

    /// The most recently used drawing's world.
    #[cfg(test)]
    pub(crate) fn newest_world(&mut self) -> &mut super::world::World {
        &mut self.kept[0].runtime.w
    }

    /// The most recently used drawing's runtime.
    #[cfg(test)]
    pub(crate) fn newest_runtime(&mut self) -> &mut Runtime {
        &mut self.kept[0].runtime
    }

    /// The bytes the most recently used drawing's own part counts for
    /// `name`.
    #[cfg(test)]
    pub(crate) fn newest_part(&self, name: &str) -> usize {
        let mut bytes = None;
        self.kept[0].own_parts(&mut |part, counted| {
            if part == name {
                bytes = Some(counted);
            }
        });
        bytes.unwrap_or_else(|| panic!("a drawing has no part {name}"))
    }

    /// Slots the kept drawings' list holds for no drawing.
    #[cfg(test)]
    pub(crate) fn empty_slots(&self) -> usize {
        self.kept.capacity() - self.kept.len()
    }

    /// Each part of each kept drawing's own weight let go alone, in the
    /// reverse of the order the weight counts them, so that a value two
    /// parts hold goes with the part that counted it: the part's name, what
    /// the weight counted for it and what the allocator got back.
    #[cfg(test)]
    pub(crate) fn let_parts_go(mut self) -> Vec<(&'static str, usize, usize)> {
        let mut out = Vec::new();
        for drawing in &mut self.kept {
            let mut parts = Vec::new();
            drawing.own_parts(&mut |name, bytes| parts.push((name, bytes)));
            for (name, counted) in parts.into_iter().rev() {
                let freed = drawing.let_part_go(name);
                out.push((name, counted, freed));
            }
        }
        out
    }

    /// A part of the most recently used drawing's world, taken out by
    /// `take`, with what its weight counted for that part.
    #[cfg(test)]
    pub(crate) fn take_from_world<T>(
        &mut self,
        take: impl FnOnce(&mut super::world::World) -> T,
    ) -> (usize, T) {
        let drawing = &mut self.kept[0];
        let with = drawing.own_bytes();
        let part = take(&mut drawing.runtime.w);
        (with - drawing.own_bytes(), part)
    }

    /// The most recently used drawing's mount set, taken out, with what its
    /// weight counted for it.
    #[cfg(test)]
    pub(crate) fn take_mounted(&mut self) -> (usize, BTreeSet<NodeId>) {
        let drawing = &mut self.kept[0];
        let with = drawing.own_bytes();
        let mounted = std::mem::take(&mut drawing.mounted);
        (with - drawing.own_bytes(), mounted)
    }

    /// Lists `values` as released by the most recently used drawing and
    /// lets go of those nothing else holds; then takes its set of released
    /// allocations out, with what its weight counted for it.
    #[cfg(test)]
    pub(crate) fn release_and_take_tops(&mut self, values: Vec<Value>) -> (usize, WordSet<usize>) {
        let drawing = &mut self.kept[0];
        for value in values {
            drawing.release(value);
        }
        drawing.drain();
        let with = drawing.own_bytes();
        let tops = std::mem::take(&mut drawing.released_tops);
        drawing.released_capacity = 0;
        (with - drawing.own_bytes(), tops)
    }

    /// Takes the drawing of `key` out, so a nested `expand` never meets a
    /// drawing in use.
    fn take(&mut self, key: &Key) -> Option<Drawing> {
        let at = self.kept.iter().position(|drawing| {
            drawing.key.same(key) || drawing.key.same_but_environments(key) && drawing.reads_the_same(key)
        })?;
        Some(self.kept.remove(at))
    }

    /// Keeps a drawing as the most recently used; the engine fits the
    /// drawings to its memory next. `take` already took out a drawing of
    /// the same key.
    fn keep(&mut self, drawing: Drawing) {
        self.kept.insert(0, drawing);
        #[cfg(test)]
        PEAK.with(|peak| peak.set(peak.get().max(self.held())));
    }
}

/// The programs and documents counted so far, and the bytes held.
#[derive(Default)]
struct Units {
    documents: Vec<usize>,
    programs: Vec<*const Compiled>,
    held: usize,
}

impl Units {
    fn new_document(&self, drawing: &Drawing) -> bool {
        drawing.document.allocation().is_none_or(|at| !self.documents.contains(&at))
    }

    fn new_program(&self, drawing: &Drawing) -> bool {
        !self.programs.contains(&Rc::as_ptr(&drawing.compiled))
    }

    /// What keeping `drawing` adds to what is counted.
    fn cost(&self, drawing: &Drawing) -> usize {
        drawing.own.bytes
            + if self.new_document(drawing) { drawing.document_bytes.bytes } else { 0 }
            + if self.new_program(drawing) { drawing.compiled.bytes() } else { 0 }
    }

    fn add(&mut self, drawing: &Drawing, cost: usize) {
        if self.new_document(drawing) {
            self.documents.extend(drawing.document.allocation());
        }
        if self.new_program(drawing) {
            self.programs.push(Rc::as_ptr(&drawing.compiled));
        }
        self.held = self.held.saturating_add(cost);
    }
}

impl std::fmt::Debug for Drawings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawings").field("kept", &self.kept.len()).finish()
    }
}

#[cfg(test)]
thread_local! {
    /// How many times `expand` mounted a tree on this thread.
    pub(crate) static OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many things' properties `expand` read on this thread.
    pub(crate) static PROPERTY_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The most bytes kept drawings held together on this thread.
    pub(crate) static PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Why kept drawings did not follow documents on this thread.
    pub(crate) static UNFOLLOWED: std::cell::RefCell<Vec<Unfollowed>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The fields of the calling engine's environment a drawing depends on
/// (08 §9.1 item 3): those its mounts read, which set what lasts until the
/// tree opens again, and those the nodes its tree is made of depend on
/// now; less the ones its scope gives.
fn environment_reads(
    w: &super::world::World,
    g: &G,
    update: &desen_frame::message::EnvironmentUpdate,
) -> Vec<&'static str> {
    let Some(canvas) = &w.canvas else { return Vec::new() };
    let reached = g.reached(canvas.roots.values().flatten().copied());
    w.globals
        .iter()
        .filter(|(path, cell)| canvas.mount_reads.contains(*path) || reached.contains(**cell))
        .map(|(path, _)| *path)
        .filter(|path| globals::from_engine(path, update))
        .collect()
}

/// Every property line node the runtime has made so far.
fn line_nodes(w: &super::world::World) -> BTreeSet<NodeId> {
    w.things.iter().filter_map(|entry| entry.rec.as_ref()).flat_map(|t| t.lines.values().copied()).collect()
}

/// Why a kept drawing does not follow a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unfollowed {
    /// One of the two documents does not compile without errors.
    Errors,
    /// The documents differ in more than property member values.
    Document,
    /// A changed member is no property line only its line nodes read.
    Lines,
    /// The mount read a changed line: a mount input or a state's default.
    Mount,
    /// The update reported something or drew a `uid()`.
    Effects,
}

/// A kept drawing for `document`: as it is when the document compiled to
/// the same program, or updated in place when the document differs from
/// the drawing's only in property line values (03 §11). The runtime runs
/// the new program, the changed lines compute again, and the tree is read
/// again. `Err` says why the document is left to opening the tree.
fn follow(
    mut drawing: Drawing,
    document: &Value,
    compiled: &Rc<Compiled>,
    update: &desen_frame::message::EnvironmentUpdate,
    known: Option<Bound>,
) -> Result<Drawing, Unfollowed> {
    #[cfg(test)]
    let invalidated = drawing.projection_invalidated;
    #[cfg(not(test))]
    let invalidated = false;
    if Rc::ptr_eq(&drawing.compiled, compiled) && !invalidated {
        return Ok(drawing);
    }
    let errors = |c: &Compiled| c.diagnostics.iter().any(|d| d.severity == crate::diag::Severity::Error);
    if errors(&drawing.compiled) || errors(compiled) {
        return Err(Unfollowed::Errors);
    }
    let diff = changed_members(&drawing.document, document).ok_or(Unfollowed::Document)?;
    let lines = changed_lines(&drawing.compiled.program, &compiled.program, &diff.members)
        .ok_or(Unfollowed::Lines)?;
    let mut changed = Vec::new();
    for entry in &drawing.runtime.w.things {
        let Some(thing) = &entry.rec else { continue };
        for &(def, index) in &lines {
            for (owns, layer) in
                [(thing.def == def, LayerKind::Own), (thing.template == Some(def), LayerKind::Template)]
            {
                if owns && let Some(&node) = thing.lines.get(&(layer, index)) {
                    changed.push(node);
                }
            }
        }
    }
    if changed.iter().any(|node| drawing.mounted.contains(node)) {
        return Err(Unfollowed::Mount);
    }
    drawing.drain();
    // What the update makes is counted with what the drawing already holds
    // from its scope or still lists as released left out.
    let mut seen = drawing.anchors.clone();
    seen.extend(drawing.released_tops.iter().copied());
    let rt = &mut drawing.runtime;
    let rng = rt.w.rng;
    let (clock, slots, tables) =
        (rt.g.clock(), rt.g.slot_bytes(), rt.g.table_bytes() + rt.g.projection_keys(key_bytes));
    let world = rt.w.heap_bytes(&mut WordSet::default());
    rt.w.program = compiled.program.clone();
    let mut released = Vec::new();
    for node in changed {
        if let Some(Ok(old)) = rt.g.invalidate(node) {
            released.push(old);
        }
    }
    let mut host = NoHost;
    let mut cx = Cx { w: &mut rt.w, host: &mut host };
    let checked_same = drawing.compiled.diagnostics == compiled.diagnostics;
    let rebuilt = refresh(
        &mut cx,
        &mut rt.g,
        &mut drawing.opened,
        &compiled.diagnostics,
        checked_same,
        invalidated,
        &mut seen,
    );
    released.append(&mut std::mem::take(&mut rt.w.replaced));
    if !rt.w.reported.is_empty() || rt.w.rng != rng {
        return Err(Unfollowed::Effects);
    }
    // The fields the tree depends on now: one only the old lines read is
    // no longer one of them.
    let reads = drawing.reads.capacity();
    drawing.reads = environment_reads(&rt.w, &rt.g, update);
    let reads = drawing.reads.capacity().saturating_sub(reads) * std::mem::size_of::<&'static str>();
    // What the update made: new slots and tables, the values its nodes
    // computed again, what the world holds more, the nodes it made anew
    // and the list of them. Nothing is taken off here: what it replaced is
    // released, and taken off once nothing else holds it.
    let made = rt.g.slot_bytes().saturating_sub(slots)
        + (rt.g.table_bytes() + rt.g.projection_keys(key_bytes)).saturating_sub(tables)
        + rt.w.heap_bytes(&mut WordSet::default()).saturating_sub(world)
        + rt.g.changed_results(clock, |value| value.heap_bytes(&mut seen))
        + rebuilt.made
        + reads;
    let node = drawing.opened.value();
    let made = made + node.own_bytes(Count::Most);
    released.push(std::mem::replace(&mut drawing.node, node));
    released.extend(rebuilt.released);
    let lists = drawing.lists_bytes();
    for value in released {
        drawing.release(value);
    }
    let made = made + drawing.lists_bytes().saturating_sub(lists);
    drawing.own.bytes = drawing.own.bytes.saturating_add(made);
    // The document is held once by the drawings that share it; a new one
    // holds at most the old one and what the diff counted anew.
    if drawing.document.allocation() != document.allocation() {
        drawing.document_bytes = known.unwrap_or(Bound {
            bytes: drawing.document_bytes.bytes.saturating_add(diff.bytes),
            weighed: drawing.document_bytes.weighed,
        });
        if drawing.document_bytes.doubled() {
            drawing.document_bytes = Bound::whole(document.heap_bytes(&mut WordSet::default()));
        }
    }
    drawing.document = document.clone();
    drawing.compiled = compiled.clone();
    #[cfg(test)]
    {
        drawing.projection_invalidated = false;
    }
    if drawing.own.doubled() {
        drawing.weigh_own();
    }
    #[cfg(test)]
    {
        let own = drawing.own_bytes();
        assert!(
            drawing.own.bytes >= own,
            "an update weighs {} where the drawing holds {own}",
            drawing.own.bytes
        );
        let held = drawing.document.heap_bytes(&mut WordSet::default());
        assert!(
            drawing.document_bytes.bytes >= held,
            "the document weighs {:?} and holds {held}",
            drawing.document_bytes
        );
    }
    Ok(drawing)
}

/// A property member that differs between two documents: its file, the
/// path of its thing in the file (`card/title`) and its key.
struct Changed {
    file: String,
    path: String,
    key: Rc<str>,
}

/// How two `desen::Package` documents (08 §1.2) differ when they differ
/// only in the values of things' existing property members: the changed
/// members, and about how many bytes the new document holds that the old
/// one does not share with it in the same place (the records on the way to
/// the members, the members, and equal parts made anew), each once.
#[derive(Default)]
struct Diff {
    members: Vec<Changed>,
    bytes: usize,
    seen: WordSet<usize>,
}

impl Diff {
    /// A container the new document made anew in place of `old`: its own
    /// bytes and the keys it does not share with `old`.
    fn made(&mut self, old: &Value, new: &Value) {
        self.bytes = self.bytes.saturating_add(new.own_bytes(Count::Most));
        if let (Value::Record(a), Value::Record(b)) = (old, new) {
            for ((key, _), (old_key, _)) in b.iter().zip(a.iter()) {
                if !Rc::ptr_eq(key, old_key) {
                    self.bytes = self.bytes.saturating_add(Value::text_bytes(key, &mut self.seen));
                }
            }
        }
    }

    /// Whether `old` and `new` are the same; the new one is counted when
    /// it is held in another allocation.
    fn same(&mut self, old: &Value, new: &Value) -> bool {
        if !old.same(new) {
            return false;
        }
        if old.allocation() != new.allocation() {
            self.bytes = self.bytes.saturating_add(new.heap_bytes(&mut self.seen));
        }
        true
    }
}

/// Where two documents differ, when they differ only in the values of
/// things' existing property members; `None` for any other difference,
/// notes included.
fn changed_members(old: &Value, new: &Value) -> Option<Diff> {
    let mut diff = Diff::default();
    let (Value::Record(a), Value::Record(b)) = (old, new) else { return None };
    if Rc::ptr_eq(a, b) {
        return Some(diff);
    }
    if a.len() != b.len() {
        return None;
    }
    diff.made(old, new);
    for ((key, a), (other, b)) in a.iter().zip(b.iter()) {
        if key != other {
            return None;
        }
        match &**key {
            "pages" => each_entry(a, b, &mut diff, &mut |name, a, b, diff| {
                let (Value::Record(pa), Value::Record(pb)) = (a, b) else { return false };
                if pa.len() != pb.len() {
                    return false;
                }
                diff.made(a, b);
                pa.iter().zip(pb.iter()).all(|((key, a), (other, b))| {
                    key == other
                        && match &**key {
                            "things" => {
                                let (Value::List(la), Value::List(lb)) = (a, b) else { return false };
                                if !List::ptr_eq(la, lb) {
                                    diff.made(a, b);
                                }
                                la.len() == lb.len()
                                    && la
                                        .iter()
                                        .zip(lb.iter())
                                        .all(|(a, b)| thing(&format!("pages/{name}.dsn"), "", a, b, diff))
                            }
                            _ => diff.same(a, b),
                        }
                })
            })?,
            "templates" => each_entry(a, b, &mut diff, &mut |name, a, b, diff| {
                thing(&format!("templates/{name}.dsn"), "", a, b, diff)
            })?,
            _ if diff.same(a, b) => {}
            _ => return None,
        }
    }
    Some(diff)
}

/// Visits the entries of two maps with the same keys in the same order.
fn each_entry(
    a: &Value,
    b: &Value,
    diff: &mut Diff,
    visit: &mut dyn FnMut(&str, &Value, &Value, &mut Diff) -> bool,
) -> Option<()> {
    let (Value::Record(ma), Value::Record(mb)) = (a, b) else { return None };
    if Rc::ptr_eq(ma, mb) {
        return Some(());
    }
    diff.made(a, b);
    (ma.len() == mb.len()
        && ma.iter().zip(mb.iter()).all(|((ka, va), (kb, vb))| ka == kb && visit(ka, va, vb, diff)))
    .then_some(())
}

/// Compares two `desen::Thing`s under `parent`; records changed property
/// values in `diff` and says whether nothing else differs.
fn thing(file: &str, parent: &str, old: &Value, new: &Value, diff: &mut Diff) -> bool {
    let (Value::Record(a), Value::Record(b)) = (old, new) else { return false };
    if Rc::ptr_eq(a, b) {
        return true;
    }
    let Some(Value::Text(name)) = a.get("name") else { return false };
    if a.len() != b.len() {
        return false;
    }
    diff.made(old, new);
    let path = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
    a.iter().zip(b.iter()).all(|((key, a), (other, b))| {
        key == other
            && match &**key {
                "properties" => {
                    let (Value::Record(ma), Value::Record(mb)) = (a, b) else { return false };
                    if Rc::ptr_eq(ma, mb) {
                        return true;
                    }
                    diff.made(a, b);
                    ma.len() == mb.len()
                        && ma.iter().zip(mb.iter()).all(|((key, a), (other, b))| {
                            key == other && (diff.same(a, b) || member(file, &path, key, a, b, diff))
                        })
                }
                "children" => {
                    let (Value::List(la), Value::List(lb)) = (a, b) else { return false };
                    if List::ptr_eq(la, lb) {
                        return true;
                    }
                    diff.made(a, b);
                    la.len() == lb.len()
                        && la.iter().zip(lb.iter()).all(|(a, b)| thing(file, &path, a, b, diff))
                }
                _ => diff.same(a, b),
            }
    })
}

/// A property member whose value alone changed.
fn member(file: &str, path: &str, key: &Rc<str>, old: &Value, new: &Value, diff: &mut Diff) -> bool {
    let (Value::Record(a), Value::Record(b)) = (old, new) else { return false };
    let unchanged_note = match (a.get("note"), b.get("note")) {
        (Some(a), Some(b)) => a.same(b),
        (None, None) => true,
        _ => false,
    };
    if !unchanged_note || a.len() != b.len() || a.get("value").is_none() || b.get("value").is_none() {
        return false;
    }
    diff.bytes = diff.bytes.saturating_add(new.heap_bytes(&mut diff.seen));
    diff.members.push(Changed { file: file.to_string(), path: path.to_string(), key: key.clone() });
    true
}

/// The lines the changed members are, as (definition, index in its
/// layer's `props`), when both programs define the same things and every
/// changed member is a property line (03 §11) that only its line nodes
/// read: a handler, declaration or structure line is none, and neither is
/// a line the program also lowers elsewhere (`existence.mounted`,
/// `structure.spread`, `structure.screen`, which makes a file a screen).
fn changed_lines(old: &Program, new: &Program, members: &[Changed]) -> Option<Vec<(DefId, usize)>> {
    if old.defs.len() != new.defs.len()
        || old.files.len() != new.files.len()
        || old.files.iter().zip(&new.files).any(|(a, b)| a.kind != b.kind || a.path != b.path)
        || old.screens != new.screens
        || old.entry != new.entry
    {
        return None;
    }
    let mut out = Vec::new();
    for changed in members {
        let def = new.defs.iter().find(|d| {
            *d.path == *changed.path
                && new.file(d.file).is_some_and(|f| f.package.is_none() && *f.path == *changed.file)
        })?;
        let before = old.def(def.id)?;
        if before.path != def.path || old.file_path(def.id) != new.file_path(def.id) {
            return None;
        }
        let keys = |d: &Def| d.layer.props.iter().map(|l| l.key.clone()).collect::<Vec<_>>();
        let same = |a: &Option<Value>, b: &Option<Value>| match (a, b) {
            (Some(a), Some(b)) => a.same(b),
            (None, None) => true,
            _ => false,
        };
        if keys(before) != keys(def)
            || before.leaves != def.leaves
            || !same(&before.layer.mounted, &def.layer.mounted)
            || !same(&before.layer.spread, &def.layer.spread)
        {
            return None;
        }
        let index = def.layer.props.iter().position(|line| line.key == changed.key)?;
        out.push((def.id, index));
    }
    Some(out)
}

/// `examples(document, root)` (05 §15.9): the names of the root's examples
/// in the order written, `none` for an unnamed one, and the bytes of
/// canonical text compiled for them as `expand` counts them. A root without
/// examples, or whose `structure.example` line has a check error and so
/// drops out of the compiled program (08 §11.1 item 1), has one unnamed
/// example.
pub(crate) fn examples(document: &Value, root: &str) -> EvalResult<(Value, u64)> {
    let (compiled, bytes) = compile(document)?;
    let program = &compiled.program;
    let def = root_def(program, root)?;
    let names: Vec<Value> = match program.def(def).map(|d| d.examples.as_slice()) {
        Some(examples) if !examples.is_empty() => examples
            .iter()
            .map(|e| e.name.as_ref().map_or(Value::None, |name| Value::Symbol(name.clone())))
            .collect(),
        _ => vec![Value::None],
    };
    Ok((Value::list(names), bytes))
}

/// The example of `def` that `scope.example` names (08 §9.1 item 1): `none`
/// is the main one, the first written, if the root has examples; a name
/// the root has no example for is R7005.
fn example(
    program: &Program,
    def: crate::compile::DefId,
    root: &str,
    name: &Value,
) -> EvalResult<Option<crate::compile::Example>> {
    let examples = program.def(def).map_or(&[][..], |d| d.examples.as_slice());
    match name {
        Value::Symbol(name) => examples
            .iter()
            .find(|e| e.name.as_deref() == Some(&**name))
            .cloned()
            .map(Some)
            .ok_or_else(|| EvalError::new("R7005", format!("`{root}` has no example `{name}`."))),
        _ => Ok(examples.first().cloned()),
    }
}

/// Puts the drawn example's `states` and `forced` under the scope's own
/// (08 §9.1 item 1): a key the scope gives, in `forced` an (id, path)
/// pair, wins. The example's paths (03 §6 item 6) become full runtime
/// identities under `root`, the root's identity with its example step;
/// paths outside its written subtree, including template internals, are
/// left out (03 §6 items 6–7). The values are constants and are evaluated
/// at the root's copy, `site`.
pub(crate) fn example_scope(cx: &mut Cx<'_>, g: &mut G, site: Site, name: &str, root: &str) {
    let Some(example) = cx.w.canvas.as_ref().and_then(|c| c.example.clone()) else { return };
    let Some(def) = cx.w.site_def(site) else { return };
    let program = cx.w.program.clone();
    let origin = cx.w.site_origin(site);
    let absolute = |path: &str| -> Option<String> {
        let rest = path.strip_prefix(name)?;
        (rest.is_empty() || rest.starts_with('/') || rest.starts_with('@')).then(|| format!("{root}{rest}"))
    };
    let mut evaluated = |cx: &mut Cx<'_>, field: &str, value: &Option<Value>| -> Option<Rc<Record>> {
        match props::eval_at(cx, g, site, value.as_ref()?) {
            Ok(Value::Record(record)) => Some(record),
            Ok(_) => None,
            Err(error) => {
                let message = format!("The example's `{field}` failed: {}", error.message);
                cx.w.report(error.code, message, Some(origin.clone()));
                None
            }
        }
    };
    let states = evaluated(cx, "states", &example.states);
    let forced = evaluated(cx, "forced", &example.forced);
    let Some(canvas) = cx.w.canvas.as_mut() else { return };
    for (key, value) in states.iter().flat_map(|r| r.iter()) {
        let Some((path, member)) = key.split_once('@') else { continue };
        let Some(local) = member.strip_prefix("state.local:$").and_then(crate::syntax::identity::unescape)
        else {
            continue;
        };
        let Some(thing) = example_thing(&program, def, path) else { continue };
        if !thing.layer.locals.iter().any(|entry| entry.name.as_ref() == local.as_str()) {
            continue;
        }
        if let Some(key) = absolute(key)
            && !canvas.example_states.contains_key(key.as_str())
        {
            canvas.example_states.insert(Rc::from(key), (thing.id, value.clone()));
        }
    }
    for (key, readouts) in forced.iter().flat_map(|r| r.iter()) {
        if &**key != "*" && example_thing(&program, def, key).is_none() {
            continue;
        }
        let Some(key) = (if &**key == "*" { Some(key.to_string()) } else { absolute(key) }) else { continue };
        let Value::Record(readouts) = readouts else { continue };
        let mut entry =
            as_record(canvas.forced.get(&key).unwrap_or(&Value::None)).cloned().unwrap_or_else(Record::new);
        for (path, value) in readouts.iter() {
            if entry.get(path).is_none() {
                entry.insert(path.clone(), value.clone());
            }
        }
        canvas.forced.insert(Rc::from(key), Value::record(entry));
    }
}

/// Resolves only definitions written under the example's root. A copy
/// key is required exactly on repeated things; its value depends on data.
fn example_thing<'p>(program: &'p Program, root: DefId, path: &str) -> Option<&'p Def> {
    let mut thing = program.def(root)?;
    for (index, step) in path.split('/').enumerate() {
        let (name, keyed) = step.split_once('[').map_or((step, false), |(name, _)| (name, true));
        if index != 0 {
            thing = thing.children.iter().filter_map(|id| program.def(*id)).find(|def| &*def.name == name)?;
        }
        if &*thing.name != name || thing.repeat.is_some() != keyed {
            return None;
        }
    }
    Some(thing)
}

/// An independent page thing by canonical source identity.
fn root_def(program: &Program, root: &str) -> EvalResult<crate::compile::DefId> {
    program.roots.get(root).copied().ok_or_else(|| {
        EvalError::new("R7005", format!("`{root}` is not a top-level thing identity of the document."))
    })
}

fn field(record: &Value, name: &str) -> Value {
    match record {
        Value::Record(r) => r.get(name).cloned().unwrap_or(Value::None),
        _ => Value::None,
    }
}

fn as_record(value: &Value) -> Option<&Record> {
    match value {
        Value::Record(r) => Some(r),
        _ => None,
    }
}

/// The scope as a `desen::Scope` (08 §9.2); one that does not fit is R7006,
/// as a failed cast of the argument would be.
fn read_scope(scope: &Value) -> EvalResult<Value> {
    let types = crate::check::engine_types();
    let ty = Type::Named(TypeName::engine("Scope"));
    evaluate::convert(scope.clone(), &ty, &types)
        .map_err(|_| EvalError::new("R7006", "The scope does not fit `desen::Scope`."))
}

/// Named parts and their bytes.
#[cfg(test)]
pub(crate) type Parts = Vec<(&'static str, usize)>;

/// The parts of the compiled `document`'s weight, and what letting each
/// part go gives back to the allocator, the caches emptied first.
#[cfg(test)]
pub(crate) fn compiled_parts(document: &Value) -> (Parts, Parts) {
    let (compiled, _) = compile(document).unwrap_or_else(|error| panic!("{error:?}"));
    clear_cache();
    crate::check::clear_cache();
    crate::editor::clear_cache();
    let mut parts = Vec::new();
    compiled.parts(&mut |name, bytes| parts.push((name, bytes)));
    let freed = |before: isize| usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    let before = desen_counting_allocator::held();
    let Ok(Compiled { program, diagnostics, bytes: _ }) = Rc::try_unwrap(compiled) else {
        panic!("something else holds the compiled document")
    };
    let compiled = freed(before);
    let before = desen_counting_allocator::held();
    let Ok(program) = Rc::try_unwrap(program) else { panic!("something else holds the program") };
    let program_box = freed(before);
    let before = desen_counting_allocator::held();
    drop(program);
    let program = freed(before);
    assert_eq!(Rc::strong_count(&diagnostics), 1, "something else holds the diagnostics");
    let before = desen_counting_allocator::held();
    drop(diagnostics);
    let diagnostics = freed(before);
    (
        parts,
        vec![
            ("compiled", compiled),
            ("program box", program_box),
            ("program", program),
            ("diagnostics", diagnostics),
        ],
    )
}

/// Puts `spare` in `field`'s place and lets what it held go: what the
/// allocator gets back. `spare` is made before the measurement starts.
#[cfg(test)]
pub(crate) fn let_go<T>(field: &mut T, spare: T) -> usize {
    let before = desen_counting_allocator::held();
    drop(std::mem::replace(field, spare));
    usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0)
}

#[cfg(test)]
impl Drawing {
    /// Lets the part `name` of its own weight (`own_parts`) go alone: what
    /// the allocator gets back. Its slot in the list cannot go alone; what
    /// the allocator gives a list of one drawing is given instead.
    fn let_part_go(&mut self, name: &str) -> usize {
        match name {
            "drawing" => drawing_slot(),
            "key" => {
                let environment = self.key.environment.clone();
                let_go(&mut self.key.root, Rc::from(""))
                    + let_go(&mut self.key.scope, Value::None)
                    + let_go(&mut self.key.environment, environment)
            }
            "graph" => let_go(&mut self.runtime.g, G::default()),
            "node" => let_go(&mut self.node, Value::None),
            "opened" => {
                let spare = Opened {
                    entries: Vec::new(),
                    roots: Vec::new(),
                    properties: Vec::new(),
                    nodes: Vec::new(),
                };
                let_go(&mut self.opened, spare)
            }
            "mounted" => let_go(&mut self.mounted, BTreeSet::new()),
            "reads" => let_go(&mut self.reads, Vec::new()),
            "handles" => let_go(&mut self.handles, Vec::new()),
            "lists" => {
                let_go(&mut self.released, Vec::new())
                    + let_go(&mut self.released_tops, WordSet::default())
                    + let_go(&mut self.anchors, WordSet::default())
            }
            // Its values alone: the list that holds them is `lists`.
            "released" => {
                let before = desen_counting_allocator::held();
                self.released.drain(..).for_each(drop);
                usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0)
            }
            name => self.runtime.w.let_part_go(name),
        }
    }
}

/// Fits `drawings` as the engine of `rt` fits its own, and gives them
/// back.
#[cfg(test)]
pub(crate) fn fit_in_engine(drawings: Drawings, rt: &mut Runtime) -> Drawings {
    let own = std::mem::replace(&mut rt.w.drawings, drawings);
    rt.w.fit_drawings(&mut rt.g);
    std::mem::replace(&mut rt.w.drawings, own)
}

/// What the allocator gives a list of one kept drawing.
#[cfg(test)]
pub(crate) fn drawing_slot() -> usize {
    let before = desen_counting_allocator::held();
    let list = Vec::<Drawing>::with_capacity(1);
    let allocated = usize::try_from(desen_counting_allocator::held() - before).unwrap_or(0);
    drop(list);
    allocated
}

/// The compiled document, from the cache when the same document was
/// compiled before; the bytes of its canonical files when it was not.
fn compile(document: &Value) -> EvalResult<(Rc<Compiled>, u64)> {
    // A record is immutable. Reusing that exact input needs neither a
    // second conversion nor canonical printing just to find the cache.
    if let Value::Record(input) = document
        && let Some(found) = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let at = cache
                .iter()
                .position(|entry| matches!(&entry.input, Value::Record(value) if Rc::ptr_eq(value, input)))?;
            let entry = cache.remove(at);
            let found = entry.compiled.clone();
            cache.insert(0, entry);
            Some(found)
        })
    {
        return Ok((found, 0));
    }
    // Raw inputs may contain ignored fields beyond the value depth limit.
    // Leave those to the existing conversion without recursively comparing them.
    // Complete inputs also preserve dependency files and record order.
    let bounded = !crate::syntax::normal::depth_exceeds(document, crate::eval::limits::VALUE_NESTING);
    if bounded
        && let Some(found) = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let at = cache.iter().position(|entry| entry.input.same(document))?;
            let mut entry = cache.remove(at);
            let found = entry.compiled.clone();
            entry.input = document.clone();
            cache.insert(0, entry);
            Some(found)
        })
    {
        return Ok((found, 0));
    }
    let written = match written_value(document) {
        Ok(written) => written,
        Err(Unfit::Unprintable) => {
            return Err(EvalError::new("R7005", "The document has a node with no normal form (D6204)."));
        }
        Err(Unfit::Type(place)) => {
            return Err(EvalError::new(
                "R7006",
                format!("The document does not fit `desen::Package`: {place}."),
            ));
        }
    };
    // An editor check already prepared these exact canonical files. Its
    // normalized nodes still own the static facts used to lower the program.
    enum CheckedFiles {
        Checked(Rc<crate::check::Checked>),
        Printed(crate::syntax::lines::Printed),
    }
    let context = crate::check::document_context(document, &written.files);
    let prepared = if bounded { crate::check::prepared_context(&written.package, &context) } else { None };
    let (mut hash, bytes, files) = match prepared {
        Some(prepared) => (prepared.prefix, prepared.bytes, CheckedFiles::Checked(prepared.checked)),
        None => {
            #[cfg(test)]
            COMPILE_PRINTS.with(|count| count.set(count.get() + 1));
            let printed = crate::syntax::lines::print_package(&written.package).ok_or_else(|| {
                EvalError::new("R7005", "The document has a node with no normal form (D6204).")
            })?;
            let (hash, bytes) = crate::check::canonical_hash(
                printed
                    .files
                    .iter()
                    .map(|(path, text)| (path.as_str(), crate::check::text_digest(text), text.len())),
            );
            (hash, bytes, CheckedFiles::Printed(printed))
        }
    };
    // Vendored files are part of what compiles (dependencies' templates).
    for (path, content) in written
        .files
        .iter()
        .filter(|(path, _)| path.starts_with("packages/") || path.starts_with("embedded/"))
    {
        let data: &[u8] = match content {
            crate::syntax::document::Content::Text(text) => text.as_bytes(),
            crate::syntax::document::Content::File(file) => file
                .bytes()
                .ok_or_else(|| EvalError::new("R7303", "A vendored file has no available bytes."))?,
        };
        for part in [path.as_bytes(), &[1], data, &[0]] {
            hash.update(part);
        }
    }
    let key = hash.finish();
    if let Some(found) = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache.iter().position(|entry| entry.key == key && entry.document == written.package)?;
        let mut entry = cache.remove(at);
        let found = entry.compiled.clone();
        entry.input = document.clone();
        cache.insert(0, entry);
        Some(found)
    }) {
        return Ok((found, 0));
    }
    let checked = match files {
        CheckedFiles::Checked(checked) => checked,
        CheckedFiles::Printed(printed) => {
            crate::check::checked_typed_with(&written.package, &printed, &context)
        }
    };
    let diagnostics = checked.diagnostics.clone();
    let dependencies = dependencies(&written.files);
    let program = Rc::new(if diagnostics.iter().all(|d| d.severity != crate::diag::Severity::Error) {
        Program::for_checked_canvas(&checked, &dependencies, &context)
    } else {
        let sanitized = crate::compile::faulty::sanitize(&written.package, &diagnostics);
        Program::for_canvas_in(&sanitized, &dependencies, &context)
    });
    let compiled = Rc::new(Compiled { program, diagnostics, bytes: std::cell::OnceCell::new() });
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.insert(
            0,
            Cached {
                input: document.clone(),
                key,
                document: written.package.clone(),
                compiled: compiled.clone(),
            },
        );
        cache.truncate(CACHE_SIZE);
    });
    Ok((compiled, bytes))
}

/// Immutable vendored bytes are authoritative on a cold and warm compile.
/// A Vendored.document is derived editor data and never feeds lowering.
fn dependencies(
    files: &[(String, crate::syntax::document::Content)],
) -> Vec<(String, crate::syntax::document::Package)> {
    let files = files
        .iter()
        .filter(|(path, _)| path.starts_with("packages/") || path.starts_with("embedded/"))
        .cloned()
        .collect();
    let folder = crate::syntax::read_folder(files, &[]);
    crate::runtime::library_sources::dependency_packages(&folder)
}

/// A node of the opened tree before it is a value.
struct Entry {
    id: Rc<str>,
    def: crate::compile::DefId,
    thing: Option<ThingRef>,
    children: Vec<usize>,
}

/// Lists the opened occurrences before any property evaluation can change them.
fn tree_entries(cx: &Cx<'_>, root: SlotId) -> (Vec<Entry>, Vec<usize>) {
    #[cfg(test)]
    if OWNED_TREE.with(std::cell::Cell::get) {
        return owned_entries(cx, root);
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut roots = Vec::new();
    let mut stack: Vec<(SlotId, usize, Option<usize>)> = Vec::new();
    let copies = cx.w.slot(root).map_or(0, |s| s.copies.len());
    stack.extend((0..copies).rev().map(|i| (root, i, None)));
    while let Some((slot_id, index, parent)) = stack.pop() {
        let Some(slot) = cx.w.slot(slot_id) else { continue };
        let Some(copy) = slot.copies.get(index).and_then(|c| cx.w.copy(*c)) else { continue };
        let at = entries.len();
        let thing = copy.thing.filter(|r| cx.w.is_mounted(*r));
        let id = match thing {
            Some(r) => cx.w.thing(r).map_or_else(|| Rc::from(""), |t| t.identity.clone()),
            None => mount::identity_of(cx, slot, &copy.key, slot.def),
        };
        entries.push(Entry { id, def: slot.def, thing: copy.thing, children: Vec::new() });
        if let Some(parent) = parent.and_then(|p| entries.get_mut(p)) {
            parent.children.push(at);
        } else {
            roots.push(at);
        }
        if let Some(t) = thing.and_then(|r| cx.w.thing(r)) {
            for &child in t.children.iter().rev() {
                let copies = cx.w.slot(child).map_or(0, |s| s.copies.len());
                stack.extend((0..copies).rev().map(|i| (child, i, Some(at))));
            }
        }
    }
    (entries, roots)
}

#[cfg(test)]
fn owned_entries(cx: &Cx<'_>, root: SlotId) -> (Vec<Entry>, Vec<usize>) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut roots = Vec::new();
    // (slot, copy index, parent entry): an explicit stack, as deep trees go.
    let mut stack: Vec<(SlotId, usize, Option<usize>)> = Vec::new();
    let copies_of = |cx: &Cx<'_>, slot: SlotId| {
        cx.w.slot(slot)
            .map(|s| {
                count_tree_clones(0, s.copies.len());
                s.copies.clone()
            })
            .unwrap_or_default()
    };
    for (i, _) in copies_of(cx, root).iter().enumerate().rev() {
        stack.push((root, i, None));
    }
    while let Some((slot_id, index, parent)) = stack.pop() {
        let Some(original) = cx.w.slot(slot_id) else { continue };
        count_tree_clones(0, original.copies.len());
        let slot = original.clone();
        let Some(original) = slot.copies.get(index).and_then(|c| cx.w.copy(*c)) else { continue };
        count_tree_clones(1, original.params.len());
        let copy = original.clone();
        let at = entries.len();
        let (id, children) = match copy.thing.filter(|r| cx.w.is_mounted(*r)) {
            Some(r) => {
                let t = cx.w.thing(r).map(|t| {
                    count_tree_clones(2, t.children.len());
                    (t.identity.clone(), t.children.clone())
                });
                let (id, slots) = t.unwrap_or_else(|| (Rc::from(""), Vec::new()));
                (id, slots)
            }
            None => (mount::identity_of(cx, &slot, &copy.key, slot.def), Vec::new()),
        };
        entries.push(Entry { id, def: slot.def, thing: copy.thing, children: Vec::new() });
        if let Some(parent) = parent.and_then(|p| entries.get_mut(p)) {
            parent.children.push(at);
        } else {
            roots.push(at);
        }
        for child in children.iter().rev() {
            for (i, _) in copies_of(cx, *child).iter().enumerate().rev() {
                stack.push((*child, i, Some(at)));
            }
        }
    }
    (entries, roots)
}

/// The canvas tree of a root slot (08 §9.1 item 2), kept by occurrence so
/// an update reads again only the things that may have changed: every
/// copy of every slot, mounted or not, in tree pre-order, each with its
/// properties and its node, whose value holds its subtree.
struct Opened {
    entries: Vec<Entry>,
    roots: Vec<usize>,
    properties: Vec<Value>,
    nodes: Vec<Value>,
}

impl Opened {
    /// About how many heap bytes the opened tree's tables hold, each shared
    /// part once in `seen`.
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let tables = self.entries.capacity() * size_of::<Entry>()
            + self.roots.capacity() * size_of::<usize>()
            + (self.properties.capacity() + self.nodes.capacity()) * size_of::<Value>();
        let entries: usize = self
            .entries
            .iter()
            .map(|entry| entry.children.capacity() * size_of::<usize>() + Value::text_bytes(&entry.id, seen))
            .sum();
        let values: usize =
            self.properties.iter().chain(self.nodes.iter()).map(|value| value.heap_bytes(seen)).sum();
        tables + entries + values
    }

    /// The roots' nodes, as `expand` returns them.
    fn value(&self) -> Value {
        Value::list(self.roots.iter().filter_map(|&root| self.nodes.get(root).cloned()).collect())
    }
}

/// Opens the canvas tree of a root slot.
fn open(cx: &mut Cx<'_>, g: &mut G, root: SlotId, checked: &[Diagnostic]) -> Opened {
    let (entries, roots) = tree_entries(cx, root);
    // Properties first: evaluating them reports the runtime diagnostics.
    let properties: Vec<Value> = entries
        .iter()
        .map(|e| match e.thing.filter(|r| cx.w.is_mounted(*r)) {
            Some(r) => properties(cx, g, r),
            None => Value::record(Record::new()),
        })
        .collect();
    let by_id: BTreeMap<Rc<str>, usize> =
        entries.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    let mut runtime: Vec<Vec<Diagnostic>> = entries.iter().map(|_| Vec::new()).collect();
    for d in std::mem::take(&mut cx.w.diagnostics) {
        let at = owner(&by_id, d.identity.as_deref().unwrap_or(""));
        if let Some(list) = runtime.get_mut(at) {
            list.push(d);
        }
    }
    let mut opened = Opened { entries, roots, properties, nodes: Vec::new() };
    opened.nodes = vec![Value::None; opened.entries.len()];
    for i in (0..opened.entries.len()).rev() {
        let node = node(cx, &opened, i, checked, runtime.get(i).map_or(&[][..], Vec::as_slice));
        if let Some(slot) = opened.nodes.get_mut(i) {
            *slot = node;
        }
    }
    opened
}

/// Reads again what may have changed in an opened tree whose structure
/// stayed: a thing's properties come from its line and spread nodes
/// (03 §11), so one whose nodes were all current before anything was read
/// again reads as before. Which things those are is settled first: reading
/// a thing can compute another's stale node (`@child.x`), and nothing an
/// update reads writes, so a node current then stays current, and every
/// node that computes again belongs to a thing read again. A node is made
/// again only when its properties, a child node or the check diagnostics
/// changed; every other node is the one it was. A kept drawing has no
/// runtime diagnostic, and an update that reports is not kept.
fn refresh(
    cx: &mut Cx<'_>,
    g: &mut G,
    opened: &mut Opened,
    checked: &[Diagnostic],
    checked_same: bool,
    invalidated: bool,
    seen: &mut WordSet<usize>,
) -> Rebuilt {
    let stale: Vec<Option<ThingRef>> = opened
        .entries
        .iter()
        .map(|entry| {
            let r = entry.thing.filter(|r| cx.w.is_mounted(*r))?;
            let t = cx.w.thing(r)?;
            (invalidated || t.lines.values().chain(t.spreads.values()).any(|&node| g.is_stale(node)))
                .then_some(r)
        })
        .collect();
    let mut changed = vec![!checked_same || invalidated; opened.entries.len()];
    let mut rebuilt = Rebuilt::default();
    let mut read_again = vec![false; opened.entries.len()];
    for (i, r) in stale.into_iter().enumerate() {
        let Some(r) = r else { continue };
        let read = properties(cx, g, r);
        if let Some(kept) = opened.properties.get_mut(i)
            && !kept.same(&read)
        {
            rebuilt.released.push(std::mem::replace(kept, read));
            if let Some(flag) = changed.get_mut(i) {
                *flag = true;
            }
            if let Some(flag) = read_again.get_mut(i) {
                *flag = true;
            }
        }
    }
    for i in (0..opened.entries.len()).rev() {
        let child_changed =
            opened.entries.get(i).is_some_and(|e| e.children.iter().any(|&c| changed.get(c) == Some(&true)));
        if !child_changed && changed.get(i) != Some(&true) {
            continue;
        }
        let node = node(cx, opened, i, checked, &[]);
        // Properties read before are held already.
        if read_again.get(i) != Some(&true)
            && let Some(at) = opened.properties.get(i).and_then(Value::allocation)
        {
            seen.insert(at);
        }
        rebuilt.made = rebuilt.made.saturating_add(node_bytes(&node, seen));
        if let Some(slot) = opened.nodes.get_mut(i) {
            rebuilt.released.push(std::mem::replace(slot, node));
        }
        if let Some(flag) = changed.get_mut(i) {
            *flag = true;
        }
    }
    rebuilt
}

/// About how many bytes the nodes an update made anew hold, and what they
/// replaced: the earlier nodes and properties.
#[derive(Default)]
struct Rebuilt {
    made: usize,
    released: Vec<Value>,
}

/// About how many bytes a `desen::CanvasNode` holds itself and `seen` has
/// not counted: its record and properties, without its children's nodes,
/// which are counted as nodes of their own.
fn node_bytes(node: &Value, seen: &mut WordSet<usize>) -> usize {
    if let Value::Record(record) = node
        && let Some(Value::List(children)) = record.get("children")
    {
        for child in children.iter() {
            seen.extend(child.allocation());
        }
    }
    node.heap_bytes(seen)
}

/// The `desen::CanvasNode` of an entry, with its children's nodes.
fn node(cx: &Cx<'_>, opened: &Opened, i: usize, checked: &[Diagnostic], runtime: &[Diagnostic]) -> Value {
    let program = &cx.w.program;
    let Some(entry) = opened.entries.get(i) else { return Value::None };
    let def = program.def(entry.def);
    let source = program.source_identity(entry.def);
    let children: Vec<Value> = entry.children.iter().filter_map(|c| opened.nodes.get(*c).cloned()).collect();
    let own = checked.iter().filter(|d| {
        d.identity.as_deref().is_some_and(|id| {
            id == source || id.strip_prefix(source.as_str()).is_some_and(|rest| rest.starts_with('@'))
        })
    });
    let diagnostics: Vec<Value> = own.chain(runtime).map(diagnostic_value).collect();
    let mounted = entry.thing.is_some_and(|r| cx.w.is_mounted(r));
    record(vec![
        ("id", Value::text(&entry.id)),
        ("source", Value::text(&source)),
        ("name", Value::text(def.map_or("", |d| &d.name))),
        ("template", def.and_then(|d| d.instance.as_deref()).map_or(Value::None, Value::text)),
        ("mounted", Value::Boolean(mounted)),
        ("properties", opened.properties.get(i).cloned().unwrap_or(Value::None)),
        ("children", Value::list(children)),
        ("diagnostics", Value::list(diagnostics)),
    ])
}

/// The node a runtime diagnostic belongs to: the one with its identity, or
/// else the nearest one above it (a `structure.each` source reports at the
/// thing's identity without a copy key), or else the root.
fn owner(by_id: &BTreeMap<Rc<str>, usize>, identity: &str) -> usize {
    let mut at = identity;
    loop {
        if let Some(i) = by_id.get(at) {
            return *i;
        }
        match at.rfind('/') {
            Some(cut) => at = &at[..cut],
            None => return 0,
        }
    }
}

/// Paths whose effect reaches past the thing's own drawing and never enter
/// `properties` (08 §9.2 item 2), with `existence.mounted`, which `mounted`
/// carries, and the `structure.*` paths.
fn canvas_inert(path: &str) -> bool {
    const PREFIXES: [&str; 6] = [
        "system.",
        "navigation.",
        "motion.",
        "interaction.focus.",
        "accessibility.live-region.",
        "structure.",
    ];
    PREFIXES.iter().any(|p| path.starts_with(p))
        || path == "content.embedded"
        || path.starts_with("content.embedded.")
        || matches!(
            path,
            "accessibility.semantics.modal"
                | "content.video.playing"
                | "content.audio.playing"
                | "existence.mounted"
        )
}

/// A mounted thing's `properties` (08 §9.2 item 1): every leaf and mode
/// group a source writes, by path, with its resolved value.
fn properties(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) -> Value {
    #[cfg(test)]
    PROPERTY_READS.with(|n| n.set(n.get() + 1));
    // The nodes read for the thing's node are what it is made of.
    let outer = g.note_direct_reads();
    let properties = read_properties(cx, g, r);
    let roots = g.direct_reads(outer);
    if let Some(canvas) = cx.w.canvas.as_mut() {
        canvas.roots.insert(r, roots);
    }
    properties
}

fn read_properties(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) -> Value {
    let program = cx.w.program.clone();
    let Some(def) = cx.w.thing(r).and_then(|t| program.def(t.def)) else {
        return Value::record(Record::new());
    };
    let origin = cx.w.thing_origin(r);
    let mut out = Record::new();
    for &leaf in def.leaves.leaves() {
        if canvas_inert(leaf.path()) || def.leaves.of(leaf).is_empty() {
            continue;
        }
        let Some(value) = props::assigned(cx, g, r, leaf, true) else { continue };
        match plain(cx, &value) {
            Some(value) => out.insert(Rc::from(leaf.path()), value),
            None => cx.w.report(
                "R7015",
                format!("`{}` holds an `expr` value, which the canvas does not take.", leaf.path()),
                origin.clone(),
            ),
        }
    }
    Value::record(out)
}

/// A value as `properties` holds it: a thing as its node's `id`; `None` for
/// a value holding an `expr` (08 §9.1 item 4).
fn plain(cx: &Cx<'_>, value: &Value) -> Option<Value> {
    Some(match value {
        Value::Expr(_) => return None,
        Value::Thing(r) => cx.w.thing(*r).map_or(Value::None, |t| Value::text(&t.identity)),
        Value::List(items) => {
            Value::list(items.iter().map(|item| plain(cx, item)).collect::<Option<Vec<_>>>()?)
        }
        Value::Record(fields) => {
            let mut out = Record::new();
            for (key, item) in fields.iter() {
                out.insert(key.clone(), plain(cx, item)?);
            }
            Value::record(out)
        }
        other => other.clone(),
    })
}

/// A `data.binding` source on the canvas (08 §9.1 item 3): `value` from
/// `scope.data`, else the sample's `value` or first page, else the empty
/// value; `status` from `scope.statuses`, else `ready` or `empty` by the
/// value; the sample's `error` while the status is `error`; `more`,
/// `reloading` and `paging` false. The arguments are evaluated in the
/// source's scope and sample expressions read them as `$arguments`
/// (04 §9 item 5); delays are ignored.
pub(crate) fn source(cx: &mut Cx<'_>, g: &mut G, site: Site, index: usize) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let decl =
        cx.w.site_def(site)
            .and_then(|d| program.def(d))
            .and_then(|d| d.layer.sources.get(index))
            .ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?;
    let name = decl.member.clone().unwrap_or_else(|| Rc::from(""));
    let member = program.data.get(&name);
    let result = member.map_or(Type::Any, |m| m.result.clone());
    let unfolded = program.types.unfold(&result);
    let empty = match unfolded {
        Type::List(_) => Value::list(Vec::new()),
        Type::Map(_) => Value::record(Record::new()),
        _ => Value::None,
    };
    let fields = crate::eval::source_record(&unfolded);
    let finish = |value: Value, status: &str, error: Value| {
        let out = record(vec![
            ("value", value),
            ("status", Value::symbol(status)),
            ("error", error),
            ("more", Value::Boolean(false)),
            ("reloading", Value::Boolean(false)),
            ("paging", Value::Boolean(false)),
        ]);
        evaluate::convert(out, &fields, &program.types)
    };
    let Some(member) = member.filter(|_| !decl.unloaded) else {
        return finish(empty, "empty", Value::None);
    };
    let mut arguments = Record::new();
    for (param, _) in &member.params {
        let value = match decl.args.iter().find(|(n, _)| n == param) {
            Some((_, e)) => props::eval_at(cx, g, site, e)?,
            None => Value::None,
        };
        arguments.insert(param.clone(), value);
    }
    let arguments = Value::record(arguments);
    let origin = cx.w.site_origin(site);
    let value_type = match &fields {
        Type::Record(f) => f.first().map_or(Type::Any, |f| f.ty.clone()),
        _ => Type::Any,
    };
    let canvas = cx.w.canvas.as_ref();
    let given = canvas.and_then(|c| c.data.get(&name).cloned());
    let status = canvas.and_then(|c| match c.statuses.get(&name) {
        Some(Value::Symbol(s)) if matches!(&**s, "empty" | "loading" | "ready" | "error") => Some(s.clone()),
        _ => None,
    });
    let sample = program.samples.get(&name).cloned().unwrap_or_default();
    let option = |key: &str| sample.iter().find(|(k, _)| &**k == key).map(|(_, v)| v.clone());
    let mut value = None;
    if let Some(given) = given {
        match evaluate::convert(given, &value_type, &program.types) {
            Ok(v) => value = Some(v),
            Err(error) => cx.w.report(
                error.code,
                format!("The `scope.data` value of `{name}` does not fit its source: {}", error.message),
                Some(origin.clone()),
            ),
        }
    }
    if value.is_none() {
        let from_sample = match (option("value"), option("pages")) {
            (Some(v), _) => Some(sample_value(cx, g, site, &arguments, &v)?),
            (None, Some(pages)) => match sample_value(cx, g, site, &arguments, &pages)? {
                Value::List(pages) => pages.first().cloned(),
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = from_sample {
            value = Some(evaluate::convert(v, &value_type, &program.types)?);
        }
    }
    let value = value.unwrap_or(empty);
    let status: Rc<str> = status.unwrap_or_else(|| {
        let is_empty = match &value {
            Value::None => true,
            Value::List(items) => items.is_empty(),
            Value::Record(fields) => fields.iter().next().is_none(),
            _ => false,
        };
        Rc::from(if is_empty { "empty" } else { "ready" })
    });
    let error = if &*status == "error" {
        match option("error") {
            Some(e) => sample_value(cx, g, site, &arguments, &e)?,
            None => record(vec![("kind", Value::symbol("unknown")), ("message", Value::text(""))]),
        }
    } else {
        Value::None
    };
    finish(value, &status, error)
}

/// A sample option's value with `$arguments` bound (04 §9 item 5).
fn sample_value(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    arguments: &Value,
    value: &Value,
) -> EvalResult<Value> {
    let mut locals = Locals::new();
    locals.bind(Rc::from("arguments"), arguments.clone());
    let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
    evaluate::value(value, &mut locals, &mut scope)
}

impl Drawings {
    /// Only the real future handle ownership is semantic. Drawing cache
    /// entries, addresses, capacities and replacement order are not.
    #[cfg(test)]
    pub(crate) fn oracle_handles(&self) -> super::oracle::OracleValue {
        use super::oracle::{sequence, uint};
        let ids: std::collections::BTreeSet<_> =
            self.kept.iter().flat_map(|d| d.handles.iter().copied()).collect();
        sequence(ids.into_iter().map(uint))
    }
}
