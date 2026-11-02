//! Runtime data sources (04 §5): ordinary declaration cells and eager
//! argument nodes. Transport ids come from the shared request ledger;
//! replacing a tuple/reloading detaches the previous id before sending.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use desen_frame::{Request, Response, ResponsePart};

use super::scope::Cx;
use super::world::{Effect, G, NodeKind, Site};
use crate::base::bytes::Count;
use crate::binding::{Failure, ResponseBody};
use crate::eval::{EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::types::Type;
use crate::value::{Record, SourceRef, Value};

#[derive(Debug, Clone)]
struct Source {
    authorization: super::authorization::Snapshot,
    site: Site,
    arguments: NodeId,
    member: Rc<str>,
    empty: Value,
    tuple: Option<Value>,
    base: bool,
    base_value: Value,
    base_status: Rc<str>,
    optimistic: super::optimistic::Store,
    captured: Rc<BTreeSet<u64>>,
    attached: bool,
    request: Option<u64>,
    sent: bool,
    body: Rc<RefCell<ResponseBody>>,
    cells: u64,
    position: crate::binding::PagePosition,
    page_edge: Option<bool>,
    page_measurement: Option<super::PaginationMeasurement>,
    blocked_measurements: Rc<BTreeMap<Option<crate::value::ThingRef>, super::PaginationMeasurement>>,
}

#[derive(Debug)]
enum Undo {
    Reference(NodeId, Option<SourceRef>),
    Source(NodeId, Option<Box<Source>>),
    Flight(u64, Option<NodeId>),
    Cancel(u64, bool),
    Reload(NodeId, bool),
    Load(NodeId, bool),
}

#[derive(Debug, Default)]
pub(crate) struct Sources {
    owner: Rc<()>,
    references: BTreeMap<NodeId, SourceRef>,
    entries: BTreeMap<NodeId, Source>,
    flights: BTreeMap<u64, NodeId>,
    dirty: BTreeSet<NodeId>,
    written: BTreeSet<NodeId>,
    cancelled: BTreeSet<u64>,
    rejected: BTreeSet<NodeId>,
    reloads: BTreeSet<NodeId>,
    loads: BTreeSet<NodeId>,
    task_changes: BTreeSet<NodeId>,
    undo: Vec<Undo>,
}

impl Sources {
    /// Borrow the registered capability; inspection creates no reference owner.
    #[cfg(test)]
    pub(crate) fn borrowed_reference(&self, node: NodeId) -> Option<&SourceRef> {
        self.references.get(&node)
    }

    pub(crate) fn is_foreign(&self, source: &SourceRef) -> bool {
        !source.belongs_to(&self.owner)
    }

    /// The same owner/generation registration test used by language reads.
    pub(crate) fn checked_node(&self, source: &SourceRef) -> EvalResult<NodeId> {
        let node = source.node();
        if self.is_foreign(source) || !self.references.get(&node).is_some_and(|actual| actual == source) {
            return Err(EvalError::new("R7011", "The source belongs to another runtime or is detached."));
        }
        Ok(node)
    }

    /// Native declaration provenance, never a guessed name or transport id.
    pub(crate) fn declaration(&self, world: &super::world::World, node: NodeId) -> Option<(Site, usize)> {
        if let Some(source) = self.entries.get(&node) {
            if let Some(NodeKind::DataArguments { cell, site, index }) = world.nodes.get(&source.arguments)
                && *cell == node
                && *site == source.site
            {
                return Some((*site, *index));
            }
            return None;
        }
        match world.nodes.get(&node) {
            Some(NodeKind::DataSource { thing, layer, index }) => Some((Site::Thing(*thing, *layer), *index)),
            _ => None,
        }
    }
    pub(crate) fn reference(&self, node: NodeId) -> Option<SourceRef> {
        self.references.get(&node).cloned()
    }
    pub(crate) fn register(&mut self, node: NodeId, result: Type) {
        let reference = SourceRef::new(self.owner.clone(), node, result);
        let before = self.references.insert(node, reference);
        self.undo.push(Undo::Reference(node, before));
    }
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.references.remove(&node);
    }

    pub(crate) fn checkpoint(&self) -> usize {
        self.undo.len()
    }
    pub(crate) fn begin_task(&mut self) {
        self.task_changes.clear();
    }

    pub(crate) fn rollback(&mut self, at: usize) {
        while self.undo.len() > at {
            let Some(undo) = self.undo.pop() else { break };
            match undo {
                Undo::Reference(cell, Some(reference)) => {
                    self.references.insert(cell, reference);
                }
                Undo::Reference(cell, None) => {
                    self.references.remove(&cell);
                }
                Undo::Source(cell, Some(source)) => {
                    self.entries.insert(cell, *source);
                    self.dirty.insert(cell);
                    self.written.insert(cell);
                }
                Undo::Source(cell, None) => {
                    self.entries.remove(&cell);
                    self.dirty.remove(&cell);
                    self.written.remove(&cell);
                    self.reloads.remove(&cell);
                    self.loads.remove(&cell);
                }
                Undo::Flight(id, Some(cell)) => {
                    self.flights.insert(id, cell);
                }
                Undo::Flight(id, None) => {
                    self.flights.remove(&id);
                }
                Undo::Cancel(id, true) => {
                    self.cancelled.insert(id);
                }
                Undo::Cancel(id, false) => {
                    self.cancelled.remove(&id);
                }
                Undo::Reload(cell, true) => {
                    self.reloads.insert(cell);
                }
                Undo::Reload(cell, false) => {
                    self.reloads.remove(&cell);
                }
                Undo::Load(cell, true) => {
                    self.loads.insert(cell);
                }
                Undo::Load(cell, false) => {
                    self.loads.remove(&cell);
                }
            }
        }
    }

    pub(crate) fn commit(&mut self) {
        self.undo.clear();
        self.cancelled.clear();
        self.written.clear();
    }

    pub(crate) fn changed(&mut self, cell: NodeId) {
        self.dirty.insert(cell);
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.references.is_empty()
            && self.entries.is_empty()
            && self.flights.is_empty()
            && self.undo.is_empty()
            && self.reloads.is_empty()
            && self.loads.is_empty()
    }

    pub(crate) fn pending(&self) -> bool {
        !self.dirty.is_empty() || !self.rejected.is_empty() || !self.reloads.is_empty()
    }
    pub(crate) fn owns(&self, id: u64) -> bool {
        self.flights.contains_key(&id)
    }
    pub(crate) fn contains(&self, cell: NodeId) -> bool {
        self.entries.get(&cell).is_some_and(|s| s.attached)
    }
    pub(crate) fn cancelled(&self, id: u64) -> bool {
        self.cancelled.contains(&id)
    }

    pub(crate) fn sent(&mut self, id: u64) -> bool {
        let Some(cell) = self.flights.get(&id).copied() else { return false };
        let Some(source) = self.entries.get(&cell).filter(|s| s.attached && s.request == Some(id)).cloned()
        else {
            return false;
        };
        self.undo.push(Undo::Source(cell, Some(Box::new(source))));
        let Some(entry) = self.entries.get_mut(&cell) else { return false };
        entry.sent = true;
        true
    }

    fn remember(&mut self, cell: NodeId) {
        self.undo.push(Undo::Source(cell, self.entries.get(&cell).cloned().map(Box::new)));
    }

    fn flight(&mut self, id: u64, cell: Option<NodeId>) {
        let before = match cell {
            Some(cell) => self.flights.insert(id, cell),
            None => self.flights.remove(&id),
        };
        self.undo.push(Undo::Flight(id, before));
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        fn retained(source: &Source, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
            let body = if seen.insert(Rc::as_ptr(&source.body) as usize) {
                2 * size_of::<usize>()
                    + size_of::<RefCell<ResponseBody>>()
                    + source.body.borrow().heap_bytes()
            } else {
                0
            };
            source.authorization.heap_bytes(seen)
                + body
                + source.empty.heap_bytes(seen)
                + source.base_value.heap_bytes(seen)
                + source.optimistic.heap_bytes(seen)
                + if seen.insert(Rc::as_ptr(&source.captured) as usize) {
                    2 * size_of::<usize>()
                        + size_of::<BTreeSet<u64>>()
                        + Count::Most.set(source.captured.len(), size_of::<u64>())
                } else {
                    0
                }
                + if seen.insert(Rc::as_ptr(&source.blocked_measurements) as usize) {
                    2 * size_of::<usize>()
                        + size_of::<BTreeMap<Option<crate::value::ThingRef>, super::PaginationMeasurement>>()
                        + Count::Most.map(
                            source.blocked_measurements.len(),
                            size_of::<Option<crate::value::ThingRef>>(),
                            size_of::<super::PaginationMeasurement>(),
                        )
                } else {
                    0
                }
                + source.tuple.as_ref().map_or(0, |value| value.heap_bytes(seen))
                + Value::Text(source.member.clone()).heap_bytes(seen)
        }
        let mut seen = crate::base::hash::WordSet::default();
        let entries = self.entries.values().map(|source| retained(source, &mut seen)).sum::<usize>();
        let journal = self
            .undo
            .iter()
            .filter_map(|undo| match undo {
                Undo::Source(_, Some(source)) => Some(source.as_ref()),
                _ => None,
            })
            .map(|source| size_of::<Source>() + retained(source, &mut seen))
            .sum::<usize>();
        Count::Most.map(self.references.len(), size_of::<NodeId>(), size_of::<SourceRef>())
            + self
                .references
                .values()
                .map(|reference| Value::Source(reference.clone()).heap_bytes(&mut seen))
                .sum::<usize>()
            + self
                .undo
                .iter()
                .filter_map(|undo| match undo {
                    Undo::Reference(_, Some(reference)) => Some(reference),
                    _ => None,
                })
                .map(|reference| Value::Source(reference.clone()).heap_bytes(&mut seen))
                .sum::<usize>()
            + if seen.insert(Rc::as_ptr(&self.owner) as usize) { 2 * size_of::<usize>() } else { 0 }
            + Count::Most.map(self.entries.len(), size_of::<NodeId>(), size_of::<Source>())
            + Count::Most.map(self.flights.len(), size_of::<u64>(), size_of::<NodeId>())
            + Count::Most.set(
                self.dirty.len()
                    + self.written.len()
                    + self.rejected.len()
                    + self.reloads.len()
                    + self.loads.len()
                    + self.task_changes.len(),
                size_of::<NodeId>(),
            )
            + Count::Most.set(self.cancelled.len(), size_of::<u64>())
            + self.undo.capacity() * size_of::<Undo>()
            + entries
            + journal
    }
}

/// Registers the capability from the actual mounted declaration and its
/// native cell or canvas-derived node, without changing either data path.
pub(crate) fn register(cx: &mut Cx<'_>, node: NodeId, site: Site, index: usize) {
    let result =
        cx.w.site_def(site)
            .and_then(|def| cx.w.program.def(def))
            .and_then(|def| def.layer.sources.get(index))
            .and_then(|source| source.member.as_ref())
            .and_then(|member| cx.w.program.data.get(member))
            .map_or(Type::Any, |member| member.result.clone());
    cx.w.requests.sources.register(node, result);
}

fn checked_node(cx: &Cx<'_>, source: &SourceRef) -> EvalResult<NodeId> {
    cx.w.requests.sources.checked_node(source)
}

pub(crate) fn fields(cx: &mut Cx<'_>, g: &mut G, source: &SourceRef) -> EvalResult<Value> {
    let node = checked_node(cx, source)?;
    cx.read(g, node)
}

pub(crate) fn field(cx: &mut Cx<'_>, g: &mut G, source: &SourceRef, name: &str) -> EvalResult<Value> {
    let node = checked_node(cx, source)?;
    let (value, ticket) = g.read_deferred(node, cx).map_err(super::scope::read_error)?;
    let key: Rc<str> = Rc::from(name);
    if let Some(ticket) = ticket {
        g.refine(ticket, &value, Some(key.clone()), cx);
    }
    Ok(crate::eval::select::read(&value, &crate::eval::select::Step::Field(key)))
}

fn record_fields(value: Value, status: &str, error: Value, reloading: bool) -> Record {
    [
        (Rc::from("value"), value),
        (Rc::from("status"), Value::symbol(status)),
        (Rc::from("error"), error),
        (Rc::from("more"), Value::Boolean(false)),
        (Rc::from("reloading"), Value::Boolean(reloading)),
        (Rc::from("paging"), Value::Boolean(false)),
    ]
    .into_iter()
    .collect()
}

fn record(value: Value, status: &str, error: Value, reloading: bool) -> Value {
    Value::record(record_fields(value, status, error, reloading))
}

fn empty(value: &Value) -> bool {
    match value {
        Value::None => true,
        Value::List(items) => items.is_empty(),
        Value::Record(fields) => fields.is_empty(),
        _ => false,
    }
}

fn write(cx: &mut Cx<'_>, g: &mut G, cell: NodeId, value: Value) {
    cx.w.requests.sources.written.insert(cell);
    g.write(cell, value);
}

fn key_field(cx: &Cx<'_>, source: &Source) -> Option<Rc<str>> {
    let program = &cx.w.program;
    let result = &program.data.get(&source.member)?.result;
    let Type::List(mut element) = program.types.unfold(result) else { return None };
    for _ in 0..=crate::layout::MAX_DEPTH {
        let named = program.types.resolve(&element)?;
        if named.key.is_some() {
            return named.key.clone();
        }
        element = Box::new(named.definition.clone());
    }
    None
}

pub(crate) fn record_type(w: &super::world::World, cell: NodeId) -> Option<Type> {
    let source = w.requests.sources.entries.get(&cell)?;
    let result = &w.program.data.get(&source.member)?.result;
    Some(crate::eval::source_record(&w.program.types.unfold(result)))
}

fn visible(cx: &Cx<'_>, source: &Source) -> EvalResult<Value> {
    let tuple = source.tuple.as_ref().unwrap_or(&Value::None);
    source.optimistic.visible(tuple, &source.base_value, key_field(cx, source).as_deref())
}

fn publish(cx: &mut Cx<'_>, g: &mut G, cell: NodeId, mut fields: Record) -> EvalResult<()> {
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return Ok(()) };
    let value = visible(cx, &source)?;
    let status = match (&*source.base_status, empty(&value)) {
        ("loading" | "empty", false) => "ready",
        ("ready", true) => "empty",
        (status, _) => status,
    };
    fields.insert("value".into(), value);
    fields.insert("status".into(), Value::symbol(status));
    write(cx, g, cell, Value::record(fields));
    Ok(())
}

pub(crate) fn rewrite(
    cx: &mut Cx<'_>,
    g: &mut G,
    cell: NodeId,
    value: Value,
    renamed: Option<(Value, Value)>,
) -> EvalResult<()> {
    let source =
        cx.w.requests
            .sources
            .entries
            .get(&cell)
            .cloned()
            .ok_or_else(|| EvalError::new("R7011", "The source is detached."))?;
    let field = key_field(cx, &source);
    let tuple = source.tuple.as_ref().unwrap_or(&Value::None);
    let task = cx.w.task.as_ref().map_or(0, |task| task.seq);
    let Value::Record(fields) = cx.read(g, cell)? else {
        return Err(EvalError::new("R7011", "The source cell is missing."));
    };
    // A nested keyed-list rename is not a rename of this source list's
    // root item. Validate the actual before/after key movement first.
    let has_key = |value: &Value, field: &str, key: &Value| matches!(value, Value::List(items) if items.iter().any(|item| matches!(item, Value::Record(record) if record.get(field) == Some(key))));
    let renamed = renamed.filter(|(from, to)| {
        field.as_deref().is_some_and(|field| {
            let Some(before) = fields.get("value") else { return false };
            has_key(before, field, from)
                && !has_key(before, field, to)
                && !has_key(&value, field, from)
                && has_key(&value, field, to)
        })
    });
    let mut optimistic = source.optimistic.clone();
    optimistic.write(
        tuple,
        &source.base_value,
        &value,
        field.as_deref(),
        task,
        renamed.as_ref().map(|(from, to)| (from, to)),
    )?;
    cx.w.requests.sources.remember(cell);
    if let Some(source) = cx.w.requests.sources.entries.get_mut(&cell) {
        source.optimistic = optimistic;
    }
    cx.w.requests.sources.task_changes.insert(cell);
    publish(cx, g, cell, (*fields).clone())
}

fn queue_load(cx: &mut Cx<'_>, cell: NodeId, queued: bool) {
    let loads = &mut cx.w.requests.sources.loads;
    let before = if queued { loads.insert(cell) } else { loads.remove(&cell) };
    cx.w.requests.sources.undo.push(Undo::Load(cell, if queued { !before } else { before }));
}

pub(crate) fn bind_task(w: &mut super::world::World) {
    let Some(task) = w.task.as_ref() else { return };
    let sequence = task.seq;
    let handles = w.requests.invoked.clone();
    let active = w.requests.pending_ids();
    if handles.is_empty() {
        return;
    }
    let changes = w.requests.sources.task_changes.iter().copied().collect::<Vec<_>>();
    for cell in changes {
        if let Some(source) = w.requests.sources.entries.get_mut(&cell) {
            source.optimistic.prune(|id| active.contains(&id));
            source.optimistic.bind(sequence, &handles);
        }
    }
}

pub(crate) fn loads_ready(w: &super::world::World) -> bool {
    w.requests.sources.loads.iter().any(|cell| {
        w.requests.sources.entries.get(cell).is_some_and(|source| {
            source.attached
                && source.tuple.as_ref().is_some_and(|tuple| {
                    !tuple.is_none() && !source.optimistic.blocked(tuple, |id| w.requests.pending_id(id))
                })
        })
    })
}

pub(crate) fn flush_loads(cx: &mut Cx<'_>, g: &mut G) {
    let cells =
        cx.w.requests
            .sources
            .loads
            .iter()
            .copied()
            .filter(|cell| {
                cx.w.requests.sources.entries.get(cell).is_some_and(|source| {
                    source.attached
                        && source.tuple.as_ref().is_some_and(|tuple| {
                            !tuple.is_none()
                                && !source.optimistic.blocked(tuple, |id| cx.w.requests.pending_id(id))
                        })
                })
            })
            .collect::<Vec<_>>();
    for cell in cells {
        start_load(cx, g, cell);
    }
}

/// The state cell is installed before local defaults, just like the
/// existing canvas source declaration. Only the argument node is derived.
pub(crate) fn install(cx: &mut Cx<'_>, g: &mut G, site: Site, index: usize) -> NodeId {
    let program = cx.w.program.clone();
    let declaration =
        cx.w.site_def(site).and_then(|d| program.def(d)).and_then(|d| d.layer.sources.get(index));
    let member = declaration.and_then(|d| d.member.clone()).unwrap_or_else(|| Rc::from(""));
    let result = program.data.get(&member).map_or(Type::Any, |m| program.types.unfold(&m.result));
    let empty = match result {
        Type::List(_) => Value::list(Vec::new()),
        Type::Map(_) => Value::record(Record::new()),
        _ => Value::None,
    };
    let unloaded = declaration.is_none_or(|d| d.unloaded);
    let initial_status: Rc<str> = Rc::from(if unloaded { "empty" } else { "loading" });
    let cell = g.cell(record(empty.clone(), &initial_status, Value::None, false));
    let arguments = cx.derived(g, NodeKind::DataArguments { cell, site, index });
    g.set_eager(arguments, true);
    let sources = &mut cx.w.requests.sources;
    sources.remember(cell);
    sources.entries.insert(
        cell,
        Source {
            authorization: Default::default(),
            site,
            arguments,
            member,
            empty: empty.clone(),
            tuple: None,
            base: false,
            base_value: empty.clone(),
            base_status: initial_status,
            optimistic: Default::default(),
            captured: Rc::new(BTreeSet::new()),
            attached: true,
            request: None,
            sent: false,
            body: Rc::new(RefCell::new(ResponseBody::new())),
            cells: 0,
            position: crate::binding::PagePosition::Start,
            page_edge: None,
            page_measurement: None,
            blocked_measurements: Rc::new(BTreeMap::new()),
        },
    );
    sources.dirty.insert(cell);
    sources.written.insert(cell);
    cell
}

/// Uses the compiler's existing SourceDecl and normal evaluator; no
/// second grammar, parser or declaration model is introduced.
pub(crate) fn arguments(cx: &mut Cx<'_>, g: &mut G, site: Site, index: usize) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let decl =
        cx.w.site_def(site)
            .and_then(|d| program.def(d))
            .and_then(|d| d.layer.sources.get(index))
            .ok_or_else(|| EvalError::new("R7011", "The source is not mounted."))?;
    let Some(member) = decl.member.as_ref().and_then(|m| program.data.get(m)).filter(|_| !decl.unloaded)
    else {
        return Ok(Value::None);
    };
    let mut values = Record::new();
    for (name, ty) in &member.params {
        let value = match decl.args.iter().find(|(n, _)| n == name) {
            Some((_, value)) => super::props::eval_at(cx, g, site, value)?,
            None => Value::None,
        };
        if value.is_none() && !program.types.unfold(ty).is_optional() {
            return Ok(Value::None);
        }
        values.insert(name.clone(), value);
    }
    Ok(Value::record(values))
}

fn cancel(cx: &mut Cx<'_>, cell: NodeId) {
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return };
    let Some(id) = source.request else { return };
    let sources = &mut cx.w.requests.sources;
    sources.remember(cell);
    sources.flight(id, None);
    let Some(entry) = sources.entries.get_mut(&cell) else { return };
    entry.request = None;
    entry.sent = false;
    entry.authorization = Default::default();
    entry.body = Rc::new(RefCell::new(ResponseBody::new()));
    let sampled = cx.w.requests.samples.as_mut().is_some_and(|samples| samples.cancel(id));
    if source.sent && !sampled {
        let sources = &mut cx.w.requests.sources;
        let before = sources.cancelled.contains(&id);
        sources.undo.push(Undo::Cancel(id, before));
        sources.cancelled.insert(id);
        if let Some(task) = cx.w.task.as_mut() {
            task.effects.push(Effect::Request(Request::HttpCancel { id }));
        }
    }
}

fn fail(cx: &mut Cx<'_>, g: &mut G, cell: NodeId, failure: Failure) {
    let origin = cx.w.requests.sources.entries.get(&cell).map(|source| cx.w.site_origin(source.site));
    let error = failure.error_value();
    fail_value(cx, g, cell, error);
    if let Some(diagnostic) = failure.diagnostic {
        cx.w.report(diagnostic.code, diagnostic.message, origin);
    }
}

fn fail_value(cx: &mut Cx<'_>, g: &mut G, cell: NodeId, error: Value) {
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return };
    cx.w.requests.sources.remember(cell);
    if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell)
        && !entry.base
    {
        entry.base_status = Rc::from("error");
    }
    let mut fields = match cx.read(g, cell) {
        Ok(Value::Record(fields)) => (*fields).clone(),
        _ => Record::new(),
    };
    fields.insert("error".into(), error);
    fields.insert("reloading".into(), Value::Boolean(false));
    fields.insert("paging".into(), Value::Boolean(false));
    if let Err(error) = publish(cx, g, cell, fields) {
        cx.w.report(error.code, error.message, Some(cx.w.site_origin(source.site)));
    }
}

fn load(cx: &mut Cx<'_>, g: &mut G, cell: NodeId, tuple: Value, reload: bool) {
    cancel(cx, cell);
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return };
    cx.w.requests.sources.remember(cell);
    if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) {
        if source.tuple.as_ref().is_none_or(Value::is_none) {
            entry.optimistic.move_gated(&tuple);
        }
        entry.tuple = Some(tuple.clone());
        if !reload {
            entry.base = false;
            entry.base_value = entry.empty.clone();
            entry.base_status = Rc::from(if tuple.is_none() { "empty" } else { "loading" });
        }
        entry.position = crate::binding::PagePosition::Start;
        entry.page_edge = None;
        entry.page_measurement = None;
        entry.blocked_measurements = Rc::new(BTreeMap::new());
        entry.captured = Rc::new(BTreeSet::new());
    }
    let mut fields = if reload && source.base {
        match cx.read(g, cell) {
            Ok(Value::Record(fields)) => (*fields).clone(),
            _ => Record::new(),
        }
    } else {
        let Value::Record(fields) =
            record(source.empty, if tuple.is_none() { "empty" } else { "loading" }, Value::None, false)
        else {
            return;
        };
        (*fields).clone()
    };
    fields.insert("reloading".into(), Value::Boolean(reload && source.base));
    fields.insert("paging".into(), Value::Boolean(false));
    if let Err(error) = publish(cx, g, cell, fields) {
        fail(cx, g, cell, Failure::engine("shape", error.code, error.message));
    }
    queue_load(cx, cell, !tuple.is_none());
}

enum Transport {
    Http(crate::binding::HttpRequest),
    Sample(super::samples::Plan),
}

fn prepare_request(
    cx: &mut Cx<'_>,
    g: &mut G,
    source: &Source,
    arguments: &Record,
    position: &crate::binding::PagePosition,
) -> Result<Transport, Failure> {
    if cx.w.requests.samples.is_some() {
        let member =
            cx.w.requests
                .adapter
                .as_ref()
                .and_then(|adapter| adapter.contract().member(&source.member))
                .cloned()
                .ok_or_else(|| {
                    Failure::engine("unbound", "R7302", "The sample member is not declared.".into())
                })?;
        return super::samples::prepare(cx, g, source.site, &member, arguments, position)
            .map(Transport::Sample)
            .map_err(|error| Failure::engine("shape", error.code, error.message));
    }
    let adapter = cx.w.requests.adapter.as_ref().ok_or_else(|| {
        Failure::engine("unbound", "R7302", format!("`{}` has no data binding.", source.member))
    })?;
    if matches!(position, crate::binding::PagePosition::Start) {
        adapter.request(&source.member, arguments.entries())
    } else {
        adapter.page_request(&source.member, arguments.entries(), position)
    }
    .map(Transport::Http)
}

fn send_request(cx: &mut Cx<'_>, cell: NodeId, transport: Transport) -> u64 {
    let id = cx.w.requests.allocate_id();
    let authorization = match &transport {
        Transport::Http(request) => {
            cx.w.requests.authorization.capture(request.credentials.iter().map(|header| header.slot.as_str()))
        }
        Transport::Sample(_) => Default::default(),
    };
    let sources = &mut cx.w.requests.sources;
    sources.remember(cell);
    if let Some(source) = sources.entries.get_mut(&cell) {
        source.request = Some(id);
        source.sent = false;
        source.authorization = authorization;
    }
    sources.flight(id, Some(cell));
    match transport {
        Transport::Http(request) => {
            if let Some(task) = cx.w.task.as_mut() {
                task.effects.push(Effect::Request(super::requests::http_request(id, request)));
            }
        }
        Transport::Sample(plan) => {
            if let Some(samples) = cx.w.requests.samples.as_mut() {
                samples.insert(id, plan);
            }
        }
    }
    id
}

fn start_load(cx: &mut Cx<'_>, g: &mut G, cell: NodeId) {
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return };
    let Some(Value::Record(args)) = source.tuple.as_ref() else {
        queue_load(cx, cell, false);
        return;
    };
    let tuple = Value::Record(args.clone());
    let captured = source.optimistic.capture(&tuple, |id| cx.w.requests.pending_id(id));
    queue_load(cx, cell, false);
    match prepare_request(cx, g, &source, args, &crate::binding::PagePosition::Start) {
        Ok(transport) => {
            send_request(cx, cell, transport);
            if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) {
                entry.captured = Rc::new(captured);
            }
        }
        Err(failure) => fail(cx, g, cell, failure),
    }
}

pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    let rejected = std::mem::take(&mut cx.w.requests.sources.rejected);
    for cell in rejected {
        let source = cx.w.requests.sources.entries.get(&cell).cloned();
        cancel(cx, cell);
        if let Some(source) = source.filter(|source| source.page_edge.is_some()) {
            cx.w.requests.sources.remember(cell);
            if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) {
                if let Some(measurement) = source.page_measurement {
                    Rc::make_mut(&mut entry.blocked_measurements).insert(measurement.scroller, measurement);
                }
                entry.page_edge = None;
            }
        }
        fail(
            cx,
            g,
            cell,
            Failure::engine("shape", "R7301", "The source result exceeds the live state limit.".to_string()),
        );
    }
    let reloads = std::mem::take(&mut cx.w.requests.sources.reloads);
    for cell in &reloads {
        cx.w.requests.sources.undo.push(Undo::Reload(*cell, true));
    }
    let mut dirty = std::mem::take(&mut cx.w.requests.sources.dirty);
    dirty.extend(&reloads);
    for cell in dirty {
        let Some(source) = cx.w.requests.sources.entries.get(&cell).filter(|s| s.attached).cloned() else {
            continue;
        };
        match cx.read(g, source.arguments) {
            Ok(tuple) if source.tuple.as_ref().is_none_or(|old| old != &tuple) => {
                load(cx, g, cell, tuple, false)
            }
            Ok(tuple) if reloads.contains(&cell) && !tuple.is_none() => load(cx, g, cell, tuple, true),
            Ok(_) => {}
            Err(error) => {
                cancel(cx, cell);
                fail(cx, g, cell, Failure::engine("shape", error.code, error.message));
            }
        }
    }
}

pub(crate) fn reload(cx: &mut Cx<'_>, _g: &mut G, cell: NodeId) -> EvalResult<()> {
    if !cx.w.requests.sources.entries.get(&cell).is_some_and(|s| s.attached) {
        return Err(EvalError::new("R7006", "Reload needs a data source."));
    }
    let sources = &mut cx.w.requests.sources;
    let before = sources.reloads.contains(&cell);
    sources.undo.push(Undo::Reload(cell, before));
    sources.reloads.insert(cell);
    Ok(())
}

pub(crate) fn refresh(cx: &mut Cx<'_>, g: &mut G, members: &[Rc<str>]) {
    let cells =
        cx.w.requests
            .sources
            .entries
            .iter()
            .filter(|(_, s)| s.attached && members.contains(&s.member))
            .map(|(cell, _)| *cell)
            .collect::<Vec<_>>();
    for cell in cells {
        let _ = reload(cx, g, cell);
    }
}

/// Engine supplies actual scroller offset/size after authored layout.
/// A failed page retries only when either measurement changes (D4).
/// `start` is the authored pagination edge, never a component setting.
pub(crate) fn page(
    cx: &mut Cx<'_>,
    g: &mut G,
    cell: NodeId,
    start: bool,
    measurement: super::PaginationMeasurement,
) -> EvalResult<()> {
    if !measurement.offset.x.is_finite()
        || !measurement.offset.y.is_finite()
        || !measurement.size.width.is_finite()
        || !measurement.size.height.is_finite()
        || measurement.size.width < 0.0
        || measurement.size.height < 0.0
    {
        return Err(EvalError::new("R7006", "Pagination needs settled finite scroller geometry."));
    }
    // A long-lived source cannot retain retry guards of retired scrollers.
    let retired =
        cx.w.requests
            .sources
            .entries
            .get(&cell)
            .map(|source| {
                source
                    .blocked_measurements
                    .keys()
                    .copied()
                    .filter(|scroller| scroller.is_some_and(|thing| cx.w.thing(thing).is_none()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
    if !retired.is_empty() {
        cx.w.requests.sources.remember(cell);
        if let Some(source) = cx.w.requests.sources.entries.get_mut(&cell) {
            for scroller in retired {
                Rc::make_mut(&mut source.blocked_measurements).remove(&scroller);
            }
        }
    }
    let Some(source) = cx.w.requests.sources.entries.get(&cell).filter(|s| s.attached).cloned() else {
        return Err(EvalError::new("R7006", "Pagination needs a data source."));
    };
    if source.request.is_some()
        || cx.w.requests.sources.loads.contains(&cell)
        || !source.base
        || source.blocked_measurements.get(&measurement.scroller) == Some(&measurement)
    {
        return Ok(());
    }
    let Value::Record(fields) = cx.read(g, cell)? else {
        return Ok(());
    };
    if fields.get("more") != Some(&Value::Boolean(true))
        || fields.get("reloading") == Some(&Value::Boolean(true))
        || fields.get("status") == Some(&Value::symbol("loading"))
    {
        return Ok(());
    }
    let Some(Value::Record(args)) = &source.tuple else {
        return Ok(());
    };
    let request = prepare_request(cx, g, &source, args, &source.position);
    cx.w.requests.sources.remember(cell);
    match request {
        Ok(transport) => {
            send_request(cx, cell, transport);
            if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) {
                entry.page_edge = Some(start);
                entry.page_measurement = Some(measurement);
                entry.body = Rc::new(RefCell::new(ResponseBody::new()));
            }
            let mut fields = (*fields).clone();
            fields.insert("paging".into(), Value::Boolean(true));
            write(cx, g, cell, Value::record(fields));
        }
        Err(failure) => {
            if let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) {
                Rc::make_mut(&mut entry.blocked_measurements).insert(measurement.scroller, measurement);
            }
            fail(cx, g, cell, failure);
        }
    }
    Ok(())
}

pub(crate) fn response(cx: &mut Cx<'_>, g: &mut G, response: &Response) -> bool {
    let Some(cell) = cx.w.requests.sources.flights.get(&response.request).copied() else { return false };
    let Some(source) =
        cx.w.requests
            .sources
            .entries
            .get(&cell)
            .filter(|s| s.attached && s.sent && s.request == Some(response.request))
            .cloned()
    else {
        return true;
    };
    if !cx.w.requests.authorization.current(&source.authorization) {
        cancel(cx, cell);
        return complete(cx, g, cell, response.request, Err(SourceFailure::Adapter(Failure::network())));
    }
    let result = match &response.part {
        ResponsePart::Head { status, .. } => {
            source.body.borrow_mut().head(*status);
            return true;
        }
        ResponsePart::Chunk { bytes } => {
            source.body.borrow_mut().chunk(bytes);
            return true;
        }
        ResponsePart::Progress { .. } => return true,
        ResponsePart::Error { .. } => Err(Failure::network()),
        ResponsePart::End => {
            cx.w.requests
                .adapter
                .as_ref()
                .ok_or_else(Failure::network)
                .and_then(|a| a.finish_page(&source.member, &source.body.borrow(), &source.position))
        }
    };
    complete(cx, g, cell, response.request, result.map_err(SourceFailure::Adapter))
}

enum SourceFailure {
    Adapter(Failure),
    Sample(Value),
}

pub(crate) fn sample_data(
    cx: &mut Cx<'_>,
    g: &mut G,
    request: u64,
    result: Result<crate::binding::PageReply, Value>,
) {
    let Some(cell) = cx.w.requests.sources.flights.get(&request).copied() else { return };
    if !cx
        .w
        .requests
        .sources
        .entries
        .get(&cell)
        .is_some_and(|source| source.attached && source.request == Some(request))
    {
        return;
    }
    complete(cx, g, cell, request, result.map_err(SourceFailure::Sample));
}

fn complete(
    cx: &mut Cx<'_>,
    g: &mut G,
    cell: NodeId,
    request: u64,
    result: Result<crate::binding::PageReply, SourceFailure>,
) -> bool {
    let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { return true };
    cx.w.requests.sources.remember(cell);
    cx.w.requests.sources.flight(request, None);
    {
        let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) else { return true };
        entry.request = None;
        entry.sent = false;
        entry.authorization = Default::default();
        entry.body = Rc::new(RefCell::new(ResponseBody::new()));
    }
    if let Some(txn) = cx.w.txn.as_mut() {
        txn.source_data = Some(cell);
    }
    match result {
        Ok(reply) => {
            let mut value = reply.value;
            let paging = source.page_edge.is_some();
            if let Some(start) = source.page_edge
                && let Value::List(items) = &value
                && let Value::List(old) = &source.base_value
            {
                if old.len().saturating_add(items.len()) > crate::eval::limits::COLLECTION_ENTRIES {
                    let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) else {
                        return true;
                    };
                    if let Some(measurement) = source.page_measurement {
                        Rc::make_mut(&mut entry.blocked_measurements)
                            .insert(measurement.scroller, measurement);
                    }
                    entry.page_edge = None;
                    fail(
                        cx,
                        g,
                        cell,
                        Failure::engine(
                            "shape",
                            "R7301",
                            "The paginated source exceeds the collection entry limit.".to_string(),
                        ),
                    );
                    return true;
                }
                let merged = if start {
                    items.iter().chain(old.iter()).cloned().collect()
                } else {
                    old.iter().chain(items.iter()).cloned().collect()
                };
                value = Value::list(merged);
            }
            let mut after = source.optimistic.clone();
            if !paging && let Some(tuple) = &source.tuple {
                after.completed(tuple, &source.captured);
            }
            let tuple = source.tuple.as_ref().unwrap_or(&Value::None);
            if let Err(error) = after.visible(tuple, &value, key_field(cx, &source).as_deref()) {
                fail(cx, g, cell, Failure::engine("shape", error.code, error.message));
                return true;
            }
            let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) else { return true };
            entry.optimistic = after;
            entry.base = true;
            entry.base_status = Rc::from(if paging || !empty(&value) { "ready" } else { "empty" });
            entry.base_value = value.clone();
            entry.position = reply.next.unwrap_or(crate::binding::PagePosition::Start);
            entry.page_edge = None;
            entry.blocked_measurements = Rc::new(BTreeMap::new());
            let Value::Record(fields) = record(value, "ready", Value::None, false) else { return true };
            let mut fields = (*fields).clone();
            fields.insert("more".into(), Value::Boolean(reply.more));
            if let Err(error) = publish(cx, g, cell, fields) {
                fail(cx, g, cell, Failure::engine("shape", error.code, error.message));
            }
        }
        Err(failure) => {
            if source.page_edge.is_some() {
                let Some(entry) = cx.w.requests.sources.entries.get_mut(&cell) else { return true };
                if let Some(measurement) = source.page_measurement {
                    Rc::make_mut(&mut entry.blocked_measurements).insert(measurement.scroller, measurement);
                }
                entry.page_edge = None;
            }
            match failure {
                SourceFailure::Adapter(failure) => fail(cx, g, cell, failure),
                SourceFailure::Sample(error) => fail_value(cx, g, cell, error),
            }
        }
    }
    true
}

/// Detach during maintenance; free nodes only when that unmount commits.
/// A rollback retains both the old state cell and its argument node.
pub(crate) fn detach(cx: &mut Cx<'_>, cell: NodeId) {
    cancel(cx, cell);
    let sources = &mut cx.w.requests.sources;
    sources.remember(cell);
    if let Some(source) = sources.entries.get_mut(&cell) {
        source.attached = false;
    }
    sources.dirty.remove(&cell);
    sources.task_changes.remove(&cell);
    let before_load = sources.loads.remove(&cell);
    sources.undo.push(Undo::Load(cell, before_load));
    let before = sources.reloads.remove(&cell);
    sources.undo.push(Undo::Reload(cell, before));
    sources.written.insert(cell);
}

pub(crate) fn finish(cx: &mut Cx<'_>, g: &mut G, cell: NodeId) {
    cx.w.requests.sources.forget(cell);
    if let Some(source) = cx.w.requests.sources.entries.remove(&cell) {
        cx.remove_node(g, source.arguments);
        g.remove(cell);
    }
}

pub(crate) fn rejected(cx: &mut Cx<'_>, cell: NodeId) {
    cx.w.requests.sources.rejected.insert(cell);
}

pub(crate) struct LiveChange {
    pub removed: u64,
    pub added: u64,
    counts: Vec<(NodeId, u64)>,
}
pub(crate) fn live_change(cx: &mut Cx<'_>, _g: &mut G) -> LiveChange {
    let mut change = LiveChange { removed: 0, added: 0, counts: Vec::new() };
    let cells = cx.w.requests.sources.written.iter().copied().collect::<Vec<_>>();
    let program = cx.w.program.clone();
    for cell in cells {
        let Some(source) = cx.w.requests.sources.entries.get(&cell).cloned() else { continue };
        let count = if source.attached {
            let result = program.data.get(&source.member).map_or(Type::Any, |member| member.result.clone());
            super::transaction::count_value(&program.types, &source.base_value, &result)
                .saturating_add(source.optimistic.cells(&program.types, &result))
        } else {
            0
        };
        change.removed = change.removed.saturating_add(source.cells);
        change.added = change.added.saturating_add(count);
        change.counts.push((cell, count));
    }
    change
}
pub(crate) fn commit_live(cx: &mut Cx<'_>, change: LiveChange) {
    for (cell, count) in change.counts {
        if let Some(source) = cx.w.requests.sources.entries.get_mut(&cell) {
            source.cells = count;
        }
    }
}

#[cfg(test)]
impl Sources {
    pub(super) fn oracle_snapshot<'a>(&'a self, o: &super::oracle::Observer<'a>) -> super::OracleValue {
        use super::oracle::*;
        fn measurement(m: &super::PaginationMeasurement, o: &super::oracle::Observer<'_>) -> OracleValue {
            record([
                ("scroller", optional(m.scroller, |r| o.thing_semantic(r))),
                ("offset_x", real(m.offset.x)),
                ("offset_y", real(m.offset.y)),
                ("width", real(m.size.width)),
                ("height", real(m.size.height)),
            ])
        }
        fn source<'a>(s: &'a Source, o: &super::oracle::Observer<'a>) -> OracleValue {
            record([
                ("authorization", s.authorization.oracle_snapshot()),
                ("site", o.site(s.site)),
                ("arguments", o.cell_address(s.arguments)),
                ("member", text(&s.member)),
                ("empty", o.value(&s.empty)),
                ("tuple", optional(s.tuple.as_ref(), |v| o.value(v))),
                ("base", boolean(s.base)),
                ("base_value", o.value(&s.base_value)),
                ("base_status", text(&s.base_status)),
                ("optimistic", s.optimistic.oracle_snapshot(o)),
                ("captured", sequence(s.captured.iter().map(|&id| uint(id)))),
                ("attached", boolean(s.attached)),
                ("request", optional(s.request, uint)),
                ("sent", boolean(s.sent)),
                ("body", s.body.borrow().oracle_snapshot()),
                ("cells", uint(s.cells)),
                ("position", o.page_position(&s.position)),
                ("page_edge", optional(s.page_edge, boolean)),
                ("page_measurement", optional(s.page_measurement.as_ref(), |m| measurement(m, o))),
                (
                    "blocked_measurements",
                    sorted(s.blocked_measurements.iter().map(|(r, m)| {
                        record([
                            ("scroller", optional(*r, |r| o.thing_semantic(r))),
                            ("measurement", measurement(m, o)),
                        ])
                    })),
                ),
            ])
        }
        let nodes =
            |nodes: &std::collections::BTreeSet<NodeId>| sorted(nodes.iter().map(|&n| o.cell_address(n)));
        let undo = sequence(self.undo.iter().map(|entry| match entry {
            Undo::Reference(n, r) => record([
                ("kind", text("reference")),
                ("cell", o.cell_address(*n)),
                ("before", optional(r.as_ref(), |r| o.source(r))),
            ]),
            Undo::Source(n, s) => record([
                ("kind", text("source")),
                ("cell", o.cell_address(*n)),
                ("before", optional(s.as_ref(), |s| source(s, o))),
            ]),
            Undo::Flight(id, n) => record([
                ("kind", text("flight")),
                ("id", uint(*id)),
                ("before", optional(*n, |n| o.cell_address(n))),
            ]),
            Undo::Cancel(id, b) => {
                record([("kind", text("cancel")), ("id", uint(*id)), ("before", boolean(*b))])
            }
            Undo::Reload(n, b) => {
                record([("kind", text("reload")), ("cell", o.cell_address(*n)), ("before", boolean(*b))])
            }
            Undo::Load(n, b) => {
                record([("kind", text("load")), ("cell", o.cell_address(*n)), ("before", boolean(*b))])
            }
        }));
        record([
            (
                "references",
                sorted(
                    self.references
                        .iter()
                        .map(|(&n, r)| record([("cell", o.cell_address(n)), ("reference", o.source(r))])),
                ),
            ),
            (
                "entries",
                sorted(
                    self.entries
                        .iter()
                        .map(|(&n, s)| record([("cell", o.cell_address(n)), ("source", source(s, o))])),
                ),
            ),
            (
                "flights",
                sequence(
                    self.flights
                        .iter()
                        .map(|(&id, &n)| record([("id", uint(id)), ("cell", o.cell_address(n))])),
                ),
            ),
            ("dirty", nodes(&self.dirty)),
            ("written", nodes(&self.written)),
            ("cancelled", sequence(self.cancelled.iter().map(|&id| uint(id)))),
            ("rejected", nodes(&self.rejected)),
            ("reloads", nodes(&self.reloads)),
            ("loads", nodes(&self.loads)),
            ("task_changes", nodes(&self.task_changes)),
            ("undo", undo),
        ])
    }
}
