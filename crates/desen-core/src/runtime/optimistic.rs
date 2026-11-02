//! Tuple-owned optimistic entries (04 §6). Runtime request ids bind entries;
//! operation versions protect writes made after a full load started.

use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use crate::compile::ProgramTypes;
use crate::eval::{EvalError, EvalResult};
use crate::types::Type;
use crate::value::{DeepMap, Value};

/// Deep language equality and hashing ignore memoized depth/reference caches
/// and release queues. Payloads are immutable; runtime references keep their
/// identity while the key retains their `Rc` allocation (05 §7.2).
#[derive(Debug, Clone)]
struct Tuple(Value);
impl PartialEq for Tuple {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for Tuple {}
impl Hash for Tuple {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash_deep(state);
    }
}

#[derive(Debug, Clone)]
enum Operation {
    Whole(Value),
    Remove(Value),
    Replace { key: Value, value: Value },
    Insert { key: Value, value: Value, after: Option<Value> },
}
impl Operation {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Whole(a), Self::Whole(b)) => a.same(b),
            (Self::Remove(a), Self::Remove(b)) => a == b,
            (Self::Replace { key: ak, value: av }, Self::Replace { key: bk, value: bv }) => {
                ak == bk && av.same(bv)
            }
            (
                Self::Insert { key: ak, value: av, after: aa },
                Self::Insert { key: bk, value: bv, after: ba },
            ) => ak == bk && av.same(bv) && aa == ba,
            _ => false,
        }
    }

    fn key(&self) -> Option<&Value> {
        match self {
            Self::Whole(_) => None,
            Self::Remove(key) | Self::Replace { key, .. } | Self::Insert { key, .. } => Some(key),
        }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    version: u64,
    created: u64,
    operation: Operation,
    handles: BTreeSet<u64>,
    changed_task: u64,
}

#[derive(Debug, Clone, Default)]
struct Overlay(Rc<Vec<Entry>>);

/// Sources keep one store and one serial across every argument tuple.
/// Savepoint clones share tuple entries and their immutable language values.
#[derive(Debug, Clone, Default)]
pub(crate) struct Store {
    tuples: Rc<HashMap<Tuple, Overlay, BuildHasherDefault<DefaultHasher>>>,
    serial: u64,
}

fn stamp(serial: &mut u64) -> EvalResult<u64> {
    *serial = serial
        .checked_add(1)
        .ok_or_else(|| EvalError::new("R7008", "The optimistic entry serial is exhausted."))?;
    Ok(*serial)
}
fn key<'a>(value: &'a Value, field: &str) -> EvalResult<&'a Value> {
    match value {
        Value::Record(record) => record.get(field),
        _ => None,
    }
    .ok_or_else(|| EvalError::new("R7301", "A keyed source item has no key field."))
}

impl Store {
    fn overlay(&self, tuple: &Value) -> &[Entry] {
        self.tuples.get(&Tuple(tuple.clone())).map_or(&[], |overlay| &overlay.0)
    }

    pub(crate) fn write(
        &mut self,
        tuple: &Value,
        base: &Value,
        value: &Value,
        field: Option<&str>,
        task: u64,
        renamed: Option<(&Value, &Value)>,
    ) -> EvalResult<()> {
        let old = self.overlay(tuple);
        let operations = match (field, base, value) {
            (Some(field), Value::List(base), Value::List(value)) => keyed_operations(base, value, field)?,
            _ => vec![Operation::Whole(value.clone())],
        };
        let mut previous = DeepMap::with_capacity(old.len());
        #[expect(
            clippy::mutable_key_type,
            reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
        )]
        let mut dependencies = HashMap::with_hasher(BuildHasherDefault::<DefaultHasher>::default());
        for (at, entry) in old.iter().enumerate() {
            if let Some(key) = entry.operation.key() {
                previous.insert_first(key.clone(), at);
                dependencies
                    .entry(Tuple(key.clone()))
                    .or_insert_with(BTreeSet::new)
                    .extend(entry.handles.iter().copied());
            }
        }
        let whole = old.iter().find(|entry| matches!(entry.operation, Operation::Whole(_)));
        let mut serial = self.serial;
        let mut entries = Vec::with_capacity(operations.len());
        for operation in operations {
            let previous_key = operation.key().map(|key| match renamed {
                Some((from, to)) if key == to => from,
                _ => key,
            });
            let prior = previous_key
                .and_then(|key| previous.get(key))
                .and_then(|at| old.get(*at))
                .or_else(|| matches!(operation, Operation::Whole(_)).then_some(whole).flatten());
            if let Some(prior) = prior.filter(|prior| prior.operation.same(&operation)) {
                let mut retained = prior.clone();
                if let Some(handles) = operation.key().and_then(|key| dependencies.get(&Tuple(key.clone()))) {
                    retained.handles.extend(handles.iter().copied());
                }
                entries.push(retained);
                continue;
            }
            let version = stamp(&mut serial)?;
            let mut handles = prior.map_or_else(BTreeSet::new, |prior| prior.handles.clone());
            if let Some(held) = previous_key.and_then(|key| dependencies.get(&Tuple(key.clone()))) {
                handles.extend(held.iter().copied());
            }
            if let Some(held) = operation.key().and_then(|key| dependencies.get(&Tuple(key.clone()))) {
                handles.extend(held.iter().copied());
            }
            if let Some(whole) = whole {
                handles.extend(whole.handles.iter().copied());
            }
            if matches!(operation, Operation::Whole(_)) {
                // Folding entries into a whole value keeps their outstanding
                // action dependencies; replacing representation cannot unlock it.
                handles.extend(old.iter().flat_map(|entry| entry.handles.iter()).copied());
            }
            entries.push(Entry {
                version,
                created: prior.map_or(version, |prior| prior.created),
                operation,
                handles,
                changed_task: task,
            });
        }
        entries.sort_by_key(|entry| entry.created);
        #[expect(
            clippy::mutable_key_type,
            reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
        )]
        let tuples = Rc::make_mut(&mut self.tuples);
        if entries.is_empty() {
            tuples.remove(&Tuple(tuple.clone()));
        } else {
            tuples.insert(Tuple(tuple.clone()), Overlay(Rc::new(entries)));
        }
        if tuples.is_empty() {
            self.tuples = Default::default();
        }
        self.serial = serial;
        Ok(())
    }

    pub(crate) fn visible(&self, tuple: &Value, base: &Value, field: Option<&str>) -> EvalResult<Value> {
        let entries = self.overlay(tuple);
        let base = entries
            .iter()
            .find_map(|entry| match &entry.operation {
                Operation::Whole(value) => Some(value),
                _ => None,
            })
            .unwrap_or(base);
        if entries.is_empty() {
            return Ok(base.clone());
        }
        let (Some(field), Value::List(base)) = (field, base) else { return Ok(base.clone()) };
        apply(base, entries, field)
    }

    pub(crate) fn bind(&mut self, task: u64, handles: &[u64]) {
        if handles.is_empty() {
            return;
        }
        if !self.tuples.values().any(|overlay| overlay.0.iter().any(|entry| entry.changed_task == task)) {
            return;
        }
        #[expect(
            clippy::mutable_key_type,
            reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
        )]
        let tuples = Rc::make_mut(&mut self.tuples);
        for overlay in tuples.values_mut() {
            if !overlay.0.iter().any(|entry| entry.changed_task == task) {
                continue;
            }
            for entry in Rc::make_mut(&mut overlay.0).iter_mut().filter(|entry| entry.changed_task == task) {
                entry.handles.extend(handles.iter().copied());
            }
        }
    }

    pub(crate) fn prune(&mut self, pending: impl Fn(u64) -> bool) {
        if !self
            .tuples
            .values()
            .any(|overlay| overlay.0.iter().any(|entry| entry.handles.iter().any(|id| !pending(*id))))
        {
            return;
        }
        for overlay in Rc::make_mut(&mut self.tuples).values_mut() {
            if !overlay.0.iter().any(|entry| entry.handles.iter().any(|id| !pending(*id))) {
                continue;
            }
            for entry in Rc::make_mut(&mut overlay.0) {
                entry.handles.retain(|id| pending(*id));
            }
        }
    }

    pub(crate) fn blocked(&self, tuple: &Value, pending: impl Fn(u64) -> bool) -> bool {
        self.overlay(tuple).iter().any(|entry| entry.handles.iter().any(|id| pending(*id)))
    }

    pub(crate) fn capture(&self, tuple: &Value, pending: impl Fn(u64) -> bool) -> BTreeSet<u64> {
        self.overlay(tuple)
            .iter()
            .filter(|entry| entry.handles.iter().all(|id| !pending(*id)))
            .map(|entry| entry.version)
            .collect()
    }

    pub(crate) fn completed(&mut self, tuple: &Value, captured: &BTreeSet<u64>) {
        if captured.is_empty() {
            return;
        }
        #[expect(
            clippy::mutable_key_type,
            reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
        )]
        let tuples = Rc::make_mut(&mut self.tuples);
        if let Some(overlay) = tuples.get_mut(&Tuple(tuple.clone())) {
            Rc::make_mut(&mut overlay.0).retain(|entry| !captured.contains(&entry.version));
            if overlay.0.is_empty() {
                tuples.remove(&Tuple(tuple.clone()));
            }
        }
        if tuples.is_empty() {
            self.tuples = Default::default();
        }
    }

    /// A previously gated source transfers all entries to its newly bound
    /// tuple. A whole value from the gated tuple has the specified priority.
    pub(crate) fn move_gated(&mut self, to: &Value) {
        if to.is_none() {
            return;
        }
        #[expect(
            clippy::mutable_key_type,
            reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
        )]
        let tuples = Rc::make_mut(&mut self.tuples);
        let Some(from) = tuples.remove(&Tuple(Value::None)) else { return };
        if from.0.is_empty() {
            return;
        }
        let target = tuples.entry(Tuple(to.clone())).or_default();
        if from.0.iter().any(|entry| matches!(entry.operation, Operation::Whole(_))) {
            *target = from;
        } else {
            let merged = Rc::make_mut(&mut target.0);
            merged.extend(from.0.iter().cloned());
            merged.sort_by_key(|entry| entry.created);
        }
    }

    pub(crate) fn cells(&self, types: &ProgramTypes, result: &Type) -> u64 {
        let element = match types.unfold(result) {
            Type::List(element) => *element,
            _ => Type::Any,
        };
        self.tuples
            .values()
            .flat_map(|overlay| overlay.0.iter())
            .map(|entry| {
                let count = |value: &Value, ty: &Type| super::transaction::count_value(types, value, ty);
                match &entry.operation {
                    Operation::Whole(value) => count(value, result),
                    Operation::Remove(key) => count(key, &Type::Any),
                    Operation::Replace { key, value } => {
                        count(key, &Type::Any).saturating_add(count(value, &element))
                    }
                    Operation::Insert { key, value, after } => count(key, &Type::Any)
                        .saturating_add(count(value, &element))
                        .saturating_add(after.as_ref().map_or(0, |key| count(key, &Type::Any))),
                }
            })
            .fold(0u64, u64::saturating_add)
    }

    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let pointer = Rc::as_ptr(&self.tuples) as usize;
        if !seen.insert(pointer) {
            return 0;
        }
        let mut bytes = 2 * size_of::<usize>()
            + size_of::<HashMap<Tuple, Overlay, BuildHasherDefault<DefaultHasher>>>()
            + crate::base::bytes::Count::Most.table(self.tuples.capacity(), size_of::<(Tuple, Overlay)>());
        for (tuple, overlay) in self.tuples.iter() {
            bytes += tuple.0.heap_bytes(seen);
            if !seen.insert(Rc::as_ptr(&overlay.0) as usize) {
                continue;
            }
            bytes +=
                2 * size_of::<usize>() + size_of::<Vec<Entry>>() + overlay.0.capacity() * size_of::<Entry>();
            for entry in overlay.0.iter() {
                bytes += crate::base::bytes::Count::Most.set(entry.handles.len(), size_of::<u64>());
                bytes += match &entry.operation {
                    Operation::Whole(value) | Operation::Remove(value) => value.heap_bytes(seen),
                    Operation::Replace { key, value } => key.heap_bytes(seen) + value.heap_bytes(seen),
                    Operation::Insert { key, value, after } => {
                        key.heap_bytes(seen)
                            + value.heap_bytes(seen)
                            + after.as_ref().map_or(0, |value| value.heap_bytes(seen))
                    }
                };
            }
        }
        bytes
    }
}

fn keyed_operations(base: &[Value], value: &[Value], field: &str) -> EvalResult<Vec<Operation>> {
    let mut positions = DeepMap::with_capacity(base.len());
    for (index, item) in base.iter().enumerate() {
        if !positions.insert_first(key(item, field)?.clone(), index) {
            return Err(EvalError::new("R7301", "A keyed source base has duplicate keys."));
        }
    }
    let mut values = DeepMap::with_capacity(value.len());
    let mut previous = None;
    let mut reordered = false;
    for (index, item) in value.iter().enumerate() {
        let item_key = key(item, field)?;
        if !values.insert_first(item_key.clone(), index) {
            return Err(EvalError::new("R7002", "The source write makes duplicate keys."));
        }
        if let Some(position) = positions.get(item_key) {
            if previous.is_some_and(|before| before >= *position) {
                reordered = true;
            }
            previous = Some(*position);
        }
    }
    if reordered {
        return Ok(vec![Operation::Whole(Value::list(value.to_vec()))]);
    }
    let mut result = Vec::new();
    for item in base {
        let item_key = key(item, field)?;
        match values.get(item_key).and_then(|index| value.get(*index)) {
            None => result.push(Operation::Remove(item_key.clone())),
            Some(after) if !item.same(after) => {
                result.push(Operation::Replace { key: item_key.clone(), value: after.clone() })
            }
            _ => {}
        }
    }
    for (index, item) in value.iter().enumerate() {
        let item_key = key(item, field)?;
        if positions.get(item_key).is_none() {
            result.push(Operation::Insert {
                key: item_key.clone(),
                value: item.clone(),
                after: index
                    .checked_sub(1)
                    .and_then(|before| value.get(before))
                    .map(|before| key(before, field).cloned())
                    .transpose()?,
            });
        }
    }
    Ok(result)
}

struct Link {
    value: Value,
    previous: Option<usize>,
    next: Option<usize>,
    alive: bool,
}
fn unlink(nodes: &mut [Link], head: &mut Option<usize>, tail: &mut Option<usize>, at: usize) {
    let (previous, next) = (nodes[at].previous, nodes[at].next);
    match previous {
        Some(previous) => nodes[previous].next = next,
        None => *head = next,
    }
    match next {
        Some(next) => nodes[next].previous = previous,
        None => *tail = previous,
    }
    nodes[at].alive = false;
}

/// An inserted anchor is a real dependency even when its older child
/// was created first. Independent entries retain creation order. A cycle
/// from merged tuple entries falls back deterministically to that order.
#[expect(
    clippy::mutable_key_type,
    reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
)]
fn insert_order(
    entries: &[Entry],
    keys: &HashMap<Tuple, usize, BuildHasherDefault<DefaultHasher>>,
    nodes: &[Link],
) -> Vec<usize> {
    let mut inserted = DeepMap::with_capacity(entries.len());
    let mut remaining = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Operation::Insert { key, .. } = &entry.operation {
            inserted.insert_first(key.clone(), index);
            remaining.insert((entry.created, index));
        }
    }
    let mut dependents = vec![Vec::new(); entries.len()];
    let mut waiting = vec![false; entries.len()];
    let mut ready = BTreeSet::new();
    for &(created, index) in &remaining {
        let Operation::Insert { key, after, .. } = &entries[index].operation else { continue };
        let existing = keys.get(&Tuple(key.clone())).is_some_and(|at| nodes[*at].alive);
        let anchor =
            after.as_ref().filter(|key| !keys.get(&Tuple((*key).clone())).is_some_and(|at| nodes[*at].alive));
        let dependency = if existing { None } else { anchor.and_then(|key| inserted.get(key)).copied() };
        if let Some(parent) = dependency.filter(|parent| *parent != index) {
            waiting[index] = true;
            dependents[parent].push(index);
        } else {
            ready.insert((created, index));
        }
    }
    let mut result = Vec::with_capacity(remaining.len());
    while !remaining.is_empty() {
        let Some((created, index)) = ready.pop_first().or_else(|| remaining.first().copied()) else { break };
        if !remaining.remove(&(created, index)) {
            continue;
        }
        result.push(index);
        for child in &dependents[index] {
            if waiting[*child] {
                waiting[*child] = false;
                ready.insert((entries[*child].created, *child));
            }
        }
    }
    result
}

/// Deep-key lookup, stable dependency replay and linked insertion;
/// no repeated Vec::insert shifting for a large optimistic keyed list.
fn apply(base: &[Value], entries: &[Entry], field: &str) -> EvalResult<Value> {
    #[expect(
        clippy::mutable_key_type,
        reason = "Tuple Eq/hash ignore caches and release queues; payloads and retained reference identities are immutable"
    )]
    let mut keys = HashMap::with_capacity_and_hasher(
        base.len() + entries.len(),
        BuildHasherDefault::<DefaultHasher>::default(),
    );
    let mut nodes = Vec::with_capacity(base.len() + entries.len());
    for (index, item) in base.iter().enumerate() {
        if keys.insert(Tuple(key(item, field)?.clone()), index).is_some() {
            return Err(EvalError::new("R7301", "A keyed source base has duplicate keys."));
        }
        nodes.push(Link {
            value: item.clone(),
            previous: index.checked_sub(1),
            next: (index + 1 < base.len()).then_some(index + 1),
            alive: true,
        });
    }
    let mut head = (!nodes.is_empty()).then_some(0);
    let mut tail = nodes.len().checked_sub(1);
    for entry in entries {
        if let Operation::Remove(key) = &entry.operation
            && let Some(at) = keys.get(&Tuple(key.clone())).copied().filter(|at| nodes[*at].alive)
        {
            unlink(&mut nodes, &mut head, &mut tail, at);
        }
    }
    for entry in entries {
        if let Operation::Replace { key, value } = &entry.operation
            && let Some(at) = keys.get(&Tuple(key.clone())).copied().filter(|at| nodes[*at].alive)
        {
            nodes[at].value = value.clone();
        }
    }
    for index in insert_order(entries, &keys, &nodes) {
        let entry = &entries[index];
        let Operation::Insert { key, value, after } = &entry.operation else { continue };
        if let Some(at) = keys.get(&Tuple(key.clone())).copied().filter(|at| nodes[*at].alive) {
            nodes[at].value = value.clone();
            continue;
        }
        let previous = match after {
            None => None,
            Some(key) => keys.get(&Tuple(key.clone())).copied().filter(|at| nodes[*at].alive).or(tail),
        };
        let next = previous.map_or(head, |previous| nodes[previous].next);
        let at = nodes.len();
        nodes.push(Link { value: value.clone(), previous, next, alive: true });
        keys.insert(Tuple(key.clone()), at);
        match previous {
            Some(previous) => nodes[previous].next = Some(at),
            None => head = Some(at),
        }
        match next {
            Some(next) => nodes[next].previous = Some(at),
            None => tail = Some(at),
        }
    }
    let mut result = Vec::new();
    let mut at = head;
    while let Some(index) = at {
        if result.len() >= crate::eval::limits::COLLECTION_ENTRIES {
            return Err(EvalError::new("R7007", "The visible source exceeds the collection entry limit."));
        }
        result.push(nodes[index].value.clone());
        at = nodes[index].next;
    }
    Ok(Value::list(result))
}

#[cfg(test)]
impl Store {
    pub(super) fn oracle_snapshot<'a>(&'a self, o: &super::oracle::Observer<'a>) -> super::OracleValue {
        use super::oracle::*;
        fn operation<'a>(op: &'a Operation, o: &super::oracle::Observer<'a>) -> OracleValue {
            match op {
                Operation::Whole(v) => record([("kind", text("whole")), ("value", o.value(v))]),
                Operation::Remove(v) => record([("kind", text("remove")), ("key", o.value(v))]),
                Operation::Replace { key, value } => {
                    record([("kind", text("replace")), ("key", o.value(key)), ("value", o.value(value))])
                }
                Operation::Insert { key, value, after } => record([
                    ("kind", text("insert")),
                    ("key", o.value(key)),
                    ("value", o.value(value)),
                    ("after", optional(after.as_ref(), |v| o.value(v))),
                ]),
            }
        }
        record([
            ("serial", uint(self.serial)),
            (
                "tuples",
                sorted(self.tuples.iter().map(|(key, overlay)| {
                    record([
                        ("key", o.value(&key.0)),
                        (
                            "entries",
                            sequence(overlay.0.iter().map(|entry| {
                                record([
                                    ("version", uint(entry.version)),
                                    ("created", uint(entry.created)),
                                    ("operation", operation(&entry.operation, o)),
                                    ("handles", sequence(entry.handles.iter().map(|&id| uint(id)))),
                                    ("changed_task", uint(entry.changed_task)),
                                ])
                            })),
                        ),
                    ])
                })),
            ),
        ])
    }
}
