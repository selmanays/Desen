//! The reactive graph (spec 07 §5).
//!
//! Sources are versioned cells; derived nodes are lazy memos with dynamic
//! dependencies. A write marks every transitive dependent stale at once
//! (§5.3 item 2); reading a stale node re-validates it by pulling the
//! dependencies it read last time and recomputes only if one of them
//! changed (§5.3 items 3–4). An equivalent result keeps the node's version,
//! so its readers stay valid. One graph-wide comparison covers cells,
//! recomputation and projections. Savepoints undo cell writes (§4.1, §4.3).
//!
//! The graph is generic over the value `V` and the failure `E`, and knows
//! nothing about the language: the runtime supplies computations through
//! `Compute`. Nodes live in an arena of `u32` slots with generations, so a
//! removed node's id never aliases a new one.
//!
//! The bookkeeping stays proportional to the edges that change, however
//! many nodes read one node: a computation records each read once through
//! a mark on the read node, a node's readers keep the order they came to
//! depend on it and each dependency knows its place among them, and an
//! eager node knows whether it is already queued. The marks live apart
//! from the slots, so the checks a frame makes of every node stay on small
//! slots.

use std::fmt;
use std::hash::Hash;
use std::rc::Rc;

use crate::base::bytes::Count;
use crate::base::hash::WordMap;

#[cfg(test)]
std::thread_local! {
    static DEPENDENCY_SNAPSHOT_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Actual dependency-element bytes copied for validation snapshots.
#[cfg(test)]
pub(crate) fn take_dependency_snapshot_bytes() -> usize {
    DEPENDENCY_SNAPSHOT_BYTES.with(|bytes| bytes.replace(0))
}

#[cfg(test)]
std::thread_local! {
    static PROJECTION_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a use of the projections side table.
fn projection_lookup() {
    #[cfg(test)]
    PROJECTION_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
}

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
pub trait Compute<V, E, P = ()> {
    fn compute(&mut self, graph: &mut Graph<V, E, P>, node: NodeId) -> Result<V, ReadError<E>>;

    /// A borrowed, safe-to-retain projection; unsupported values stay whole.
    fn project<'v>(&self, _value: &'v V, _key: &P) -> Option<&'v V> {
        None
    }

    /// Takes the result a recomputed node gave before, which the graph no
    /// longer keeps.
    fn replaced(&mut self, _old: V) {}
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
    eager: bool,
    /// Its marks name an owner to report when it may read differently.
    owned: bool,
    /// Its result changed since `settle_sole` last weighed it: it is in
    /// `Graph::unweighed`.
    unweighed: bool,
    /// The bytes of its result that it alone holds, as `settle_sole` last
    /// weighed them; 0 until then.
    sole: u32,
    /// The last result; `None` before the first computation.
    result: Option<Box<Result<V, E>>>,
    /// Global counter value of the last change of `result`.
    version: u64,
    /// Nodes read by the last computation, each once, in the order read.
    deps: Dependencies,
    /// Nodes whose last computation read this one, in the order they came
    /// to depend on it; a reader that stopped leaves a hole.
    readers: Vec<Reader>,
}

impl<V, E> Slot<V, E> {
    /// Reuse a warm payload's allocation. Returning the old result preserves
    /// the native replacement/drop order and never clones its allocation.
    fn replace_result(&mut self, next: Option<Result<V, E>>) -> Option<Result<V, E>> {
        match next {
            Some(next) => match self.result.as_deref_mut() {
                Some(current) => Some(std::mem::replace(current, next)),
                None => {
                    self.result = Some(Box::new(next));
                    None
                }
            },
            None => self.result.take().map(|old| *old),
        }
    }
}

/// A slot's bookkeeping marks, at the slot's index in `Graph::marks`.
#[derive(Debug, Clone, Copy, Default)]
struct Marks {
    #[cfg(test)]
    oracle_recompute: bool,
    /// In `stale_eager`, until the next `take_stale_eager`.
    queued: bool,
    /// The last computation failed, even if an older success is retained.
    retrying: bool,
    /// The holes in the slot's `readers`.
    holes: u32,
    /// While `relink` runs: 1 plus this node's place in the old
    /// dependencies of the node being relinked; 0 otherwise.
    linking: u32,
    /// The token of the innermost running computation that has read this
    /// node, or of none: a read is recorded once per computation.
    read_by: u64,
    /// 1 plus the owner `set_owner` gave it; 0 for none.
    owner: u32,
    /// It has an entry in `Graph::projections`.
    projected: bool,
}

/// A dependency: the node read, the version seen, and the reader's place
/// among the node's readers (`UNLINKED` if the node was gone by then).
#[derive(Debug, Clone, Copy)]
struct Dep {
    node: NodeId,
    version: u64,
    at: u32,
}

/// Immutable dependency snapshots share their real allocation. A source
/// update copies only when an in-progress validation still holds a snapshot.
/// Cells with no dependencies hold no dependency allocation.
#[derive(Debug, Clone, Default)]
struct Dependencies(Option<Rc<[Dep]>>);

impl std::ops::Deref for Dependencies {
    type Target = [Dep];

    fn deref(&self) -> &[Dep] {
        self.0.as_deref().unwrap_or(&[])
    }
}

impl From<Vec<Dep>> for Dependencies {
    fn from(deps: Vec<Dep>) -> Self {
        Dependencies((!deps.is_empty()).then(|| Rc::from(deps)))
    }
}

impl Dependencies {
    fn clear(&mut self) {
        self.0 = None;
    }

    fn get_mut(&mut self, at: usize) -> Option<&mut Dep> {
        self.0.as_mut().and_then(|deps| Rc::make_mut(deps).get_mut(at))
    }

    fn iter_mut(&mut self) -> std::slice::IterMut<'_, Dep> {
        let deps = match self.0.as_mut() {
            Some(deps) => Rc::make_mut(deps),
            None => &mut [],
        };
        deps.iter_mut()
    }

    fn heap_bytes(&self) -> usize {
        self.0
            .as_ref()
            .map_or(0, |deps| 2 * std::mem::size_of::<usize>() + deps.len() * std::mem::size_of::<Dep>())
    }
}

/// The nodes some roots depend on (`Graph::reached`).
pub(crate) struct Reached(Vec<u32>);

impl Reached {
    pub(crate) fn contains(&self, id: NodeId) -> bool {
        self.0.get(id.index as usize) == Some(&(id.generation + 1))
    }
}

/// A reader of a node, and where the reader's `deps` holds that node;
/// `HOLE` for a reader that stopped reading it.
#[derive(Debug, Clone, Copy)]
struct Reader {
    node: NodeId,
    dep: u32,
}

const UNLINKED: u32 = u32::MAX;
const HOLE: u32 = u32::MAX;

/// A read the running computation recorded, and the read node's `read_by`
/// before it, which comes back when the computation ends.
#[derive(Debug, Clone, Copy)]
struct Read {
    node: NodeId,
    version: u64,
    outer: u64,
}

/// A running computation.
#[derive(Debug)]
struct Frame<V, P> {
    token: u64,
    reads: Vec<Read>,
    warm: bool,
    projections: Vec<Observed<V, P>>,
}

/// A reservation can be refined once, in the computation that made it.
#[derive(Debug)]
pub struct ReadTicket {
    owner: Rc<()>,
    frame: u64,
    at: usize,
    version: u64,
}

#[derive(Debug)]
struct Observed<V, P> {
    at: usize,
    pending: usize,
    fields: Fields<V, P>,
}

#[derive(Debug)]
enum Fields<V, P> {
    Empty,
    One(P, V),
    Many { entries: Vec<(P, V)>, index: WordMap<P, usize> },
}

impl<V, P: Clone + Eq + Hash> Fields<V, P> {
    fn contains(&self, key: &P) -> bool {
        match self {
            Self::Empty => false,
            Self::One(old, _) => old == key,
            Self::Many { index, .. } => index.contains_key(key),
        }
    }

    fn insert(&mut self, key: P, value: V) {
        match self {
            Self::Empty => *self = Self::One(key, value),
            Self::One(_, _) => {
                let Self::One(old, observed) = std::mem::replace(self, Self::Empty) else { return };
                let index = [(old.clone(), 0), (key.clone(), 1)].into_iter().collect();
                *self = Self::Many { entries: vec![(old, observed), (key, value)], index };
            }
            Self::Many { entries, index } => {
                index.insert(key.clone(), entries.len());
                entries.push((key, value));
            }
        }
    }

    fn unchanged<E, C: Compute<V, E, P> + ?Sized>(
        &self,
        value: &V,
        compute: &C,
        equivalent: fn(&V, &V) -> bool,
    ) -> bool {
        let same = |key: &P, old: &V| compute.project(value, key).is_some_and(|new| equivalent(old, new));
        match self {
            Self::Empty => false,
            Self::One(key, old) => same(key, old),
            Self::Many { entries, .. } => entries.iter().all(|(key, old)| same(key, old)),
        }
    }
}

#[derive(Debug)]
struct UndoEntry<V, E> {
    node: NodeId,
    previous: Option<Result<V, E>>,
}

/// The graph of one running package.
#[derive(Debug)]
pub struct Graph<V, E, P = ()> {
    /// Whether one value can stand in for another everywhere in this graph.
    equivalent: fn(&V, &V) -> bool,
    slots: Vec<Slot<V, E>>,
    /// Parallel to `slots`.
    marks: Vec<Marks>,
    free: Vec<u32>,
    /// Monotonic change counter; also used for rollbacks so a restored
    /// value never reuses a version some reader has already seen.
    clock: u64,
    /// Nodes being computed, innermost last, with the reads recorded so far.
    frames: Vec<Frame<V, P>>,
    /// Only warm computations with projected reads allocate this side table.
    projections: WordMap<NodeId, Vec<Observed<V, P>>>,
    /// The largest capacity `projections` had: removals leave its buckets
    /// in place while its `capacity()` drops.
    projections_capacity: usize,
    /// While noted, the nodes read outside any computation, in order.
    direct: Option<Vec<NodeId>>,
    owner: Rc<()>,
    /// The last frame's token; every frame gets a new one.
    tokens: u64,
    /// Emptied read lists of ended frames, for the next ones.
    spare: Vec<Vec<Read>>,
    /// Open savepoints: each holds the undo entries of its writes.
    savepoints: Vec<Vec<UndoEntry<V, E>>>,
    /// Eager nodes that became stale since the last `take_stale_eager`.
    stale_eager: Vec<NodeId>,
    /// Counts cell writes, rollbacks, new nodes and removals: while it
    /// stays the same, every node reads what it read before.
    changes: u64,
    /// How many nodes are live.
    live: usize,
    /// Allocated result bodies, independent of uncomputed live nodes.
    result_payloads: usize,
    /// Owners of nodes that may read differently since the last
    /// `take_touched`, each once.
    touched: Vec<u32>,
    /// By owner: whether it is in `touched`.
    touched_bits: Vec<u64>,
    /// Whether it keeps `sole`: only a graph that measures what its results
    /// hold alone does.
    tracks_sole: bool,
    /// The slots whose result changed since they were last weighed, each
    /// index once.
    unweighed: Vec<NodeId>,
    /// The bytes the weighed results hold alone, summed.
    sole: usize,
    #[cfg(test)]
    oracle_activity: u64,
    #[cfg(test)]
    oracle_cache_reports: Option<(u64, u64, u64)>,
}

impl<V: Clone + PartialEq, E: Clone + PartialEq, P: Clone + Eq + Hash> Default for Graph<V, E, P> {
    fn default() -> Self {
        Graph::new()
    }
}

impl<V: Clone + PartialEq, E: Clone + PartialEq, P: Clone + Eq + Hash> Graph<V, E, P> {
    pub fn new() -> Self {
        Self::with_same(V::eq)
    }

    /// Uses one value comparison for cells, recomputation and projected reads.
    /// It must preserve every distinction a computation can observe.
    pub fn with_same(equivalent: fn(&V, &V) -> bool) -> Self {
        Graph {
            equivalent,
            slots: Vec::new(),
            marks: Vec::new(),
            free: Vec::new(),
            clock: 0,
            frames: Vec::new(),
            projections: WordMap::default(),
            projections_capacity: 0,
            direct: None,
            owner: Rc::new(()),
            tokens: 0,
            spare: Vec::new(),
            savepoints: Vec::new(),
            stale_eager: Vec::new(),
            changes: 0,
            live: 0,
            result_payloads: 0,
            touched: Vec::new(),
            touched_bits: Vec::new(),
            tracks_sole: false,
            unweighed: Vec::new(),
            sole: 0,
            #[cfg(test)]
            oracle_activity: 0,
            #[cfg(test)]
            oracle_cache_reports: None,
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
        self.live += 1;
        self.result_payloads += usize::from(result.is_some());
        let version = self.clock;
        if let Some(index) = self.free.pop()
            && let Some(slot) = self.slots.get_mut(index as usize)
            && let Some(marks) = self.marks.get_mut(index as usize)
        {
            slot.live = true;
            slot.kind = kind;
            slot.state = state;
            slot.eager = false;
            slot.owned = false;
            drop(slot.replace_result(result));
            slot.version = version;
            slot.deps.clear();
            slot.readers.clear();
            *marks = Marks::default();
            let id = NodeId { index, generation: slot.generation };
            self.changed_result(id);
            return id;
        }
        let index = self.slots.len() as u32;
        self.slots.push(Slot {
            generation: 0,
            live: true,
            kind,
            state,
            eager: false,
            owned: false,
            unweighed: false,
            sole: 0,
            result: result.map(Box::new),
            version,
            deps: Dependencies::default(),
            readers: Vec::new(),
        });
        self.marks.push(Marks::default());
        let id = NodeId { index, generation: 0 };
        self.changed_result(id);
        id
    }

    /// Notes that `id`'s result changed: what it held alone is no longer
    /// counted, and the new result waits to be weighed.
    fn changed_result(&mut self, id: NodeId) {
        #[cfg(test)]
        {
            self.oracle_activity += 1;
        }
        let tracks = self.tracks_sole;
        let Some(slot) = self.slots.get_mut(id.index as usize) else { return };
        self.sole -= slot.sole as usize;
        slot.sole = 0;
        if tracks && slot.live && !slot.unweighed && slot.result.is_some() {
            slot.unweighed = true;
            self.unweighed.push(id);
        }
    }

    /// Starts keeping the bytes each result holds alone; every result held
    /// now waits to be weighed.
    pub fn track_sole(&mut self) {
        self.tracks_sole = true;
        for index in 0..self.slots.len() {
            let Some(slot) = self.slots.get(index) else { continue };
            let id = NodeId { index: index as u32, generation: slot.generation };
            self.changed_result(id);
        }
    }

    /// Weighs the results that changed since they were last weighed, each
    /// by what `weigh` says it alone holds, and returns the bytes all the
    /// weighed results hold alone. A result something else also holds
    /// weighs no more than its sole part, so the sum never exceeds what
    /// the graph's results hold.
    pub fn settle_sole(&mut self, mut weigh: impl FnMut(&V) -> usize) -> usize {
        for id in std::mem::take(&mut self.unweighed) {
            let Some(slot) = self.slots.get_mut(id.index as usize) else { continue };
            if !std::mem::take(&mut slot.unweighed) || !slot.live {
                continue;
            }
            if let Some(Ok(value)) = slot.result.as_deref() {
                slot.sole = u32::try_from(weigh(value)).unwrap_or(u32::MAX);
                self.sole += slot.sole as usize;
            }
        }
        self.sole
    }

    /// The bytes the weighed results hold alone (`settle_sole`), without
    /// weighing any.
    pub fn sole_bytes(&self) -> usize {
        self.sole
    }

    fn slot(&self, id: NodeId) -> Option<&Slot<V, E>> {
        self.slots.get(id.index as usize).filter(|slot| slot.live && slot.generation == id.generation)
    }

    fn slot_mut(&mut self, id: NodeId) -> Option<&mut Slot<V, E>> {
        self.slots.get_mut(id.index as usize).filter(|slot| slot.live && slot.generation == id.generation)
    }

    /// A live node's slot and marks.
    fn parts_mut(&mut self, id: NodeId) -> Option<(&mut Slot<V, E>, &mut Marks)> {
        let slot = self
            .slots
            .get_mut(id.index as usize)
            .filter(|slot| slot.live && slot.generation == id.generation)?;
        Some((slot, self.marks.get_mut(id.index as usize)?))
    }

    fn marks_mut(&mut self, id: NodeId) -> Option<&mut Marks> {
        self.parts_mut(id).map(|(_, marks)| marks)
    }

    /// Borrow a live cell's stored value without pulling any derived node.
    /// The arena generation and actual Cell kind must both match.
    pub(crate) fn stored_cell(&self, id: NodeId) -> Option<&V> {
        let slot = self.slot(id)?;
        if slot.kind != Kind::Cell {
            return None;
        }
        slot.result.as_deref()?.as_ref().ok()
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
        let Some((slot, marks)) = self.parts_mut(id) else { return };
        slot.eager = eager;
        if eager && slot.state != State::Clean && !marks.queued {
            marks.queued = true;
            self.stale_eager.push(id);
        }
    }

    /// Eager nodes that became stale since the last call, in the order they
    /// were marked.
    pub fn take_stale_eager(&mut self) -> Vec<NodeId> {
        let ids = std::mem::take(&mut self.stale_eager);
        ids.into_iter()
            .filter(|id| match self.marks_mut(*id) {
                Some(marks) => {
                    marks.queued = false;
                    true
                }
                None => false,
            })
            .collect()
    }

    /// Names the owner of a node. From now on, whenever the node may read
    /// differently than now (it becomes stale, a write changes it, or it is
    /// removed), its owner is reported once by `take_touched`. A node that
    /// is not current now is reported at once. The tag lasts until the
    /// node is removed or another owner is set.
    pub fn set_owner(&mut self, id: NodeId, owner: u32) {
        let Some((slot, marks)) = self.parts_mut(id) else { return };
        #[cfg(test)]
        let owner_changed = !slot.owned || marks.owner != owner.saturating_add(1);
        slot.owned = true;
        marks.owner = owner.saturating_add(1);
        let stale = slot.state != State::Clean;
        #[cfg(test)]
        if owner_changed {
            self.oracle_activity += 1;
        }
        if stale {
            self.touch_owner(owner);
        }
    }

    /// The owners reported since the last call, each once, in the order
    /// they were first reported.
    pub fn take_touched(&mut self, out: &mut Vec<u32>) {
        for &owner in &self.touched {
            if let Some(word) = self.touched_bits.get_mut(owner as usize / 64) {
                *word &= !(1 << (owner % 64));
            }
        }
        out.append(&mut self.touched);
    }

    /// Reports an owner once until the next `take_touched`.
    pub fn touch_owner(&mut self, owner: u32) {
        #[cfg(test)]
        {
            self.oracle_activity += 1;
        }
        let word = owner as usize / 64;
        if self.touched_bits.len() <= word {
            self.touched_bits.resize(word + 1, 0);
        }
        let bit = 1 << (owner % 64);
        if self.touched_bits[word] & bit == 0 {
            self.touched_bits[word] |= bit;
            self.touched.push(owner);
        }
    }

    /// Reports the owner of an owned node at `index`.
    fn touch(&mut self, index: u32) {
        let owner = self.marks.get(index as usize).map_or(0, |marks| marks.owner);
        if let Some(owner) = owner.checked_sub(1) {
            self.touch_owner(owner);
        }
    }

    /// Whether an untouched batch came only from diagnostic cache retirement.
    #[cfg(test)]
    pub(crate) fn oracle_cache_reports_only(&self) -> bool {
        self.oracle_cache_reports == Some((self.changes, self.clock, self.oracle_activity))
    }

    #[cfg(test)]
    pub(crate) fn oracle_pending_reports_empty(&self) -> bool {
        self.touched.is_empty() || self.oracle_cache_reports_only()
    }

    #[cfg(test)]
    pub(crate) fn oracle_mark_cache_reports(&mut self, only_cache: bool) {
        self.oracle_cache_reports = only_cache.then_some((self.changes, self.clock, self.oracle_activity));
    }

    /// Diagnostic cache eviction. The previous result remains solely the
    /// semantic comparison/error baseline, never an accepted memo read.
    /// Source cells, dependency edges, versions and eager queues are untouched.
    #[cfg(test)]
    pub(crate) fn oracle_evict_derived(&mut self) {
        assert!(
            self.frames.is_empty() && self.savepoints.is_empty(),
            "eviction is a message-boundary operation"
        );
        for index in 0..self.slots.len() {
            let slot = &self.slots[index];
            // A never-read derived slot has no accepted memo to evict.
            // Cached successes and failures both retain their baseline and
            // must recompute; cold slots already compute on their first read.
            if slot.live && slot.kind == Kind::Derived && slot.result.is_some() {
                // Invalidating a memo does not mutate its retained payload.
                // Actual writes/removals keep their normal owner reports.
                self.marks[index].oracle_recompute = true;
            }
            // Diagnostic eviction can retire every optional reader at once.
            // Discard its hole history before rebuilding the same live graph;
            // normal edits retain unlink's existing amortized threshold.
            if slot.live && self.marks[index].holes != 0 {
                self.pack_readers(NodeId { index: index as u32, generation: slot.generation });
            }
        }
        self.projections = WordMap::default();
        self.projections_capacity = 0;
        for marks in &mut self.marks {
            marks.projected = false;
        }
        self.spare = Vec::new();
    }

    /// Makes a derived node compute again on its next read, as if for the
    /// first time, and its readers check it: what it computes from changed
    /// under it outside the graph. Its next result is a change.
    /// Returns the result it no longer keeps.
    pub fn invalidate(&mut self, id: NodeId) -> Option<Result<V, E>> {
        let slot = self.slot_mut(id)?;
        if slot.kind == Kind::Cell {
            return None;
        }
        let old = slot.replace_result(None);
        self.result_payloads -= usize::from(old.is_some());
        self.changed_result(id);
        if let Some(marks) = self.marks_mut(id) {
            marks.retrying = false;
        }
        self.mark_dependents(vec![id]);
        old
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
        #[cfg(test)]
        if self.marks.get(id.index()).is_some_and(|marks| marks.oracle_recompute) {
            return false;
        }
        self.slot(id).is_some_and(|slot| slot.state == State::Clean && slot.version <= mark)
    }

    /// The version of the node's current result (changes only when the
    /// result changes).
    pub fn version(&self, id: NodeId) -> Option<u64> {
        self.slot(id).map(|slot| slot.version)
    }

    /// About how many bytes the graph's slots take, whatever they hold.
    pub fn slot_bytes(&self) -> usize {
        self.slots.capacity() * std::mem::size_of::<Slot<V, E>>()
            + self.marks.capacity() * std::mem::size_of::<Marks>()
            + self.result_payloads * std::mem::size_of::<Result<V, E>>()
    }

    /// About how many bytes the graph's tables hold beside its slots: the
    /// nodes' links, the projections' tables, the free list and the spare
    /// read buffers; their values are `footprint`'s. Every field is named,
    /// so a new one is not left out unweighed.
    pub fn table_bytes(&self) -> usize {
        use std::mem::size_of;
        let Graph {
            equivalent: _,
            slots,
            marks: _,
            free,
            clock: _,
            frames,
            projections,
            projections_capacity,
            direct,
            owner: _,
            tokens: _,
            spare,
            savepoints,
            stale_eager,
            changes: _,
            live: _,
            result_payloads: _,
            touched,
            touched_bits,
            tracks_sole: _,
            unweighed,
            sole: _,
            #[cfg(test)]
                oracle_activity: _,
            #[cfg(test)]
                oracle_cache_reports: _,
        } = self;
        let links: usize = slots
            .iter()
            .filter(|slot| slot.live)
            .map(|slot| slot.deps.heap_bytes() + slot.readers.capacity() * size_of::<Reader>())
            .sum();
        let observed_list = |list: &Vec<Observed<V, P>>| {
            list.capacity() * size_of::<Observed<V, P>>()
                + list
                    .iter()
                    .map(|observed| match &observed.fields {
                        Fields::Many { entries, index } => {
                            entries.capacity() * size_of::<(P, V)>()
                                + Count::Most.table(index.capacity(), size_of::<(P, usize)>())
                        }
                        Fields::Empty | Fields::One(_, _) => 0,
                    })
                    .sum::<usize>()
        };
        let observed: usize = projections.values().map(&observed_list).sum::<usize>()
            + frames
                .iter()
                .map(|frame| frame.reads.capacity() * size_of::<Read>() + observed_list(&frame.projections))
                .sum::<usize>();
        // `owner` is an `Rc<()>`: its allocation holds the counts alone.
        links
            + observed
            + 2 * size_of::<usize>()
            + Count::Most.table(
                (*projections_capacity).max(projections.capacity()),
                size_of::<(NodeId, Vec<Observed<V, P>>)>(),
            )
            + free.capacity() * size_of::<u32>()
            + spare.capacity() * size_of::<Vec<Read>>()
            + spare.iter().map(|reads| reads.capacity() * size_of::<Read>()).sum::<usize>()
            + frames.capacity() * size_of::<Frame<V, P>>()
            + direct.as_ref().map_or(0, |direct| direct.capacity() * size_of::<NodeId>())
            + savepoints.capacity() * size_of::<Vec<UndoEntry<V, E>>>()
            + savepoints.iter().map(|undo| undo.capacity() * size_of::<UndoEntry<V, E>>()).sum::<usize>()
            + stale_eager.capacity() * size_of::<NodeId>()
            + touched.capacity() * size_of::<u32>()
            + touched_bits.capacity() * size_of::<u64>()
            + unweighed.capacity() * size_of::<NodeId>()
    }

    /// Projected values can be owned by an active frame or a settled node.
    fn observed_values(&self) -> impl Iterator<Item = &Observed<V, P>> {
        self.projections
            .values()
            .flatten()
            .chain(self.frames.iter().flat_map(|frame| frame.projections.iter()))
    }

    /// Heap children of every projection key owner, including index keys.
    /// A caller with shared keys may deduplicate them in its real weigher.
    pub fn projection_keys(&self, mut weigh: impl FnMut(&P) -> usize) -> usize {
        let mut total = 0;
        for observed in self.observed_values() {
            match &observed.fields {
                Fields::Empty => {}
                Fields::One(key, _) => total += weigh(key),
                Fields::Many { entries, index } => {
                    total += entries.iter().map(|(key, _)| weigh(key)).sum::<usize>();
                    total += index.keys().map(&mut weigh).sum::<usize>();
                }
            }
        }
        total
    }

    /// The graph's table upper estimate and successful value heap children.
    /// This compatibility API does not weigh generic error payloads; a full
    /// result owner supplies their real weigher to `footprint_results`.
    pub fn footprint(&self, mut weigh: impl FnMut(&V) -> usize) -> usize {
        self.footprint_results(|result| match result {
            Ok(value) => weigh(value),
            Err(_) => 0,
        })
    }

    /// Table storage plus each retained result's caller-weighed heap children.
    /// The callback borrows successes and failures without cloning/pulling;
    /// projected values are successes. Slot/result inline bodies are already
    /// `slot_bytes`, undo bodies and projection bodies already table storage.
    /// No generic V/E heap size or overall bound is inferred from `size_of`.
    pub fn footprint_results(&self, mut weigh: impl FnMut(Result<&V, &E>) -> usize) -> usize {
        let mut total = self.table_bytes();
        for entry in self.savepoints.iter().flatten() {
            if let Some(result) = &entry.previous {
                total += weigh(result.as_ref());
            }
        }
        for slot in self.slots.iter().filter(|slot| slot.live) {
            if let Some(result) = slot.result.as_deref() {
                total += weigh(result.as_ref());
            }
        }
        for observed in self.observed_values() {
            match &observed.fields {
                Fields::Empty => {}
                Fields::One(_, value) => total += weigh(Ok(value)),
                Fields::Many { entries, .. } => {
                    total += entries.iter().map(|(_, value)| weigh(Ok(value))).sum::<usize>();
                }
            }
        }
        total
    }

    /// The results of the nodes whose results changed after the clock read
    /// `since`, as `weigh` counts them.
    pub fn changed_results(&self, since: u64, mut weigh: impl FnMut(&V) -> usize) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.live && slot.version > since)
            .map(|slot| match slot.result.as_deref() {
                Some(Ok(value)) => weigh(value),
                _ => 0,
            })
            .sum()
    }

    /// Number of live nodes.
    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether a read would become a computed node's dependency.
    pub(crate) fn is_computing(&self) -> bool {
        !self.frames.is_empty()
    }

    /// Starts noting the nodes read outside any computation; returns what
    /// was being noted, for `direct_reads` to restore.
    pub(crate) fn note_direct_reads(&mut self) -> Option<Vec<NodeId>> {
        self.direct.replace(Vec::new())
    }

    /// The nodes read outside any computation since `note_direct_reads`,
    /// which gave `outer`; noting goes on as it was before.
    pub(crate) fn direct_reads(&mut self, outer: Option<Vec<NodeId>>) -> Vec<NodeId> {
        std::mem::replace(&mut self.direct, outer).unwrap_or_default()
    }

    /// The nodes `roots` depend on, themselves included, through the
    /// dependencies their last computations read.
    pub(crate) fn reached(&self, roots: impl IntoIterator<Item = NodeId>) -> Reached {
        // Each reached slot's generation plus one; zero for one not reached.
        let mut reached = vec![0u32; self.slots.len()];
        let mut stack: Vec<NodeId> = roots.into_iter().collect();
        while let Some(id) = stack.pop() {
            let Some(slot) = self.slot(id) else { continue };
            let Some(mark) = reached.get_mut(id.index as usize) else { continue };
            if *mark != 0 {
                continue;
            }
            *mark = id.generation + 1;
            stack.extend(slot.deps.iter().map(|dep| dep.node));
        }
        Reached(reached)
    }

    /// Whether a source still has computed readers. Unlinked holes do
    /// not keep an external source, such as a clock, alive.
    pub(crate) fn has_readers(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|slot| slot.readers.len() > self.marks[id.index()].holes as usize)
    }

    /// Removes a node. Its dependents become stale; reading the removed id
    /// yields `ReadError::Removed`.
    pub fn remove(&mut self, id: NodeId) {
        if self.slot(id).is_none() {
            return;
        }
        self.changes += 1;
        self.live -= 1;
        if self.marks.get(id.index as usize).is_some_and(|marks| marks.projected) {
            projection_lookup();
            self.projections.remove(&id);
        }
        if self.slot(id).is_some_and(|slot| slot.owned) {
            self.touch(id.index);
        }
        let Some(slot) = self.slot_mut(id) else { return };
        slot.live = false;
        slot.owned = false;
        slot.generation = slot.generation.wrapping_add(1);
        let materialized = slot.result.take().is_some();
        let sole = std::mem::take(&mut slot.sole) as usize;
        self.sole -= sole;
        self.result_payloads -= usize::from(materialized);
        let Some(slot) = self.slots.get_mut(id.index as usize) else { return };
        let deps = std::mem::take(&mut slot.deps);
        let readers = std::mem::take(&mut slot.readers);
        for dep in deps.iter().copied() {
            self.unlink(dep.node, dep.at, id);
        }
        self.mark_dependents(live_readers(&readers).collect());
        self.free.push(id.index);
    }

    /// Takes `reader` out of `node`'s readers, where its dependency says it
    /// is; the others keep their order. A list more than half holes is
    /// packed, and the moved readers' dependencies learn their new places.
    fn unlink(&mut self, node: NodeId, at: u32, reader: NodeId) {
        let Some((slot, marks)) = self.parts_mut(node) else { return };
        let Some(entry) = slot.readers.get_mut(at as usize).filter(|r| r.node == reader && r.dep != HOLE)
        else {
            return;
        };
        entry.dep = HOLE;
        marks.holes += 1;
        if marks.holes as usize * 2 <= slot.readers.len() {
            return;
        }
        self.pack_readers(node);
    }

    /// Retains native reader order and repairs every moved back-reference.
    fn pack_readers(&mut self, node: NodeId) {
        let Some((slot, marks)) = self.parts_mut(node) else { return };
        marks.holes = 0;
        let mut readers = std::mem::take(&mut slot.readers);
        readers.retain(|r| r.dep != HOLE);
        for (place, r) in readers.iter().enumerate() {
            if let Some(dep) = self.slot_mut(r.node).and_then(|s| s.deps.get_mut(r.dep as usize)) {
                dep.at = place as u32;
            }
        }
        if let Some(slot) = self.slot_mut(node) {
            slot.readers = readers;
        }
    }

    /// Reads a node's value without recording a dependency when no
    /// computation is running, or as a dependency of the running one.
    pub fn read<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<V, ReadError<E>> {
        self.read_value(id, compute, false).map(|(value, _)| value)
    }

    /// Reserve the normal read position before evaluating a selector. Only a
    /// previously successful consumer can refine it; a cold read stays whole.
    pub(crate) fn read_deferred<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<(V, Option<ReadTicket>), ReadError<E>> {
        self.read_value(id, compute, true)
    }

    fn read_value<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
        deferred: bool,
    ) -> Result<(V, Option<ReadTicket>), ReadError<E>> {
        if self.frames.is_empty()
            && let Some(direct) = &mut self.direct
        {
            direct.push(id);
        }
        self.ensure(id, compute)?;
        let slot = self.slot(id).ok_or(ReadError::Removed)?;
        let version = slot.version;
        let result = slot.result.as_deref().cloned();
        let mut ticket = None;
        if let Some(frame) = self.frames.last_mut()
            && let Some(marks) = self.marks.get_mut(id.index as usize)
        {
            let first = marks.read_by != frame.token;
            let at = if first {
                let at = frame.reads.len();
                frame.reads.push(Read { node: id, version, outer: marks.read_by });
                marks.read_by = frame.token;
                Some(at)
            } else {
                None
            };
            if deferred && frame.warm && matches!(&result, Some(Ok(_))) {
                let at = at.unwrap_or_else(|| {
                    frame.reads.iter().position(|read| read.node == id).unwrap_or(frame.reads.len())
                });
                let observed = frame.projections.iter().position(|observed| observed.at == at);
                let entry = if first {
                    frame.projections.push(Observed { at, pending: 0, fields: Fields::Empty });
                    frame.projections.last_mut()
                } else {
                    observed.and_then(|i| frame.projections.get_mut(i))
                };
                if let Some(entry) = entry {
                    entry.pending += 1;
                    ticket = Some(ReadTicket { owner: self.owner.clone(), frame: frame.token, at, version });
                }
            } else if let Some(i) = frame
                .projections
                .iter()
                .position(|observed| frame.reads.get(observed.at).is_some_and(|read| read.node == id))
            {
                frame.projections.swap_remove(i);
            }
        }
        match result {
            Some(Ok(value)) => Ok((value, ticket)),
            Some(Err(error)) => Err(ReadError::Failed(error)),
            None => Err(ReadError::Removed),
        }
    }

    pub(crate) fn refine<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        ticket: ReadTicket,
        value: &V,
        key: Option<P>,
        compute: &C,
    ) {
        if !Rc::ptr_eq(&self.owner, &ticket.owner) {
            return;
        }
        let version = self
            .frames
            .last()
            .and_then(|frame| frame.reads.get(ticket.at))
            .and_then(|read| self.version(read.node));
        let Some(frame) = self.frames.last_mut().filter(|frame| frame.token == ticket.frame) else { return };
        let Some(i) = frame.projections.iter().position(|observed| observed.at == ticket.at) else { return };
        if version != Some(ticket.version)
            || frame.reads.get(ticket.at).is_none_or(|read| read.version != ticket.version)
        {
            frame.projections.swap_remove(i);
            return;
        }
        let entry = &mut frame.projections[i];
        if let Some(key) = key {
            if entry.fields.contains(&key) {
                entry.pending -= 1;
                return;
            }
            if let Some(observed) = compute.project(value, &key) {
                entry.fields.insert(key, observed.clone());
                entry.pending -= 1;
                return;
            }
        }
        frame.projections.swap_remove(i);
    }

    /// Brings a node up to date without recording a dependency.
    fn ensure<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<(), ReadError<E>> {
        let (kind, state) = match self.slot(id) {
            Some(slot) => (slot.kind, slot.state),
            None => return Err(ReadError::Removed),
        };
        #[cfg(test)]
        let oracle = self.marks.get(id.index()).is_some_and(|marks| marks.oracle_recompute);
        #[cfg(not(test))]
        let oracle = false;
        match state {
            State::Clean if !oracle => return Ok(()),
            State::Computing => return Err(ReadError::Cycle),
            State::Clean | State::Stale => {}
        }
        if kind == Kind::Cell {
            if let Some(slot) = self.slot_mut(id) {
                slot.state = State::Clean;
            }
            return Ok(());
        }
        if !oracle
            && self.slot(id).is_some_and(|slot| slot.result.is_some())
            && !self.deps_changed(id, compute)?
        {
            if let Some(slot) = self.slot_mut(id) {
                slot.state = State::Clean;
            }
            return Ok(());
        }
        self.recompute(id, compute)
    }

    /// Pulls the node's recorded dependencies in order and reports whether
    /// any of them now has a different version.
    fn deps_changed<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<bool, ReadError<E>> {
        if let Some(slot) = self.slot_mut(id) {
            // Guard against re-entering this node through its own deps.
            slot.state = State::Computing;
        }
        let deps = self.slot(id).map(|slot| slot.deps.clone()).unwrap_or_default();
        #[cfg(test)]
        if self.slot(id).is_some_and(|slot| deps.as_ptr() != slot.deps.as_ptr()) {
            DEPENDENCY_SNAPSHOT_BYTES
                .with(|bytes| bytes.set(bytes.get() + deps.len() * std::mem::size_of::<Dep>()));
        }
        let mut changed = false;
        for (at, Dep { node: dep, version: seen, .. }) in deps.iter().copied().enumerate() {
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
                let projected = self.marks.get(id.index as usize).is_some_and(|marks| marks.projected);
                let unchanged = projected
                    .then(|| {
                        projection_lookup();
                        self.projections.get(&id)
                    })
                    .flatten()
                    .and_then(|observed| observed.iter().find(|observed| observed.at == at))
                    .is_some_and(|observed| {
                        self.slot(dep).and_then(|slot| slot.result.as_deref()).is_some_and(
                            |result| matches!(result, Ok(value) if observed.fields.unchanged(value, compute, self.equivalent)),
                        )
                    });
                if !unchanged {
                    changed = true;
                    break;
                }
                let version = self.version(dep).unwrap_or(seen);
                if let Some(edge) = self.slot_mut(id).and_then(|slot| slot.deps.get_mut(at)) {
                    edge.version = version;
                }
            }
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.state = State::Stale;
        }
        Ok(changed)
    }

    fn recompute<C: Compute<V, E, P> + ?Sized>(
        &mut self,
        id: NodeId,
        compute: &mut C,
    ) -> Result<(), ReadError<E>> {
        #[cfg(test)]
        if let Some(marks) = self.marks_mut(id) {
            marks.oracle_recompute = false;
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.state = State::Computing;
        }
        self.tokens += 1;
        let reads = self.spare.pop().unwrap_or_default();
        let warm = self.slot(id).is_some_and(|slot| matches!(slot.result.as_deref(), Some(Ok(_))))
            && self.marks_mut(id).is_some_and(|marks| !marks.retrying);
        // Most nodes never project a read: they skip the side table.
        let projected = self.marks_mut(id).is_some_and(|marks| std::mem::take(&mut marks.projected));
        let mut projections = if projected {
            projection_lookup();
            self.projections.remove(&id).unwrap_or_default()
        } else {
            Vec::new()
        };
        projections.clear();
        self.frames.push(Frame { token: self.tokens, reads, warm, projections });
        let outcome = compute.compute(self, id);
        if let Some(marks) = self.marks_mut(id) {
            marks.retrying = outcome.is_err();
        }
        let frame = self.frames.pop();
        let (mut reads, mut projections) =
            frame.map(|frame| (frame.reads, frame.projections)).unwrap_or_default();
        if outcome.is_ok() {
            projections.retain(|observed| observed.pending == 0 && !matches!(observed.fields, Fields::Empty));
        } else {
            projections.clear();
        }
        for read in &reads {
            if let Some(marks) = self.marks_mut(read.node) {
                marks.read_by = read.outer;
            }
        }
        let deps = self.slot(id).is_some().then(|| self.relink(id, &reads));
        reads.clear();
        self.spare.push(reads);
        let Some(deps) = deps else { return Err(ReadError::Removed) };
        if !projections.is_empty() {
            if let Some(marks) = self.marks_mut(id) {
                marks.projected = true;
            }
            projection_lookup();
            self.projections.insert(id, projections);
            self.projections_capacity = self.projections_capacity.max(self.projections.capacity());
        }

        let result = match outcome {
            Ok(value) => Ok(value),
            Err(ReadError::Failed(error)) => Err(error),
            Err(ReadError::Cycle) => {
                // A cycle leaves the node stale so a later read retries it.
                if let Some(slot) = self.slot_mut(id) {
                    slot.state = State::Stale;
                    slot.deps = deps;
                }
                return Err(ReadError::Cycle);
            }
            Err(ReadError::Removed) => {
                if let Some(slot) = self.slot_mut(id) {
                    slot.state = State::Stale;
                    slot.deps = deps;
                }
                return Err(ReadError::Removed);
            }
        };
        self.clock += 1;
        let clock = self.clock;
        let mut replaced = None;
        let mut materialized = false;
        let equivalent = self.equivalent;
        if let Some(slot) = self.slot_mut(id) {
            let same = match (slot.result.as_deref(), &result) {
                (Some(Ok(kept)), Ok(new)) => equivalent(kept, new),
                (kept, new) => kept == Some(new),
            };
            if !same {
                materialized = slot.result.is_none();
                replaced = Some(slot.replace_result(Some(result)));
                slot.version = clock;
            }
            slot.deps = deps;
            slot.state = State::Clean;
        }
        self.result_payloads += usize::from(materialized);
        if let Some(old) = replaced {
            self.changed_result(id);
            if let Some(Ok(old)) = old {
                compute.replaced(old);
            }
        }
        Ok(())
    }

    /// Makes a computation's reads the dependencies of `id`, which is
    /// live. `id` keeps its place among the readers of a node it read
    /// again, joins the end of the readers of a node it read first now, and
    /// leaves those of a node it no longer reads.
    fn relink(&mut self, id: NodeId, reads: &[Read]) -> Dependencies {
        let old = self.slot_mut(id).map(|slot| std::mem::take(&mut slot.deps)).unwrap_or_default();
        if old.len() == reads.len() && old.iter().zip(reads).all(|(dep, read)| dep.node == read.node) {
            // The same reads in the same order: every place stays.
            let mut deps = old;
            for (dep, read) in deps.iter_mut().zip(reads) {
                dep.version = read.version;
            }
            return deps;
        }
        for (place, dep) in old.iter().enumerate() {
            if let Some(marks) = self.marks_mut(dep.node) {
                marks.linking = place as u32 + 1;
            }
        }
        let mut deps = Vec::with_capacity(reads.len());
        for (place, read) in reads.iter().enumerate() {
            let place = place as u32;
            let at = match self.parts_mut(read.node) {
                Some((slot, marks)) => {
                    let kept =
                        marks.linking.checked_sub(1).and_then(|i| old.get(i as usize)).map(|dep| dep.at);
                    marks.linking = 0;
                    match kept.and_then(|at| slot.readers.get_mut(at as usize).map(|r| (at, r))) {
                        Some((at, reader)) if reader.node == id && reader.dep != HOLE => {
                            reader.dep = place;
                            at
                        }
                        _ => {
                            slot.readers.push(Reader { node: id, dep: place });
                            slot.readers.len() as u32 - 1
                        }
                    }
                }
                None => UNLINKED,
            };
            deps.push(Dep { node: read.node, version: read.version, at });
        }
        for dep in old.iter() {
            let dropped =
                self.marks_mut(dep.node).is_some_and(|marks| std::mem::take(&mut marks.linking) != 0);
            if dropped {
                self.unlink(dep.node, dep.at, id);
            }
        }
        deps.into()
    }

    /// Writes a cell. Returns whether the value changed according to this
    /// graph's comparison (07 §5.3 item 4). Writing a non-cell is ignored.
    pub fn write(&mut self, id: NodeId, value: V) -> bool {
        let Some(slot) = self.slot(id) else { return false };
        if slot.kind != Kind::Cell {
            return false;
        }
        if matches!(slot.result.as_deref(), Some(Ok(current)) if (self.equivalent)(current, &value)) {
            return false;
        }
        let previous = slot.result.as_deref().cloned();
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
        let (dependents, owned, before, after) = match self.slot_mut(id) {
            Some(slot) => {
                let before = usize::from(slot.result.is_some());
                drop(slot.replace_result(result));
                slot.version = clock;
                slot.state = State::Clean;
                (
                    live_readers(&slot.readers).collect(),
                    slot.owned,
                    before,
                    usize::from(slot.result.is_some()),
                )
            }
            None => return,
        };
        self.result_payloads = self.result_payloads - before + after;
        self.changed_result(id);
        if owned {
            self.touch(id.index);
        }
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
            stack.extend(live_readers(&slot.readers));
            let (eager, owned) = (slot.eager, slot.owned);
            // Most nodes are lazy and unowned; only those need their marks.
            if eager
                && let Some(marks) = self.marks.get_mut(id.index as usize)
                && !marks.queued
            {
                marks.queued = true;
                self.stale_eager.push(id);
            }
            if owned {
                self.touch(id.index);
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

/// The readers in a readers list, in order, without its holes.
fn live_readers(readers: &[Reader]) -> impl Iterator<Item = NodeId> + '_ {
    readers.iter().filter(|r| r.dep != HOLE).map(|r| r.node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    type G = Graph<i64, String>;
    type Rule = Box<dyn Fn(&mut G, &mut Formulas) -> Result<i64, ReadError<String>>>;

    #[test]
    fn unchanged_dependency_validation_shares_its_snapshot() {
        for width in [32, 256, 2_048] {
            let mut graph = G::new();
            let mut formulas = Formulas::default();
            let source = graph.cell(0);
            let stable = rule(&mut formulas, &mut graph, move |g, f| {
                let _ = g.read(source, f)?;
                Ok(0)
            });
            let cells: Vec<_> = (0..width).map(|_| graph.cell(1)).collect();
            let parent = rule(&mut formulas, &mut graph, move |g, f| {
                let mut sum = g.read(stable, f)?;
                for &cell in &cells {
                    sum += g.read(cell, f)?;
                }
                Ok(sum)
            });
            assert_eq!(Runner(&mut formulas).read(&mut graph, parent), Ok(width));
            graph.write(source, 1);
            take_dependency_snapshot_bytes();
            assert_eq!(Runner(&mut formulas).read(&mut graph, parent), Ok(width));
            let copied = take_dependency_snapshot_bytes();
            assert_eq!(formulas.runs[&parent], 1, "the unchanged parent must not recompute");
            assert_eq!(copied, 0, "validation copied a dependency snapshot of width {width}");
        }
    }

    #[test]
    fn cold_graph_cells_do_not_embed_a_dependency_vector_header() {
        for count in [32, 256, 2_048] {
            let mut graph = G::new();
            let mut last = graph.cell(0);
            for _ in 1..count {
                last = graph.cell(0);
            }
            let slot = graph.slot(last).unwrap();
            assert!(slot.deps.is_empty());
            // This compares actual native in-slot storage, not a new
            // renderer/component budget or an invented memory estimate.
            assert_eq!(
                std::mem::size_of_val(&slot.deps),
                std::mem::size_of::<Option<Rc<[Dep]>>>(),
                "cold cells carry a Vec dependency header at scale {count}"
            );
        }
    }

    #[test]
    fn cold_graph_slot_memory_is_independent_of_result_payload_size() {
        use desen_counting_allocator::held;
        struct Fill<const N: usize>;
        impl<const N: usize> Compute<[u8; N], String> for Fill<N> {
            fn compute(
                &mut self,
                _graph: &mut Graph<[u8; N], String>,
                _node: NodeId,
            ) -> Result<[u8; N], ReadError<String>> {
                Ok([7; N])
            }
        }
        for nodes in [32_usize, 256, 2_048] {
            let mut small = Graph::<[u8; 1], String>::new();
            for _ in 0..nodes {
                small.derived();
            }
            let before = held();
            let mut large = Graph::<[u8; 512], String>::new();
            let first = large.derived();
            for _ in 1..nodes {
                large.derived();
            }
            let cold = usize::try_from(held() - before).unwrap();
            // BASE's untouched cold slots embed their entire Result body.
            assert_eq!(
                large.slot_bytes(),
                small.slot_bytes(),
                "cold metadata scales with an uncomputed payload"
            );
            assert!(large.slot_bytes() <= cold && cold <= large.slot_bytes() + large.footprint(|_| 0));
            assert_eq!(large.read(first, &mut Fill::<512>), Ok([7; 512]));
            let warm = usize::try_from(held() - before).unwrap();
            assert!(
                warm <= large.slot_bytes() + large.footprint(|_| 0),
                "a materialized result body was omitted"
            );
            let cached = held();
            for _ in 0..8 {
                assert_eq!(large.read(first, &mut Fill::<512>), Ok([7; 512]));
            }
            assert_eq!(held(), cached, "quiet reads retained another result allocation");
            let cell = large.cell([3; 512]);
            let at = large.stored_cell(cell).unwrap() as *const [u8; 512];
            let cached = held();
            for byte in 4..12 {
                assert!(large.write(cell, [byte; 512]));
                assert_eq!(
                    large.stored_cell(cell).unwrap() as *const [u8; 512],
                    at,
                    "warm writes replaced the result box"
                );
            }
            assert_eq!(held(), cached, "warm cell writes retained new allocation");
            large.savepoint();
            large.write(cell, [99; 512]);
            large.rollback_savepoint();
            assert_eq!(large.read(cell, &mut Fill::<512>), Ok([11; 512]));
            assert_eq!(large.stored_cell(cell).unwrap() as *const [u8; 512], at);
            let slots = large.slot_bytes();
            assert_eq!(large.invalidate(first), Some(Ok([7; 512])));
            assert_eq!(
                slots - large.slot_bytes(),
                std::mem::size_of::<Result<[u8; 512], String>>(),
                "invalidation retained an unused result body"
            );
            assert_eq!(large.read(first, &mut Fill::<512>), Ok([7; 512]));
        }
    }

    #[test]
    fn active_projection_owners_are_weighed_before_computation_finishes() {
        use desen_counting_allocator::held;
        struct Projector {
            data: NodeId,
            inspected: bool,
        }
        impl Compute<String, String, String> for Projector {
            fn project<'v>(&self, value: &'v String, key: &String) -> Option<&'v String> {
                (!key.is_empty()).then_some(value)
            }
            fn compute(
                &mut self,
                graph: &mut Graph<String, String, String>,
                _node: NodeId,
            ) -> Result<String, ReadError<String>> {
                let (value, ticket) = graph.read_deferred(self.data, self)?;
                if let Some(ticket) = ticket {
                    let before = graph.footprint(String::capacity) + graph.projection_keys(String::capacity);
                    let left = "left".repeat(value.len());
                    let left_bytes = left.capacity();
                    graph.refine(ticket, &value, Some(left), self);
                    // BASE omits the real active frame's projection key.
                    assert!(
                        graph.projection_keys(String::capacity) >= left_bytes,
                        "an active projection key disappeared from its owner"
                    );
                    let after = graph.footprint(String::capacity) + graph.projection_keys(String::capacity);
                    assert!(
                        after - before >= left_bytes + value.capacity(),
                        "an active projected result disappeared from its owner"
                    );
                    let (value, ticket) = graph.read_deferred(self.data, self)?;
                    let right = "right".repeat(value.len());
                    let right_bytes = right.capacity();
                    graph.refine(ticket.expect("a second warm projection"), &value, Some(right), self);
                    let mut owners = 0;
                    let keys = graph.projection_keys(|key| {
                        owners += 1;
                        key.capacity()
                    });
                    assert_eq!(owners, 4, "entry and index each own both String keys");
                    assert!(keys >= 2 * (left_bytes + right_bytes));
                    self.inspected = true;
                }
                Ok("ready".to_string())
            }
        }
        for len in [32_usize, 256, 2_048] {
            let before = held();
            let mut graph = Graph::<String, String, String>::new();
            let data = graph.cell("a".repeat(len));
            let node = graph.derived();
            let mut projector = Projector { data, inspected: false };
            assert_eq!(graph.read(node, &mut projector), Ok("ready".to_string()));
            graph.write(data, "b".repeat(len));
            assert_eq!(graph.read(node, &mut projector), Ok("ready".to_string()));
            assert!(projector.inspected, "the native warm projection path did not run");
            let allocated = usize::try_from(held() - before).unwrap();
            let upper = graph.slot_bytes()
                + graph.footprint(String::capacity)
                + graph.projection_keys(String::capacity);
            assert!(
                upper >= allocated,
                "graph upper {upper} omitted native owners from {allocated} allocated bytes"
            );
            let mut owners = 0;
            graph.projection_keys(|key| {
                owners += 1;
                key.capacity()
            });
            assert_eq!(owners, 4, "settled projection ownership differs from active ownership");
        }
    }

    /// Formulas over other nodes; counts computations per node and logs
    /// them in the order they end.
    #[derive(Default)]
    struct Formulas {
        rules: BTreeMap<NodeId, Rule>,
        runs: BTreeMap<NodeId, u32>,
        ended: Vec<NodeId>,
    }

    struct Runner<'a>(&'a mut Formulas);

    impl Compute<i64, String> for Formulas {
        fn compute(&mut self, graph: &mut G, node: NodeId) -> Result<i64, ReadError<String>> {
            *self.runs.entry(node).or_default() += 1;
            let rule = self.rules.remove(&node).ok_or(ReadError::Removed)?;
            let result = rule(graph, self);
            self.rules.insert(node, rule);
            self.ended.push(node);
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

    /// A node whose formula changed outside the graph computes again when
    /// invalidated, even with no dependencies, and its readers follow.
    #[test]
    fn an_invalidated_node_computes_again_and_its_readers_follow() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let constant = std::rc::Rc::new(std::cell::Cell::new(1));
        let read = constant.clone();
        let line = rule(&mut formulas, &mut graph, move |_, _| Ok(read.get()));
        let reader = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(line, f)? * 10));
        assert_eq!(Runner(&mut formulas).read(&mut graph, reader), Ok(10));
        constant.set(2);
        assert_eq!(Runner(&mut formulas).read(&mut graph, reader), Ok(10), "nothing in the graph changed");
        graph.invalidate(line);
        assert_eq!(Runner(&mut formulas).read(&mut graph, reader), Ok(20));
        assert_eq!((formulas.runs[&line], formulas.runs[&reader]), (2, 2));
    }

    /// A graph that keeps what its results hold alone counts each result
    /// once it is weighed, takes it off when the result changes, is
    /// invalidated or removed, and weighs only the results that changed.
    #[test]
    fn sole_bytes_follow_the_results_the_graph_holds() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(10);
        graph.track_sole();
        let b = graph.cell(20);
        let double = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? * 2));
        let weighed = std::cell::Cell::new(0);
        let weigh = |value: &i64| {
            weighed.set(weighed.get() + 1);
            usize::try_from(*value).unwrap_or(0)
        };
        assert_eq!(graph.settle_sole(weigh), 30, "a cell made before tracking is weighed too");
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(20));
        assert_eq!(graph.settle_sole(weigh), 50);
        assert_eq!(weighed.get(), 3, "only the new result was weighed again");
        graph.write(a, 5);
        assert_eq!(graph.sole_bytes(), 40, "a changed result is no longer counted");
        assert_eq!(Runner(&mut formulas).read(&mut graph, double), Ok(10));
        assert_eq!(graph.settle_sole(weigh), 35);
        graph.remove(b);
        assert_eq!(graph.sole_bytes(), 15);
        assert!(graph.invalidate(double).is_some());
        assert_eq!(graph.sole_bytes(), 5);
        assert_eq!(graph.settle_sole(weigh), 5);
        graph.savepoint();
        graph.write(a, 7);
        assert_eq!(graph.settle_sole(weigh), 7);
        graph.rollback_savepoint();
        assert_eq!(graph.sole_bytes(), 0, "a result a rollback replaced is still counted");
        assert_eq!(graph.settle_sole(weigh), 5, "the result a rollback restored is not weighed");
        let untracked = &mut G::new();
        untracked.cell(7);
        assert_eq!(untracked.settle_sole(weigh), 0, "an untracked graph weighs nothing");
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
        use crate::value::Value;
        struct Projector {
            data: NodeId,
            mode: NodeId,
            runs: usize,
        }
        impl Compute<Value, String, String> for Projector {
            fn project<'v>(&self, value: &'v Value, key: &String) -> Option<&'v Value> {
                let Value::Record(record) = value else { return None };
                record.get(key)
            }
            fn compute(
                &mut self,
                g: &mut Graph<Value, String, String>,
                node: NodeId,
            ) -> Result<Value, ReadError<String>> {
                self.runs += 1;
                match g.read(self.mode, self)? {
                    Value::Number(1.0) => return g.read(node, self),
                    Value::Number(2.0) => return Err(ReadError::Removed),
                    _ => {}
                }
                let (value, ticket) = g.read_deferred(self.data, self)?;
                if let Some(ticket) = ticket {
                    g.refine(ticket, &value, Some("a".into()), self);
                }
                Ok(match value {
                    Value::Record(record) => record.get("a").cloned().unwrap_or(Value::None),
                    _ => Value::None,
                })
            }
        }
        let data = |unused| {
            Value::record(
                [(Rc::from("a"), Value::Number(1.0)), (Rc::from("unused"), Value::Number(unused))]
                    .into_iter()
                    .collect(),
            )
        };
        for failure in [1.0, 2.0] {
            let mut g = Graph::new();
            let mut p = Projector { data: g.cell(data(0.0)), mode: g.cell(Value::Number(0.0)), runs: 0 };
            let node = g.derived();
            assert_eq!(g.read(node, &mut p), Ok(Value::Number(1.0)));
            g.write(p.data, data(1.0));
            assert_eq!(g.read(node, &mut p), Ok(Value::Number(1.0)));
            g.write(p.mode, Value::Number(failure));
            assert!(g.read(node, &mut p).is_err());
            g.write(p.mode, Value::Number(0.0));
            assert_eq!(g.read(node, &mut p), Ok(Value::Number(1.0)));
            assert!(!g.projections.contains_key(&node), "retry after cycle/removal reads whole");
            let before = p.runs;
            g.write(p.data, data(2.0));
            assert_eq!(g.read(node, &mut p), Ok(Value::Number(1.0)));
            assert_eq!(p.runs, before + 1);
        }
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

    fn deps_of(graph: &G, id: NodeId) -> Vec<NodeId> {
        graph.slot(id).map(|slot| slot.deps.iter().map(|dep| dep.node).collect()).unwrap_or_default()
    }

    fn readers_of(graph: &G, id: NodeId) -> Vec<NodeId> {
        graph.slot(id).map(|slot| live_readers(&slot.readers).collect()).unwrap_or_default()
    }

    /// Every dependency and its reader entry point at each other, holes are
    /// counted and at most half of a list, and no computation's marks are
    /// left behind.
    fn check_links(graph: &G) {
        assert!(graph.frames.is_empty());
        assert_eq!(graph.len(), graph.slots.iter().filter(|slot| slot.live).count());
        for (index, slot) in graph.slots.iter().enumerate().filter(|(_, slot)| slot.live) {
            let id = NodeId { index: index as u32, generation: slot.generation };
            let marks = graph.marks[index];
            assert_eq!((marks.read_by, marks.linking), (0, 0), "{id}");
            for (place, dep) in slot.deps.iter().enumerate() {
                assert!(
                    slot.deps[..place].iter().all(|d| d.node != dep.node),
                    "{id} reads {} twice",
                    dep.node
                );
                if let Some(read) = graph.slot(dep.node) {
                    let reader = read.readers.get(dep.at as usize);
                    assert!(
                        reader.is_some_and(|r| r.node == id && r.dep as usize == place),
                        "{id} → {}",
                        dep.node
                    );
                }
            }
            let holes = slot.readers.iter().filter(|r| r.dep == HOLE).count();
            assert_eq!(holes, marks.holes as usize, "{id}");
            assert!(holes * 2 <= slot.readers.len(), "{id}: {holes} holes of {}", slot.readers.len());
            for (at, reader) in slot.readers.iter().enumerate().filter(|(_, r)| r.dep != HOLE) {
                let dep = graph.slot(reader.node).and_then(|r| r.deps.get(reader.dep as usize));
                assert!(dep.is_some_and(|d| d.node == id && d.at as usize == at), "{} → {id}", reader.node);
            }
        }
    }

    #[test]
    fn a_computation_records_each_read_once() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let a = graph.cell(1);
        let b = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? + 1));
        let n = rule(&mut formulas, &mut graph, move |g, f| {
            Ok(g.read(a, f)? + g.read(b, f)? + g.read(a, f)? + g.read(b, f)?)
        });
        assert_eq!(Runner(&mut formulas).read(&mut graph, n), Ok(6));
        assert_eq!(deps_of(&graph, n), [a, b]);
        assert_eq!(deps_of(&graph, b), [a]);
        assert_eq!(readers_of(&graph, a), [b, n], "in the order their computations ended");
        check_links(&graph);
        graph.write(a, 2);
        assert_eq!(Runner(&mut formulas).read(&mut graph, n), Ok(10));
        assert_eq!((formulas.runs[&b], formulas.runs[&n]), (2, 2));
        assert_eq!(readers_of(&graph, a), [b, n], "readers that read again keep their places");
        check_links(&graph);
    }

    /// Nested computations that read the same nodes as the one around them
    /// leave its marks as they were.
    #[test]
    fn a_computation_with_many_reads_records_each_once() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let cells: Vec<NodeId> = (0..20).map(|i| graph.cell(i)).collect();
        let (early, late) = (cells[..4].to_vec(), cells[4..].to_vec());
        let inner = rule(&mut formulas, &mut graph, move |g, f| {
            let mut sum = 0;
            for cell in early.iter().chain(&late).rev() {
                sum += g.read(*cell, f)?;
            }
            Ok(sum)
        });
        let all = cells.clone();
        let outer = rule(&mut formulas, &mut graph, move |g, f| {
            let mut sum = 0;
            for (i, cell) in all.iter().enumerate() {
                sum += g.read(*cell, f)?;
                if i == 2 || i == 12 {
                    sum += g.read(inner, f)?;
                }
                sum += g.read(all[i / 2], f)?;
            }
            Ok(sum)
        });
        assert!(Runner(&mut formulas).read(&mut graph, outer).is_ok());
        let mut expected = cells[..3].to_vec();
        expected.push(inner);
        expected.extend(&cells[3..]);
        assert_eq!(deps_of(&graph, outer), expected);
        assert_eq!(deps_of(&graph, inner), cells.iter().rev().copied().collect::<Vec<_>>());
        check_links(&graph);
        graph.write(cells[15], 100);
        assert!(Runner(&mut formulas).read(&mut graph, outer).is_ok());
        assert_eq!(deps_of(&graph, outer), expected);
        assert_eq!((formulas.runs[&inner], formulas.runs[&outer]), (2, 2));
        check_links(&graph);
    }

    #[test]
    fn eager_nodes_are_queued_once_until_taken() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let (a, b) = (graph.cell(1), graph.cell(2));
        let both = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? + g.read(b, f)?));
        let only_a = rule(&mut formulas, &mut graph, move |g, f| g.read(a, f));
        graph.set_eager(both, true);
        graph.set_eager(both, true);
        graph.set_eager(only_a, true);
        assert_eq!(graph.take_stale_eager(), [both, only_a]);
        for node in [both, only_a] {
            Runner(&mut formulas).read(&mut graph, node).unwrap();
        }
        graph.write(b, 3);
        graph.write(a, 4);
        graph.set_eager(both, true);
        assert_eq!(graph.take_stale_eager(), [both, only_a]);
        assert!(graph.take_stale_eager().is_empty());
        for node in [both, only_a] {
            Runner(&mut formulas).read(&mut graph, node).unwrap();
        }
        graph.write(a, 5);
        graph.remove(only_a);
        let reused = rule(&mut formulas, &mut graph, move |g, f| g.read(b, f));
        assert_eq!(reused.index, only_a.index, "the removed node's slot");
        graph.set_eager(reused, true);
        assert_eq!(graph.take_stale_eager(), [both, reused], "a removed node is not reported");
    }

    /// Nodes that leave the projections table leave its buckets in place:
    /// its part of the graph's tables never weighs less than letting the
    /// table go frees.
    #[test]
    fn projections_are_weighed_from_above_after_removals() {
        use crate::value::Value;
        struct Projector {
            data: NodeId,
        }
        impl Compute<Value, String, String> for Projector {
            fn project<'v>(&self, value: &'v Value, key: &String) -> Option<&'v Value> {
                let Value::Record(record) = value else { return None };
                record.get(key)
            }
            fn compute(
                &mut self,
                g: &mut Graph<Value, String, String>,
                _node: NodeId,
            ) -> Result<Value, ReadError<String>> {
                let (value, ticket) = g.read_deferred(self.data, self)?;
                if let Some(ticket) = ticket {
                    g.refine(ticket, &value, Some("a".into()), self);
                }
                Ok(match value {
                    Value::Record(record) => record.get("a").cloned().unwrap_or(Value::None),
                    _ => Value::None,
                })
            }
        }
        let data = |b: f64| {
            Value::record(
                [(Rc::from("a"), Value::Number(1.0)), (Rc::from("b"), Value::Number(b))]
                    .into_iter()
                    .collect(),
            )
        };
        let mut g = Graph::new();
        let mut p = Projector { data: g.cell(data(0.0)) };
        let nodes: Vec<NodeId> = (0..896).map(|_| g.derived()).collect();
        for b in [1.0, 2.0] {
            for &node in &nodes {
                assert_eq!(g.read(node, &mut p), Ok(Value::Number(1.0)));
            }
            g.write(p.data, data(b));
        }
        for &node in nodes.iter().filter(|node| node.index % 4 != 0) {
            g.remove(node);
        }
        // The table was full, so most removals left tombstones.
        assert!(2 * g.projections.capacity() < g.projections_capacity, "the removals kept the capacity");
        let with = g.table_bytes();
        let projections = std::mem::take(&mut g.projections);
        g.projections_capacity = 0;
        let part = with - g.table_bytes();
        let before = desen_counting_allocator::held();
        drop(projections);
        let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
        assert!(part >= freed, "the projections weigh {part} and hold {freed}");
    }

    #[test]
    fn nodes_without_projections_never_use_their_table() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let cells: Vec<NodeId> = (0..20).map(|i| graph.cell(i)).collect();
        let sum = {
            let cells = cells.clone();
            rule(&mut formulas, &mut graph, move |g, f| {
                let mut total = 0;
                for &cell in &cells {
                    total += g.read(cell, f)?;
                }
                Ok(total)
            })
        };
        let doubled = rule(&mut formulas, &mut graph, move |g, f| Ok(2 * g.read(sum, f)?));
        PROJECTION_LOOKUPS.with(|lookups| lookups.set(0));
        for step in 0..30 {
            graph.write(cells[step % 20], 100 + step as i64);
            assert!(Runner(&mut formulas).read(&mut graph, doubled).is_ok());
        }
        graph.remove(doubled);
        graph.remove(sum);
        assert_eq!(PROJECTION_LOOKUPS.with(|lookups| lookups.get()), 0, "the side table was used");
    }

    #[test]
    fn owners_are_reported_once_whenever_their_nodes_may_read_differently() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let (a, b) = (graph.cell(1), graph.cell(2));
        let sum = rule(&mut formulas, &mut graph, move |g, f| Ok(g.read(a, f)? + g.read(b, f)?));
        let only_b = rule(&mut formulas, &mut graph, move |g, f| g.read(b, f));
        let mut taken = Vec::new();
        // Not current yet: reported at once.
        graph.set_owner(sum, 7);
        graph.take_touched(&mut taken);
        assert_eq!(taken, [7]);
        for node in [sum, only_b] {
            Runner(&mut formulas).read(&mut graph, node).unwrap();
        }
        graph.set_owner(sum, 7);
        graph.set_owner(only_b, 3);
        graph.set_owner(a, 3);
        taken.clear();
        graph.take_touched(&mut taken);
        assert!(taken.is_empty(), "current nodes report nothing: {taken:?}");
        // A write reports the cell's owner and its stale readers' owners,
        // each once until taken.
        graph.write(a, 5);
        graph.write(a, 6);
        graph.take_touched(&mut taken);
        assert_eq!(taken, [3, 7]);
        taken.clear();
        graph.take_touched(&mut taken);
        assert!(taken.is_empty());
        // An equal write changes nothing; a stale node reports only once.
        assert!(!graph.write(b, 2));
        graph.write(a, 7);
        graph.take_touched(&mut taken);
        assert_eq!(taken, [3]);
        taken.clear();
        // Removal reports, and the reused slot carries no owner.
        Runner(&mut formulas).read(&mut graph, sum).unwrap();
        graph.remove(only_b);
        graph.take_touched(&mut taken);
        assert_eq!(taken, [3]);
        taken.clear();
        let reused = rule(&mut formulas, &mut graph, move |g, f| g.read(b, f));
        assert_eq!(reused.index, only_b.index, "the removed node's slot");
        Runner(&mut formulas).read(&mut graph, reused).unwrap();
        graph.write(b, 9);
        graph.take_touched(&mut taken);
        assert_eq!(taken, [7], "only the owned reader of `b` reports");
    }

    /// A random graph of cells and derived nodes with dynamic dependencies,
    /// read, written, made eager, removed and replaced at random. The
    /// readers of every node are the ones a plain list would keep: kept
    /// readers in place, new readers at the end, gone readers out.
    #[test]
    fn readers_keep_their_order_through_random_changes() {
        use crate::base::rng::SplitMix64;
        const CELLS: usize = 6;
        let mut rng = SplitMix64::new(0x9e37_79b9);
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let cells: Vec<NodeId> = (0..CELLS).map(|i| graph.cell(i as i64)).collect();
        let mut nodes: Vec<NodeId> = Vec::new();
        // The lists a plain `Vec` of readers would hold, and each node's
        // dependencies as last linked.
        let mut expected: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        let mut linked: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        let new_rule = |rng: &mut SplitMix64, graph: &mut G, formulas: &mut Formulas, nodes: &[NodeId]| {
            let pool: Vec<NodeId> = cells.iter().chain(nodes).copied().collect();
            let selector = cells[rng.next_u64() as usize % CELLS];
            let wide = rng.next_u64().is_multiple_of(4);
            let count = if wide { 16 } else { 6 };
            let targets: Vec<NodeId> =
                (0..count).map(|_| pool[rng.next_u64() as usize % pool.len()]).collect();
            rule(formulas, graph, move |g, f| {
                let mut sum = g.read(selector, f)?;
                for (bit, target) in targets.iter().enumerate() {
                    if (sum >> (bit % 3)) & 1 == 1 || bit % 6 == 5 {
                        sum += match g.read(*target, f) {
                            Ok(v) => v % 7,
                            Err(ReadError::Removed) => 0,
                            Err(other) => return Err(other),
                        };
                    }
                }
                Ok(sum)
            })
        };
        for _ in 0..40 {
            let node = new_rule(&mut rng, &mut graph, &mut formulas, &nodes);
            nodes.push(node);
        }
        for _ in 0..3000 {
            formulas.ended.clear();
            match rng.next_u64() % 10 {
                0..=3 => {
                    let node = nodes[rng.next_u64() as usize % nodes.len()];
                    let _ = Runner(&mut formulas).read(&mut graph, node);
                }
                4..=6 => {
                    let cell = cells[rng.next_u64() as usize % CELLS];
                    graph.write(cell, (rng.next_u64() % 8) as i64);
                }
                7 => {
                    let node = nodes[rng.next_u64() as usize % nodes.len()];
                    graph.set_eager(node, rng.next_u64().is_multiple_of(2));
                }
                8 => {
                    let taken = graph.take_stale_eager();
                    let mut unique = taken.clone();
                    unique.sort();
                    unique.dedup();
                    assert_eq!(unique.len(), taken.len(), "an eager node is queued once");
                }
                _ => {
                    let at = rng.next_u64() as usize % nodes.len();
                    let gone = nodes[at];
                    graph.remove(gone);
                    for dep in linked.remove(&gone).unwrap_or_default() {
                        if let Some(list) = expected.get_mut(&dep) {
                            list.retain(|r| *r != gone);
                        }
                    }
                    expected.remove(&gone);
                    nodes[at] = new_rule(&mut rng, &mut graph, &mut formulas, &nodes);
                }
            }
            // What the plain lists do, in the order the computations ended.
            for node in formulas.ended.clone() {
                let reads = deps_of(&graph, node);
                let old = linked.insert(node, reads.clone()).unwrap_or_default();
                for dep in old.iter().filter(|d| !reads.contains(d) && graph.contains(**d)) {
                    expected.entry(*dep).or_default().retain(|r| *r != node);
                }
                for dep in reads.iter().filter(|d| graph.contains(**d)) {
                    let list = expected.entry(*dep).or_default();
                    if !list.contains(&node) {
                        list.push(node);
                    }
                }
            }
            check_links(&graph);
            for node in cells.iter().chain(&nodes) {
                let want = expected.get(node).cloned().unwrap_or_default();
                assert_eq!(readers_of(&graph, *node), want, "readers of {node}");
            }
        }
    }

    #[test]
    fn many_readers_of_one_node_come_and_go_in_order() {
        let mut graph = G::new();
        let mut formulas = Formulas::default();
        let shared = graph.cell(1);
        let readers: Vec<NodeId> =
            (0..10_000).map(|_| rule(&mut formulas, &mut graph, move |g, f| g.read(shared, f))).collect();
        for reader in &readers {
            Runner(&mut formulas).read(&mut graph, *reader).unwrap();
        }
        assert_eq!(readers_of(&graph, shared), readers);
        for reader in readers.iter().step_by(2) {
            graph.remove(*reader);
        }
        let kept: Vec<NodeId> = readers.iter().skip(1).step_by(2).copied().collect();
        assert_eq!(readers_of(&graph, shared), kept);
        assert!(graph.slot(shared).is_some_and(|s| s.readers.len() <= kept.len() * 2));
        check_links(&graph);
        for reader in &kept {
            graph.set_eager(*reader, true);
        }
        graph.take_stale_eager();
        for reader in &kept {
            Runner(&mut formulas).read(&mut graph, *reader).unwrap();
        }
        graph.write(shared, 2);
        let marked: Vec<NodeId> = kept.iter().rev().copied().collect();
        assert_eq!(graph.take_stale_eager(), marked, "marked from the last reader back");
    }
}
