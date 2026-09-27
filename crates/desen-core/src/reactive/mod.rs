//! The reactive graph (spec 07 §5).
//!
//! Sources are versioned cells; derived nodes are lazy memos with dynamic
//! dependencies. A write marks every transitive dependent stale at once
//! (§5.3 item 2); reading a stale node re-validates it by pulling the
//! dependencies it read last time and recomputes only if one of them
//! changed (§5.3 items 3–4). An equal result keeps the node's version, so
//! its readers stay valid. Savepoints undo cell writes (§4.1, §4.3).
//!
//! The graph is generic over the value `V` and the failure `E`, and knows
//! nothing about the language: the runtime supplies computations through
//! `Compute`. Nodes live in an arena of `u32` slots with generations, so a
//! removed node's id never aliases a new one.

use std::fmt;

/// A node handle. Stale handles (to removed nodes) are detected by
/// generation and read as `ReadError::Removed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    /// The node's place in the graph's arena. Places are dense and reused
    /// only by a node with a new generation, so a table beside the graph
    /// can be indexed by them.
    pub fn index(self) -> usize {
        self.index as usize
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}.{}", self.index, self.generation)
    }
}

/// Why a read did not produce a value.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadError<E> {
    /// The computation failed; readers fail with the same reason (07 §15).
    Failed(E),
    /// The node needs its own value (R7010).
    Cycle,
    /// The node was removed.
    Removed,
}

/// Supplies the value of derived nodes. `compute` may read other nodes
/// through `graph`; those reads become the node's dependencies.
pub trait Compute<V, E> {
    fn compute(&mut self, graph: &mut Graph<V, E>, node: NodeId) -> Result<V, ReadError<E>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cell,
    Derived,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The cached result is valid.
    Clean,
    /// A dependency may have changed; re-validate before use.
    Stale,
    /// Being computed; reading it now is a cycle.
    Computing,
}

#[derive(Debug)]
struct Slot<V, E> {
    generation: u32,
    live: bool,
    kind: Kind,
    state: State,
    /// The last result; `None` before the first computation.
    result: Option<Result<V, E>>,
    /// Global counter value of the last change of `result`.
    version: u64,
    /// Nodes read by the last computation, with the version seen.
    deps: Vec<(NodeId, u64)>,
    /// Nodes whose last computation read this one (may hold stale entries;
    /// they are filtered by generation and by the reader's own deps).
    dependents: Vec<NodeId>,
    eager: bool,
}

#[derive(Debug)]
struct UndoEntry<V, E> {
    node: NodeId,
    previous: Option<Result<V, E>>,
}

/// The graph of one running package.
#[derive(Debug)]
pub struct Graph<V, E> {
    slots: Vec<Slot<V, E>>,
    free: Vec<u32>,
    /// Monotonic change counter; also used for rollbacks so a restored
    /// value never reuses a version some reader has already seen.
    clock: u64,
    /// Nodes being computed, innermost last, with the reads recorded so far.
    frames: Vec<(NodeId, Vec<(NodeId, u64)>)>,
    /// Open savepoints: each holds the undo entries of its writes.
    savepoints: Vec<Vec<UndoEntry<V, E>>>,
    /// Eager nodes that became stale since the last `take_stale_eager`.
    stale_eager: Vec<NodeId>,
    /// Counts cell writes, rollbacks, new nodes and removals: while it
    /// stays the same, every node reads what it read before.
    changes: u64,
}

impl<V: Clone + PartialEq, E: Clone + PartialEq> Default for Graph<V, E> {
    fn default() -> Self {
        Graph::new()
    }
}

impl<V: Clone + PartialEq, E: Clone + PartialEq> Graph<V, E> {
    pub fn new() -> Self {
        Graph {
            slots: Vec::new(),
            free: Vec::new(),
            clock: 0,
            frames: Vec::new(),
            savepoints: Vec::new(),
            stale_eager: Vec::new(),
            changes: 0,
        }
    }

    /// The change counter: equal between two moments when no cell was
    /// written or rolled back and no node was added or removed.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The clock. A node's version is the clock at its result's last
    /// change, so a node whose version is at most a clock read earlier has
    /// kept its result since.
    pub fn clock(&self) -> u64 {
        self.clock
    }

    fn alloc(&mut self, kind: Kind, result: Option<Result<V, E>>, state: State) -> NodeId {
        self.clock += 1;
        self.changes += 1;
        let version = self.clock;
        if let Some(index) = self.free.pop()
            && let Some(slot) = self.slots.get_mut(index as usize)
        {
            slot.live = true;
            slot.kind = kind;
            slot.state = state;
            slot.result = result;
            slot.version = version;
            slot.deps.clear();
            slot.dependents.clear();
            slot.eager = false;
            return NodeId { index, generation: slot.generation };
        }
        let index = self.slots.len() as u32;
        self.slots.push(Slot {
            generation: 0,
            live: true,
            kind,
            state,
            result,
            version,
            deps: Vec::new(),
            dependents: Vec::new(),
            eager: false,
        });
        NodeId { index, generation: 0 }
    }

    fn slot(&self, id: NodeId) -> Option<&Slot<V, E>> {
        self.slots.get(id.index as usize).filter(|slot| slot.live && slot.generation == id.generation)
    }

    fn slot_mut(&mut self, id: NodeId) -> Option<&mut Slot<V, E>> {
        self.slots.get_mut(id.index as usize).filter(|slot| slot.live && slot.generation == id.generation)
    }

    /// A source cell holding `value`.
    pub fn cell(&mut self, value: V) -> NodeId {
        self.alloc(Kind::Cell, Some(Ok(value)), State::Clean)
    }

    /// A derived node, computed on first read.
    pub fn derived(&mut self) -> NodeId {
        self.alloc(Kind::Derived, None, State::Stale)
    }

    /// Marks a node as an eager consumer (07 §5.4): when it becomes stale it
    /// is reported by `take_stale_eager`.
    pub fn set_eager(&mut self, id: NodeId, eager: bool) {
        let stale = match self.slot_mut(id) {
            Some(slot) => {
                slot.eager = eager;
                slot.state != State::Clean
            }
            None => false,
        };
        if eager && stale && !self.stale_eager.contains(&id) {
            self.stale_eager.push(id);
        }
    }

    /// Eager nodes that became stale since the last call, in the order they
    /// were marked.
    pub fn take_stale_eager(&mut self) -> Vec<NodeId> {
        let ids = std::mem::take(&mut self.stale_eager);
        ids.into_iter().filter(|id| self.slot(*id).is_some()).collect()
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.slot(id).is_some()
    }

    pub fn is_stale(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|slot| slot.state != State::Clean)
    }

    /// Whether a live node is current and has kept its result since the
    /// clock read `mark`.
    pub fn unchanged_since(&self, id: NodeId, mark: u64) -> bool {
        self.slot(id).is_some_and(|slot| slot.state == State::Clean && slot.version <= mark)
    }

    /// The version of the node's current result (changes only when the
    /// result changes).
    pub fn version(&self, id: NodeId) -> Option<u64> {
        self.slot(id).map(|slot| slot.version)
    }

    /// Number of live nodes.
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.live).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Removes a node. Its dependents become stale; reading the removed id
    /// yields `ReadError::Removed`.
    pub fn remove(&mut self, id: NodeId) {
        if self.slot(id).is_none() {
            return;
        }
        self.changes += 1;
        let Some(slot) = self.slot_mut(id) else { return };
        slot.live = false;
        slot.generation = slot.generation.wrapping_add(1);
        slot.result = None;
        let deps = std::mem::take(&mut slot.deps);
        let dependents = std::mem::take(&mut slot.dependents);
        for (dep, _) in deps {
            if let Some(dep_slot) = self.slot_mut(dep) {
                dep_slot.dependents.retain(|d| *d != id);
            }
        }
        self.mark_dependents(dependents);
        self.free.push(id.index);
    }

    /// Reads a node's value without recording a dependency when no
    /// computation is running, or as a dependency of the running one.
    pub fn read<C: Compute<V, E> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<V, ReadError<E>> {
        self.ensure(id, compute)?;
        let slot = self.slot(id).ok_or(ReadError::Removed)?;
        let version = slot.version;
        let result = slot.result.clone();
        if let Some((_, reads)) = self.frames.last_mut()
            && !reads.iter().any(|(dep, _)| *dep == id)
        {
            reads.push((id, version));
        }
        match result {
            Some(Ok(value)) => Ok(value),
            Some(Err(error)) => Err(ReadError::Failed(error)),
            None => Err(ReadError::Removed),
        }
    }

    /// Brings a node up to date without recording a dependency.
    fn ensure<C: Compute<V, E> + ?Sized>(&mut self, id: NodeId, compute: &mut C) -> Result<(), ReadError<E>> {
        let (kind, state) = match self.slot(id) {
            Some(slot) => (slot.kind, slot.state),
            None => return Err(ReadError::Removed),
        };
        match state {
            State::Clean => return Ok(()),
            State::Computing => return Err(ReadError::Cycle),
            State::Stale => {}
        }
        if kind == Kind::Cell {
            if let Some(slot) = self.slot_mut(id) {
                slot.state = State::Clean;
            }
            return Ok(());
        }
        if self.slot(id).is_some_and(|slot| slot.result.is_some()) && !self.deps_changed(id, compute)? {
            if let Some(slot) = self.slot_mut(id) {
                slot.state = State::Clean;
            }
            return Ok(());
        }
        self.recompute(id, compute)
    }

    /// Pulls the node's recorded dependencies in order and reports whether
    /// any of them now has a different version.
    fn deps_changed<C: Compute<V, E> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<bool, ReadError<E>> {
        if let Some(slot) = self.slot_mut(id) {
            // Guard against re-entering this node through its own deps.
            slot.state = State::Computing;
        }
        let deps = self.slot(id).map(|slot| slot.deps.clone()).unwrap_or_default();
        let mut changed = false;
        for (dep, seen) in deps {
            match self.ensure(dep, compute) {
                Ok(()) => {}
                Err(ReadError::Removed) => {
                    changed = true;
                    break;
                }
                Err(ReadError::Cycle) => {
                    if let Some(slot) = self.slot_mut(id) {
                        slot.state = State::Stale;
                    }
                    return Err(ReadError::Cycle);
                }
                Err(ReadError::Failed(_)) => {}
            }
            if self.version(dep) != Some(seen) {
                changed = true;
                break;
            }
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.state = State::Stale;
        }
        Ok(changed)
    }

    fn recompute<C: Compute<V, E> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<(), ReadError<E>> {
        if let Some(slot) = self.slot_mut(id) {
            slot.state = State::Computing;
        }
        self.frames.push((id, Vec::new()));
        let outcome = compute.compute(self, id);
        let reads = self.frames.pop().map(|(_, reads)| reads).unwrap_or_default();

        let Some(slot) = self.slot(id) else { return Err(ReadError::Removed) };
        let old_deps = slot.deps.clone();
        for (dep, _) in &old_deps {
            if !reads.iter().any(|(read, _)| read == dep)
                && let Some(dep_slot) = self.slot_mut(*dep)
            {
                dep_slot.dependents.retain(|d| *d != id);
            }
        }
        for (dep, _) in &reads {
            if let Some(dep_slot) = self.slot_mut(*dep)
                && !dep_slot.dependents.contains(&id)
            {
                dep_slot.dependents.push(id);
            }
        }

        let result = match outcome {
            Ok(value) => Ok(value),
            Err(ReadError::Failed(error)) => Err(error),
            Err(ReadError::Cycle) => {
                // A cycle leaves the node stale so a later read retries it.
                if let Some(slot) = self.slot_mut(id) {
                    slot.state = State::Stale;
                    slot.deps = reads;
                }
                return Err(ReadError::Cycle);
            }
            Err(ReadError::Removed) => {
                if let Some(slot) = self.slot_mut(id) {
                    slot.state = State::Stale;
                    slot.deps = reads;
                }
                return Err(ReadError::Removed);
            }
        };
        self.clock += 1;
        let clock = self.clock;
        if let Some(slot) = self.slot_mut(id) {
            if slot.result.as_ref() != Some(&result) {
                slot.result = Some(result);
                slot.version = clock;
            }
            slot.deps = reads;
            slot.state = State::Clean;
        }
        Ok(())
    }

    /// Writes a cell. Returns whether the value changed; an equal value is
    /// not a change (07 §5.3 item 4). Writing a non-cell is ignored.
    pub fn write(&mut self, id: NodeId, value: V) -> bool {
        let Some(slot) = self.slot(id) else { return false };
        if slot.kind != Kind::Cell {
            return false;
        }
        if matches!(&slot.result, Some(Ok(current)) if *current == value) {
            return false;
        }
        let previous = slot.result.clone();
        if let Some(savepoint) = self.savepoints.last_mut() {
            savepoint.push(UndoEntry { node: id, previous });
        }
        self.set_cell(id, Some(Ok(value)));
        true
    }

    fn set_cell(&mut self, id: NodeId, result: Option<Result<V, E>>) {
        self.clock += 1;
        self.changes += 1;
        let clock = self.clock;
        let dependents = match self.slot_mut(id) {
            Some(slot) => {
                slot.result = result;
                slot.version = clock;
                slot.state = State::Clean;
                slot.dependents.clone()
            }
            None => return,
        };
        self.mark_dependents(dependents);
    }

    /// Marks nodes and their transitive dependents stale.
    fn mark_dependents(&mut self, start: Vec<NodeId>) {
        let mut stack = start;
        while let Some(id) = stack.pop() {
            let Some(slot) = self.slot_mut(id) else { continue };
            if slot.state == State::Stale {
                continue;
            }
            if slot.state == State::Clean {
                slot.state = State::Stale;
            }
            let eager = slot.eager;
            stack.extend(slot.dependents.iter().copied());
            if eager && !self.stale_eager.contains(&id) {
                self.stale_eager.push(id);
            }
        }
    }

    /// Opens a savepoint; writes until the matching commit or rollback can
    /// be undone together.
    pub fn savepoint(&mut self) {
        self.savepoints.push(Vec::new());
    }

    /// Keeps the innermost savepoint's writes; they join the enclosing
    /// savepoint, if any, so an outer rollback still undoes them.
    pub fn commit_savepoint(&mut self) {
        if let Some(entries) = self.savepoints.pop()
            && let Some(outer) = self.savepoints.last_mut()
        {
            outer.extend(entries);
        }
    }

    /// Undoes the innermost savepoint's writes, newest first.
    pub fn rollback_savepoint(&mut self) {
        let Some(entries) = self.savepoints.pop() else { return };
        for entry in entries.into_iter().rev() {
            self.set_cell(entry.node, entry.previous);
        }
    }

    /// The number of open savepoints.
    pub fn savepoint_depth(&self) -> usize {
        self.savepoints.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    type G = Graph<i64, String>;
    type Rule = Box<dyn Fn(&mut G, &mut Formulas) -> Result<i64, ReadError<String>>>;

    /// Formulas over other nodes; counts computations per node.
    #[derive(Default)]
    struct Formulas {
        rules: BTreeMap<NodeId, Rule>,
        runs: BTreeMap<NodeId, u32>,
    }

    struct Runner<'a>(&'a mut Formulas);

    impl Compute<i64, String> for Formulas {
        fn compute(&mut self, graph: &mut G, node: NodeId) -> Result<i64, ReadError<String>> {
            *self.runs.entry(node).or_default() += 1;
            let rule = self.rules.remove(&node).ok_or(ReadError::Removed)?;
            let result = rule(graph, self);
            self.rules.insert(node, rule);
            result
        }
    }

    impl Runner<'_> {
        fn read(&mut self, graph: &mut G, id: NodeId) -> Result<i64, ReadError<String>> {
            graph.read(id, self.0)
        }
    }

    fn rule(
        formulas: &mut Formulas,
        graph: &mut G,
        f: impl Fn(&mut G, &mut Formulas) -> Result<i64, ReadError<String>> + 'static,
    ) -> NodeId {
        let id = graph.derived();
        formulas.rules.insert(id, Box::new(f));
        id
    }

    #[test]
    fn derived_nodes_are_lazy_and_memoized() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(2);
        let double = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? * 2));
        assert_eq!(formulas.runs.get(&double), None);
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(4));
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(4));
        assert_eq!(formulas.runs[&double], 1);
        graph.write(a, 5);
        assert!(graph.is_stale(double));
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(10));
        assert_eq!(formulas.runs[&double], 2);
    }

    #[test]
    fn equal_results_do_not_dirty_readers() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(3);
        let parity = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? % 2));
        let label = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(parity, f)? + 100));
        assert_eq!(Runner(&mut formulas).read(&mut graph, label), Ok(101));
        graph.write(a, 5);
        assert_eq!(Runner(&mut formulas).read(&mut graph, label), Ok(101));
        assert_eq!(formulas.runs[&parity], 2);
        assert_eq!(formulas.runs[&label], 1, "label keeps its value because parity did not change");
    }

    #[test]
    fn dependencies_are_dynamic() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let flag = graph.cell(1);
        let x = graph.cell(10);
        let y = graph.cell(20);
        let pick =
            rule(
                &mut formulas,
                &mut graph,
                move |g, f| {
                    if g.read(flag, f)? == 1 { g.read(x, f) } else { g.read(y, f) }
                },
            );
        assert_eq!(Runner(&mut formulas).read(&mut graph, pick), Ok(10));
        graph.write(y, 21);
        assert!(!graph.is_stale(pick), "y was not read, so writing it changes nothing");
        graph.write(flag, 0);
        assert_eq!(Runner(&mut formulas).read(&mut graph, pick), Ok(21));
        graph.write(x, 11);
        assert!(!graph.is_stale(pick));
    }

    #[test]
    fn cycles_are_reported() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.derived();
        let b = rule(&mut formulas, &mut graph, move |g, f| g.read(a, f));
        formulas.rules.insert(a, Box::new(move |g: &mut G, f: &mut Formulas| g.read(b, f)));
        assert_eq!(Runner(&mut formulas).read(&mut graph, a), Err(ReadError::Cycle));
    }

    #[test]
    fn failures_propagate_to_readers() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(0);
        let inverse = rule(&mut formulas, &mut graph, move |g, f| {
            let v = g.read(a, f)?;
            if v == 0 { Err(ReadError::Failed("division by zero".into())) } else { Ok(100 / v) }
        });
        let plus = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(inverse, f)? + 1));
        assert_eq!(
            Runner(&mut formulas).read(&mut graph, plus),
            Err(ReadError::Failed("division by zero".into()))
        );
        graph.write(a, 4);
        assert_eq!(Runner(&mut formulas).read(&mut graph, plus), Ok(26));
    }

    #[test]
    fn savepoints_roll_back_writes_and_invalidate_readers() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(1);
        let double = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? * 2));
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(2));

        graph.savepoint();
        graph.write(a, 7);
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(14));
        graph.rollback_savepoint();
        assert_eq!(Runner(&mut formulas).read(&mut graph, a), Ok(1));
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(2));

        graph.savepoint();
        graph.write(a, 3);
        graph.savepoint();
        graph.write(a, 4);
        graph.commit_savepoint();
        graph.rollback_savepoint();
        assert_eq!(
            Runner(&mut formulas).read(&mut graph, a),
            Ok(1),
            "outer rollback undoes committed inner writes"
        );
    }

    #[test]
    fn removed_nodes_invalidate_dependents() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(1);
        let reader = rule(&mut formulas, &mut graph, move |g, f| match g.read(a, f) {
            Ok(v) => Ok(v),
            Err(ReadError::Removed) => Ok(-1),
            Err(other) => Err(other),
        });
        assert_eq!(Runner(&mut formulas).read(&mut graph, reader), Ok(1));
        graph.remove(a);
        assert!(graph.is_stale(reader));
        assert_eq!(Runner(&mut formulas).read(&mut graph, reader), Ok(-1));
        let b = graph.cell(9);
        assert_ne!(a, b, "a reused slot gets a new generation");
        assert_eq!(Runner(&mut formulas).read(&mut graph, a), Err(ReadError::Removed));
    }

    #[test]
    fn eager_nodes_report_when_stale() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(1);
        let test = rule(&mut formulas, &mut graph, move |g, f| Ok(i64::from(g.read(a, f)? > 9)));
        graph.set_eager(test, true);
        assert_eq!(graph.take_stale_eager(), vec![test]);
        assert_eq!(Runner(&mut formulas).read(&mut graph, test), Ok(0));
        assert!(graph.take_stale_eager().is_empty());
        graph.write(a, 10);
        assert_eq!(graph.take_stale_eager(), vec![test]);
        assert_eq!(Runner(&mut formulas).read(&mut graph, test), Ok(1));
    }

    #[test]
    fn diamond_recomputes_each_node_once() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(1);
        let left = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? + 1));
        let right = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? * 10));
        let sum = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(left, f)? + g.read(right, f)?));
        assert_eq!(Runner(&mut formulas).read(&mut graph, sum), Ok(12));
        graph.write(a, 2);
        assert_eq!(Runner(&mut formulas).read(&mut graph, sum), Ok(23));
        assert_eq!((formulas.runs[&left], formulas.runs[&right], formulas.runs[&sum]), (2, 2, 2));
    }
}
