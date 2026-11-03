//! The running package's data: the thing arena, child slots and `each`
//! copies, the map from derived nodes to what they compute, and the task
//! state. Everything is in flat vectors indexed by `u32` ids
//! (docs/engineering.md, "Veri tasarımı"); the reactive graph lives next to
//! this struct in `Runtime` so computations can borrow both.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use super::dispatch::Event;
use crate::base::bytes::Count;
use crate::base::rng::SplitMix64;
use crate::compile::{DefId, Program};
use crate::diag::Diagnostic;
use crate::eval::EvalError;
use crate::reactive::{Graph, NodeId};
use crate::schema::Leaf;
use crate::types::Type;
use crate::value::{List, Record, ThingRef, Value};

pub use crate::compile::LayerKind;

pub(crate) type G = Graph<Value, EvalError, Rc<str>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SlotId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CopyId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WatcherId(pub u32);

#[cfg(test)]
thread_local! {
    static ORDER_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_order_scans() -> usize {
    ORDER_SCANS.with(|count| count.replace(0))
}

fn order_scan() {
    #[cfg(test)]
    ORDER_SCANS.with(|count| count.set(count.get() + 1));
}

fn sibling_position<K: PartialEq>(siblings: &[K], item: &K) -> Option<usize> {
    siblings.iter().position(|sibling| {
        order_scan();
        sibling == item
    })
}

/// Positions needed by one round. The tree stays borrowed until its keys
/// are complete; each sibling prefix is scanned at most once.
pub(crate) struct OrderKeys<'w> {
    world: &'w World,
    slots: BTreeMap<ThingRef, Positions<SlotId>>,
    copies: BTreeMap<SlotId, Positions<CopyId>>,
}

struct Positions<K> {
    scanned: usize,
    seen: BTreeMap<K, u32>,
}

impl<K: std::marker::Copy + Ord> Positions<K> {
    fn new() -> Self {
        Positions { scanned: 0, seen: BTreeMap::new() }
    }

    fn position(&mut self, siblings: &[K], item: K) -> Option<u32> {
        if let Some(&position) = self.seen.get(&item) {
            return Some(position);
        }
        for (position, &sibling) in siblings.iter().enumerate().skip(self.scanned) {
            order_scan();
            self.scanned = position + 1;
            self.seen.entry(sibling).or_insert(position as u32);
            if sibling == item {
                return Some(position as u32);
            }
        }
        None
    }
}

impl<'w> OrderKeys<'w> {
    pub fn new(world: &'w World) -> Self {
        OrderKeys { world, slots: BTreeMap::new(), copies: BTreeMap::new() }
    }

    pub fn key(&mut self, r: ThingRef) -> Vec<u32> {
        let mut key = Vec::new();
        let mut at = Some(r);
        while let Some(current) = at {
            let Some(t) = self.world.thing(current) else { break };
            let Some(copy) = self.world.copy(t.copy) else { break };
            let Some(parent) = t.parent else {
                if self.world.destinations.len() > 1 {
                    key.push(
                        self.world.destinations.iter().position(|d| d.root == current).unwrap_or(0) as u32
                    );
                }
                break;
            };
            let slot_pos = self.world.thing(parent).and_then(|p| {
                self.slots.entry(parent).or_insert_with(Positions::new).position(&p.children, copy.slot)
            });
            let copy_pos = self.world.slot(copy.slot).and_then(|s| {
                self.copies.entry(copy.slot).or_insert_with(Positions::new).position(&s.copies, t.copy)
            });
            key.push(copy_pos.unwrap_or(0));
            key.push(slot_pos.unwrap_or(0));
            at = Some(parent);
        }
        key.reverse();
        key
    }
    /// The actual pre_order path, never a fabricated rank for an orphan.
    fn checked_key(&mut self, r: ThingRef) -> Option<Vec<u32>> {
        let mut key = Vec::new();
        let mut at = r;
        loop {
            let t = self.world.thing(at)?;
            let copy = self.world.copy(t.copy)?;
            (copy.thing == Some(at)).then_some(())?;
            let Some(parent) = t.parent else {
                let root = if self.world.destinations.is_empty() {
                    (self.world.root == Some(at)).then_some(0)?
                } else {
                    self.world.destinations.iter().position(|d| d.root == at)?
                };
                key.push(u32::try_from(root).ok()?);
                break;
            };
            let slot = self
                .slots
                .entry(parent)
                .or_insert_with(Positions::new)
                .position(&self.world.thing(parent)?.children, copy.slot)?;
            let copy_at = self
                .copies
                .entry(copy.slot)
                .or_insert_with(Positions::new)
                .position(&self.world.slot(copy.slot)?.copies, t.copy)?;
            key.push(copy_at);
            key.push(slot);
            at = parent;
        }
        key.reverse();
        Some(key)
    }
}

/// Where a line is evaluated (03 §1.4): a mounted thing and one of its
/// layers, or an `each` copy before its thing exists (arguments and
/// `existence.mounted`, 07 §8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Site {
    Thing(ThingRef, LayerKind),
    Copy(CopyId, LayerKind),
    /// A top-level repeat source before any copy exists; package scope only.
    Definition(DefId),
}

/// Source cells stay parallel to their declarations. Pure derived nodes
/// are sparse caches indexed by the native layer's fixed declaration index.
#[derive(Debug, Clone, Default)]
pub(crate) struct DeclNodes {
    pub params: BTreeMap<usize, NodeId>,
    pub locals: Vec<NodeId>,
    /// Materialized pure declaration nodes, keyed by immutable lexical index.
    pub derived: BTreeMap<usize, NodeId>,
    /// `data.binding` sources, on the canvas only.
    pub sources: Vec<NodeId>,
    pub history: Option<Rc<super::history::Stack>>,
}

#[derive(Debug, Clone)]
pub(crate) struct ThingRec {
    pub def: DefId,
    /// The template root, for an instance root.
    pub template: Option<DefId>,
    pub copy: CopyId,
    pub parent: Option<ThingRef>,
    /// Child slots in child order.
    pub children: Vec<SlotId>,
    /// Slots whose lexical parent is this thing (children, and fill things
    /// mounted under placeholders), for `@name` (05 §6.3).
    pub lexical: Vec<SlotId>,
    pub own: DeclNodes,
    pub template_decls: DeclNodes,
    /// Resolved leaves (03 §11), created on first read.
    pub leaves: LeafNodes,
    /// Effective leaves (schema/00 §10.2).
    pub effective: BTreeMap<Leaf, NodeId>,
    /// Evaluated property lines, by layer and line index.
    pub lines: BTreeMap<(LayerKind, usize), NodeId>,
    /// Evaluated `structure.spread` maps, by layer.
    pub spreads: BTreeMap<LayerKind, NodeId>,
    /// Engine-maintained readout cells (07 §5.1).
    pub readouts: BTreeMap<&'static str, NodeId>,
    /// Engine-held values of uncontrolled bind leaves (schema/00 §9.2).
    pub binds: BTreeMap<Leaf, NodeId>,
    /// Bind leaves with sources that can all stop assigning them
    /// (schema/00 §9.3 item 5): the node giving what the sources assign,
    /// `none` while none does, and that value as the last check point saw
    /// it, or `none` once a built-in wrote the leaf while none did (07 §4.1
    /// item 4).
    pub holds: BTreeMap<Leaf, (NodeId, Value)>,
    /// One-way `edge` bind leaves read or moved so far (schema/00 §9.2
    /// item 3): the cell holding the value their source gave when a
    /// built-in last moved them, `none` while they take the source's value.
    pub moved: BTreeMap<Leaf, NodeId>,
    /// The visibility override cell of `show` and `hide` (06 §2.5).
    pub visibility: Option<NodeId>,
    /// Whether the last actual layout pass put the thing on screen.
    pub on_screen: bool,
    pub watchers: Vec<WatcherId>,
    pub mount_seq: u64,
    pub identity: Rc<str>,
    /// Being unmounted in the current maintenance.
    pub leaving: bool,
    /// Its `events.listen.*` keys are detached: its unmount reached step 3
    /// (07 §8.4).
    pub listeners_detached: bool,
}

/// The nodes of a thing's resolved leaves (03 §11), made on first read:
/// one per leaf its definition's lines, spreads or the engine can give a
/// value, in that leaf's slot of `Def::leaves`. Every other leaf is its
/// schema default for as long as the thing stays mounted and needs no
/// node; the presence cell stands in for them.
#[derive(Debug, Clone, Default)]
pub(crate) struct LeafNodes {
    /// By slot; empty until the first node.
    nodes: Vec<Option<NodeId>>,
    /// Made by the first leaf read since the thing mounted or its nodes
    /// were last removed, and removed with them. A read of a leaf without
    /// a node depends on it, as it would on that leaf's own node; that it
    /// exists says some leaf was read.
    presence: Option<NodeId>,
}

impl LeafNodes {
    pub fn get(&self, slot: usize) -> Option<NodeId> {
        self.nodes.get(slot).copied().flatten()
    }

    /// Puts a node in a slot of a definition with `slots` of them.
    pub fn insert(&mut self, slot: usize, slots: usize, node: NodeId) {
        if self.nodes.len() <= slot {
            self.nodes.resize(slots.max(slot + 1), None);
        }
        if let Some(entry) = self.nodes.get_mut(slot) {
            *entry = Some(node);
        }
    }

    pub fn presence(&self) -> Option<NodeId> {
        self.presence
    }

    pub fn set_presence(&mut self, cell: NodeId) {
        self.presence = Some(cell);
    }

    /// Whether any leaf was read since the thing mounted or its nodes were
    /// last removed.
    pub fn read(&self) -> bool {
        self.presence.is_some()
    }

    /// Every node held: the leaves' and the presence cell.
    pub fn values(&self) -> impl Iterator<Item = &NodeId> {
        self.nodes.iter().flatten().chain(&self.presence)
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.presence = None;
    }

    /// The test oracle retires cache addresses, not the real first-read
    /// source cell or its read/no-read history.
    #[cfg(test)]
    pub(super) fn take_cache_nodes(&mut self) -> impl Iterator<Item = NodeId> {
        std::mem::take(&mut self.nodes).into_iter().flatten()
    }

    /// The bytes of its table.
    fn bytes(&self) -> usize {
        let LeafNodes { nodes, presence: _ } = self;
        nodes.capacity() * std::mem::size_of::<Option<NodeId>>()
    }
}

impl DeclNodes {
    /// The bytes of its tables. Its history stack, shared, is weighed with
    /// the world's things (`World::weigh_parts`).
    fn bytes(&self, count: Count) -> usize {
        let DeclNodes { params, locals, derived, sources, history: _ } = self;
        (locals.capacity() + sources.capacity()) * std::mem::size_of::<NodeId>()
            + count.map(params.len(), std::mem::size_of::<usize>(), std::mem::size_of::<NodeId>())
            + count.map(derived.len(), std::mem::size_of::<usize>(), std::mem::size_of::<NodeId>())
    }
}

impl ThingRec {
    /// The bytes of its tables, each at its own element size, its B-tree
    /// maps bounded as `count` says.
    /// Its identity, the values it holds and its history stacks are
    /// shared, so they are weighed with the world's things
    /// (`World::weigh_parts`).
    fn table_bytes(&self, count: Count) -> usize {
        use std::mem::size_of;
        let ThingRec {
            def: _,
            template: _,
            copy: _,
            parent: _,
            children,
            lexical,
            own,
            template_decls,
            leaves,
            effective,
            lines,
            spreads,
            readouts,
            binds,
            holds,
            moved,
            visibility: _,
            on_screen: _,
            watchers,
            mount_seq: _,
            identity: _,
            leaving: _,
            listeners_detached: _,
        } = self;
        let id = size_of::<NodeId>();
        children.capacity() * size_of::<SlotId>()
            + lexical.capacity() * size_of::<SlotId>()
            + own.bytes(count)
            + template_decls.bytes(count)
            + leaves.bytes()
            + count.map(effective.len(), size_of::<Leaf>(), id)
            + count.map(lines.len(), size_of::<(LayerKind, usize)>(), id)
            + count.map(spreads.len(), size_of::<LayerKind>(), id)
            + count.map(readouts.len(), size_of::<&'static str>(), id)
            + count.map(binds.len(), size_of::<Leaf>(), id)
            + count.map(holds.len(), size_of::<Leaf>(), size_of::<(NodeId, Value)>())
            + count.map(moved.len(), size_of::<Leaf>(), id)
            + watchers.capacity() * size_of::<WatcherId>()
    }
}

#[derive(Debug)]
pub(crate) struct ThingEntry {
    pub generation: u32,
    pub rec: Option<ThingRec>,
}

#[derive(Debug, Clone)]
pub(crate) struct Slot {
    pub def: DefId,
    pub parent: Option<ThingRef>,
    /// The lexical parent and the layer whose file the def is in.
    pub lexical: Option<(ThingRef, LayerKind)>,
    pub arguments: Option<Record>,
    pub overlay: bool,
    /// The eager node computing `[key, item]` pairs of a `structure.each`.
    pub source: Option<NodeId>,
    /// The successful source result last applied to these copies.
    pub applied_source: Option<(NodeId, List)>,
    pub copies: Vec<CopyId>,
    /// The source changed since the last maintenance.
    pub dirty: bool,
    /// The `seq` of the last key rename the copies' keys reflect: a
    /// maintenance applies only the renames after it (07 §9 item 5).
    pub renames_seen: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct Copy {
    pub slot: SlotId,
    /// The `each` key; `none` for a thing without `structure.each`.
    pub key: Value,
    /// The real current each item, independent of its optional reactive address.
    pub item_source: Option<Value>,
    pub item: Option<NodeId>,
    /// Actual current source index/key, whether its Graph cache exists or not.
    pub index_source: Option<Value>,
    /// Materialized only by a real index-alias consumer.
    pub index: Option<NodeId>,
    /// Materialized parameter addresses, keyed by immutable declaration index.
    pub params: BTreeMap<usize, NodeId>,
    /// The dependency-tracked set of overlapping bind arguments.
    pub bind_aliases: Option<NodeId>,
    /// The eager `existence.mounted` node; unwritten in both layers is true.
    pub mounted: Option<NodeId>,
    /// The mounted value the structure reflects.
    pub applied: bool,
    pub thing: Option<ThingRef>,
    pub dirty: bool,
}

/// What each derived node computes, by the node's place in the graph
/// (`NodeId::index`): a flat table beside the graph's own arena.
#[derive(Debug, Default)]
pub(crate) struct NodeKinds {
    kinds: Vec<Option<(NodeId, NodeKind)>>,
}

impl NodeKinds {
    /// The bytes of its table.
    pub fn bytes(&self) -> usize {
        self.kinds.capacity() * std::mem::size_of::<Option<(NodeId, NodeKind)>>()
    }

    pub fn insert(&mut self, id: NodeId, kind: NodeKind) {
        let index = id.index();
        if self.kinds.len() <= index {
            self.kinds.resize(index + 1, None);
        }
        if let Some(entry) = self.kinds.get_mut(index) {
            *entry = Some((id, kind));
        }
    }

    /// What `id` computes, while it is the node in its place.
    pub fn get(&self, id: &NodeId) -> Option<&NodeKind> {
        match self.kinds.get(id.index()) {
            Some(Some((held, kind))) if held == id => Some(kind),
            _ => None,
        }
    }

    pub fn remove(&mut self, id: &NodeId) -> Option<NodeKind> {
        let entry = self.kinds.get_mut(id.index())?;
        match entry {
            Some((held, _)) if held == id => entry.take().map(|(_, kind)| kind),
            _ => None,
        }
    }
}

/// What a derived node computes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    AccessibilityModal,
    AccessibilityOwnership,
    AccessibilityLive {
        thing: ThingRef,
    },
    Derived {
        thing: ThingRef,
        layer: LayerKind,
        index: usize,
    },
    /// A `data.binding` source on the canvas (08 §9.1 item 3).
    DataArguments {
        cell: NodeId,
        site: Site,
        index: usize,
    },
    DataSource {
        thing: ThingRef,
        layer: LayerKind,
        index: usize,
    },
    Param {
        copy: CopyId,
        index: usize,
    },
    BindAliases {
        copy: CopyId,
    },
    Line {
        thing: ThingRef,
        layer: LayerKind,
        index: usize,
    },
    Spread {
        thing: ThingRef,
        layer: LayerKind,
    },
    Leaf {
        thing: ThingRef,
        leaf: Leaf,
    },
    PresentedLeaf {
        thing: ThingRef,
        leaf: Leaf,
    },
    MotionEnabled {
        thing: ThingRef,
    },
    MotionStops {
        thing: ThingRef,
        leaf: Leaf,
    },
    TransitionSource {
        thing: ThingRef,
        leaf: Leaf,
    },
    AnimationGate {
        thing: ThingRef,
        leaf: Leaf,
    },
    /// What a bind leaf's sources assign, `none` when none does.
    Held {
        thing: ThingRef,
        leaf: Leaf,
    },
    ImageInput {
        thing: ThingRef,
        leaf: Leaf,
    },
    MediaInput {
        thing: ThingRef,
        source: Leaf,
    },
    Effective {
        thing: ThingRef,
        leaf: Leaf,
    },
    Selection {
        thing: ThingRef,
    },
    InputValidation {
        thing: ThingRef,
    },
    WindowTextRange {
        thing: ThingRef,
        signal: NodeId,
    },
    Mounted {
        copy: CopyId,
    },
    Source {
        slot: SlotId,
    },
    Test {
        watcher: WatcherId,
    },
    IdIndex,
}

#[derive(Debug, Clone)]
pub(crate) struct Watcher {
    pub thing: ThingRef,
    pub layer: LayerKind,
    /// The handler line's index in its layer.
    pub line: usize,
    pub changes: bool,
    pub test: NodeId,
    /// Rising edge: whether the baseline holds. Changes: the baseline value.
    pub holds: bool,
    pub baseline: Value,
    /// No check point has evaluated the test since mount.
    pub fresh: bool,
    pub pending: bool,
    pub previous: Value,
    pub dirty: bool,
}

/// A persisted state cell (04 §3).
#[derive(Debug, Clone)]
pub(crate) struct Persisted {
    pub thing: ThingRef,
    pub cell: NodeId,
    pub address: [u8; 32],
    /// The value last written to or read from the store.
    pub stored: Value,
}

/// An event waiting in the emit queue (06 §4.8): a custom event a value
/// emitted, or an ontology event a built-in queued (item 2).
#[derive(Debug, Clone)]
pub(crate) struct Emitted {
    pub event: Event,
    pub payload: Payload,
    /// The emitter of a custom event; the thing a built-in queued an
    /// ontology event at.
    pub target: ThingRef,
    pub depth: u32,
    /// A custom event's emitter and its ancestors when it emitted: its
    /// path if the emitter unmounts (item 6). Empty for a built-in's event.
    pub path: Vec<ThingRef>,
    /// The target's keys run even when it is disabled (06 §4.11 item 7).
    pub allow_disabled_target: bool,
}

/// A parametric payload field, resolved against the running handler's
/// thing when called (06 §4.2).
#[derive(Debug, Clone, PartialEq)]
pub enum PayloadCall {
    /// `position(space)`: a point in viewport space.
    Point { x: f64, y: f64 },
    /// `delta(space)`: the difference of two viewport points, converted.
    Delta { from: (f64, f64), to: (f64, f64) },
}

/// The payload of the event a handler runs for.
#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    /// The plain fields (`value`, `cause`, `target` …), as a record, or
    /// `none` for an event without payload.
    pub fields: Value,
    /// Fields called with a space.
    pub calls: Vec<(Rc<str>, PayloadCall)>,
}

impl Payload {
    pub fn none() -> Payload {
        Payload { fields: Value::None, calls: Vec::new() }
    }

    pub fn record(fields: Value) -> Payload {
        Payload { fields, calls: Vec::new() }
    }
}

/// Flags of the event being dispatched (06 §4.6, §9.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub stop: bool,
    pub prevent: bool,
    pub acted: bool,
}

/// What a savepoint must undo besides cell writes (07 §4.3).
#[derive(Debug, Clone)]
pub(crate) struct Mark {
    pub effects: usize,
    pub emits: usize,
    pub flags: Flags,
    pub renames: usize,
    pub history: super::history::Checkpoint,
    pub requests: super::requests::Checkpoint,
    pub timers: usize,
    pub media: usize,
}

/// An open transaction (07 §4): what rolling it back as a whole restores
/// besides the cell writes its graph savepoint holds.
#[derive(Debug, Default)]
pub(crate) struct Txn {
    pub images: super::images::Checkpoint,
    pub media: usize,
    /// The shell result being committed in a data transaction.
    pub data: Option<u64>,
    pub source_data: Option<NodeId>,
    pub kept_requests: Vec<desen_frame::Request>,
    pub effects: usize,
    pub emits: usize,
    pub renames: usize,
    pub destinations: Vec<super::navigation::Destination>,
    pub mount_seq: u64,
    pub root: Option<ThingRef>,
    pub root_slot: Option<SlotId>,
    pub history: super::history::Checkpoint,
    pub requests: super::requests::Checkpoint,
    pub timers: usize,
    /// Values the engine stage and the shell write (readouts, engine-held
    /// bind values, the layout epoch, the environment): they report facts,
    /// so a rollback writes them again.
    pub kept: Vec<(NodeId, Value)>,
    /// Records the transaction created.
    pub born_things: Vec<ThingRef>,
    pub born_slots: BTreeSet<SlotId>,
    pub born_copies: BTreeSet<CopyId>,
    /// Records the transaction unmounted, in unmount order: out of their
    /// arenas, so they read as removed, until the commit frees them in the
    /// same order or a rollback puts them back.
    pub buried: Vec<Buried>,
    /// What the transaction changes of slots and copies, from before it
    /// first changed them.
    pub slots: BTreeMap<SlotId, SlotState>,
    pub copies: BTreeMap<CopyId, CopyState>,
    /// Identities from before a key rename changed them, oldest first.
    pub identities: Vec<(ThingRef, Rc<str>)>,
}

/// What a transaction changes of a slot: its copies and their order, its
/// flag and the renames it took (07 §8.1, §9).
#[derive(Debug)]
pub(crate) struct SlotState {
    pub copies: Vec<CopyId>,
    pub applied_source: Option<(NodeId, List)>,
    pub dirty: bool,
    pub renames_seen: u64,
}

/// What a transaction changes of a copy: its key (a rename), its thing and
/// its flags.
#[derive(Debug)]
pub(crate) struct CopyState {
    pub key: Value,
    pub item_source: Option<Value>,
    pub item: Option<NodeId>,
    pub index_source: Option<Value>,
    pub index: Option<NodeId>,
    pub thing: Option<ThingRef>,
    pub applied: bool,
    pub dirty: bool,
}

/// A record an open transaction unmounted.
#[derive(Debug)]
pub(crate) enum Buried {
    Thing(ThingRef, Box<ThingRec>),
    Slot(SlotId, Slot),
    Copy(CopyId, Copy),
    Watcher(WatcherId, Watcher),
}

/// The live state as the last commit left it (07 §16): the cells of the
/// value in every state cell of the mounted things, kept up to date
/// incrementally.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    /// Counted state cells: their cells and where their types are declared.
    pub cells: BTreeMap<NodeId, (u64, Declared)>,
    /// Handle occurrences in the counted state cells that contain them.
    pub handles: BTreeMap<NodeId, BTreeMap<u64, u64>>,
    pub total: u64,
    pub timers: u64,
    /// State cells written since they were last counted, with the value
    /// each held when it was counted.
    pub written: BTreeMap<NodeId, Value>,
}

/// Where a state cell's type is declared: a layer's `state.local` entry,
/// or a `bind` parameter the copy holds its own cell for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Declared {
    Local(DefId, usize),
    Param(DefId, usize),
}

impl Declared {
    pub fn ty(self, program: &Program) -> Option<&Type> {
        match self {
            Declared::Local(def, i) => program.def(def)?.layer.locals.get(i).map(|l| &l.ty),
            Declared::Param(def, i) => program.def(def)?.layer.params.get(i).map(|p| &p.ty),
        }
    }
}

/// A key rename recorded by a write (06 §2.4 item 5, 07 §9 item 5).
#[derive(Debug, Clone)]
pub(crate) struct Rename {
    /// Numbers renames over the runtime's life, so a slot takes each one
    /// once (`Slot::renames_seen`).
    pub seq: u64,
    pub cell: NodeId,
    pub path: Vec<Rc<str>>,
    pub from: Value,
    pub to: Value,
}

/// Whose VM step budget an evaluation spends (07 §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Budget {
    /// Action values spend the running task's budget.
    Task,
    /// Every other evaluation has its own.
    Evaluation(u64),
}

/// An effect for the shell or the engine stage, in commit order.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Exit(crate::motion::exit::Change),
    /// A committed focus request, applied after the first layout pass.
    Focus(FocusRequest),
    /// A committed closing scope, captured before source unmount.
    ClosedFocus(crate::interaction::focus::ClosedScope<u64>),
    /// `storage-write` (09 §5.5): a new blob for an address.
    StorageWrite {
        address: [u8; 32],
        blob: Vec<u8>,
    },
    /// A committed system request or cancellation (09 §5.3).
    Request(desen_frame::Request),
    Overlay {
        screen: Option<DefId>,
        arguments: Record,
        close: Option<ThingRef>,
    },
    Navigate {
        screen: Option<DefId>,
        arguments: Record,
        replace: bool,
        history_back: bool,
    },
}

/// A committed focus operand, with its arguments evaluated by its action.
#[derive(Debug, Clone, PartialEq)]
pub struct FocusRequest {
    pub(crate) target: FocusOperand,
    pub(crate) origin: Origin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FocusOperand {
    Clear,
    Thing(ThingRef),
    Named(super::names::FrozenName),
    Identity { id: Rc<str>, ancestors: Vec<ThingRef> },
    Missing,
}

impl FocusRequest {
    pub fn clears(&self) -> bool {
        matches!(self.target, FocusOperand::Clear)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Launch,
    Input { activation: bool },
    FollowUp { activation: bool },
    Environment,
    Data,
    Layout,
    Clock,
}

#[derive(Debug)]
pub(crate) struct Task {
    pub seq: u64,
    pub time: f64,
    pub kind: TaskKind,
    /// Follow-up transactions run so far (07 §3.4).
    pub follow_ups: u32,
    pub budget_reported: bool,
    pub effects: Vec<Effect>,
    pub steps: u64,
}

/// The files `data.package.files` reads (schema/04): none until the engine
/// gives the archive's entries, which become their value on the first read.
#[derive(Debug, Default)]
pub(crate) enum PackageFiles {
    #[default]
    None,
    Entries(Vec<(String, Vec<u8>)>),
    Contents(Vec<(String, crate::syntax::document::Content)>),
    Value(Value),
}

/// Physical parents with changed maintenance inputs and their ancestor paths.
/// These hints never schedule a transaction; the slot and copy flags do.
#[derive(Default)]
pub(crate) struct DirtyParents {
    pub parents: BTreeSet<ThingRef>,
    pub paths: BTreeSet<ThingRef>,
    pub full: bool,
}

/// Reconstructible lifecycle owners tied to the structure Graph version.
/// Restoring a savepoint uses set_cell and receives a fresh version.
#[derive(Debug, Default)]
pub(crate) struct LifecycleCache {
    version: Option<u64>,
    keys: BTreeMap<ThingRef, Option<Vec<u32>>>,
    targets: [Option<BTreeSet<ThingRef>>; 2],
}
impl LifecycleCache {
    fn heap_bytes(&self) -> usize {
        self.keys.values().flatten().map(|v| v.capacity() * std::mem::size_of::<u32>()).sum::<usize>()
            + Count::Most.map(
                self.keys.len(),
                std::mem::size_of::<ThingRef>(),
                std::mem::size_of::<Option<Vec<u32>>>(),
            )
            + self
                .targets
                .iter()
                .flatten()
                .map(|set| Count::Most.set(set.len(), std::mem::size_of::<ThingRef>()))
                .sum::<usize>()
    }
}

pub(crate) struct World {
    pub read_owner: Rc<()>,
    pub reports: Vec<std::rc::Weak<std::cell::RefCell<super::Places>>>,
    pub program: Rc<Program>,
    pub things: Vec<ThingEntry>,
    pub free_things: Vec<u32>,
    pub slots: Vec<Option<Slot>>,
    pub free_slots: Vec<u32>,
    pub copies: Vec<Option<Copy>>,
    pub free_copies: Vec<u32>,
    pub watchers: Vec<Option<Watcher>>,
    pub free_watchers: Vec<u32>,
    pub nodes: NodeKinds,
    pub accessibility: Option<Box<super::accessibility::Accessibility>>,
    pub presentations: super::presentation::Presentations,
    pub root: Option<ThingRef>,
    pub root_slot: Option<SlotId>,
    pub destinations: Vec<super::navigation::Destination>,
    pub pending_navigation: VecDeque<super::navigation::Command>,
    pub dirty_parents: DirtyParents,
    pub visibility_events: Vec<(ThingRef, bool)>,
    /// Real border-box changes awaiting this pass's layout transaction.
    pub layout_update_events: Vec<ThingRef>,
    /// Update notifications already queued in this actual frame.
    pub layout_updated_frame: BTreeSet<ThingRef>,
    /// Every thing added whose lines may handle `lifecycle.layout`, some
    /// no longer mounted: `layout_handled` finds the mounted ones. Kept
    /// only where completion uses them (`add_thing`).
    pub layout_handlers: Vec<ThingRef>,
    /// Actual mount candidates; temporary burial must not retire these refs.
    pub update_handlers: Vec<ThingRef>,
    pub lifecycle_listeners: Vec<ThingRef>,
    pub lifecycle_cache: LifecycleCache,
    pub package_owners: Vec<ThingRef>,
    pub root_modes: Option<NodeId>,
    pub source_entry: Option<ThingRef>,
    pub source_pending_entry: bool,
    pub reload: Option<Box<super::reload::ReloadState>>,
    /// Bumped whenever a thing mounts or unmounts.
    pub structure: NodeId,
    /// Bumped with `structure` when the thing may carry an id, and when an
    /// order changes: what the id index (`id_index`) depends on besides
    /// the ids themselves.
    pub id_structure: NodeId,
    /// Bumped by the engine stage when laid-out geometry changes.
    pub layout_epoch: NodeId,
    /// Change signals for parameterized readouts, allocated only when read.
    pub readout_epochs: BTreeMap<&'static str, NodeId>,
    pub id_index: NodeId,
    /// Global readouts (environment, `system.window.*`), by path.
    pub globals: BTreeMap<&'static str, NodeId>,
    /// `data.package.files`: the archive's entries until first read, then
    /// their value.
    pub package_files: PackageFiles,
    pub entry_arguments: Option<Record>,
    pub store: BTreeMap<[u8; 32], Vec<u8>>,
    pub stored_bytes: usize,
    pub persisted: Vec<Persisted>,
    pub rng: SplitMix64,
    pub mount_seq: u64,
    pub task_seq: u64,
    pub task: Option<Task>,
    pub last_time: f64,
    pub clocks: BTreeMap<u64, super::clocks::ClockTimer>,
    pub clock_seq: u64,
    pub timers: super::clocks::Timers,
    pub marks: Vec<Mark>,
    pub flags: Flags,
    pub emits: VecDeque<Emitted>,
    pub dispatch_depth: u32,
    /// The depth of the dispatch whose built-ins the engine runs now: an
    /// event they queue is one deeper (06 §4.8 item 2). 0 outside one.
    pub builtin_depth: u32,
    /// The key renames of the running task, in the order they were written.
    pub renames: Vec<Rename>,
    /// How many key renames were ever recorded: the last one's `seq`.
    pub rename_seq: u64,
    /// The one-way `edge` leaves a built-in moved whose move has not ended:
    /// their `ThingRec::moved` cell is set (schema/00 §9.2 item 3).
    pub moves: Vec<(ThingRef, Leaf)>,
    /// The open transaction.
    pub txn: Option<Txn>,
    pub live: Tally,
    pub history: super::history::Histories,
    pub requests: super::requests::Requests,
    pub images: super::images::Catalog,
    pub media: Option<Box<super::media::Media>>,
    pub selections: super::selection::Scopes,
    pub diagnostics: Vec<Diagnostic>,
    pub reported: BTreeSet<(&'static str, Rc<str>)>,
    /// The step budgets of the evaluations in progress, innermost last.
    pub budgets: Vec<Budget>,
    /// Parsed schema defaults, types and ranges, by `Leaf::index`, each
    /// parsed on first use.
    pub leaf_info: Vec<Option<Rc<LeafInfo>>>,
    /// Literal resolutions by definition and source slot, allocated on
    /// first use: unresolved, or a cached fixed value or dynamic source.
    pub fixed_leaves: Vec<Vec<Option<Option<Value>>>>,
    pub launched: bool,
    /// The environment as the shell last described it.
    pub environment_values: Option<desen_frame::message::EnvironmentValues>,
    /// The canvas `expand` opens the tree for (08 §9.1); `None` in a running
    /// package.
    pub canvas: Option<Box<Canvas>>,
    /// Collects the replaced values of a drawing `expand` keeps, for its
    /// owner to release after updating the tree.
    pub exact: bool,
    /// The drawings this engine's `expand` calls keep (08 §9.1).
    pub drawings: super::canvas::Drawings,
    /// In a kept drawing's runtime, the results an update replaced, for
    /// the drawing to let them go.
    pub replaced: Vec<Value>,
    /// The engine's program and the bytes it holds, once weighed.
    pub program_bytes: Option<(std::rc::Weak<Program>, usize)>,
}

/// The heap bytes an environment's texts and lists hold.
pub(crate) fn environment_bytes(values: &desen_frame::message::EnvironmentValues) -> usize {
    values.locale.capacity()
        + values.time_zone.capacity()
        + values.clipboard_formats.as_ref().map_or(0, |formats| {
            formats.capacity() * std::mem::size_of::<desen_frame::message::ClipboardFormat>()
        })
}

/// The heap bytes an environment update's texts and lists hold.
fn update_bytes(update: &desen_frame::message::EnvironmentUpdate) -> usize {
    update.locale.as_ref().map_or(0, String::capacity)
        + update.time_zone.as_ref().map_or(0, String::capacity)
        + update.clipboard_formats.as_ref().and_then(Option::as_ref).map_or(0, |formats| {
            formats.capacity() * std::mem::size_of::<desen_frame::message::ClipboardFormat>()
        })
}

/// What `expand`'s scope gives the tree it opens (08 §9.1–§9.2). The canvas
/// runs no handler, trigger, timer, lifecycle event or motion.
#[derive(Debug, Clone)]
pub(crate) struct Canvas {
    /// Partial environments by independent root runtime identity.
    pub environments: Record,
    /// Each evaluated copy inherits its independent root's environment.
    pub contexts: BTreeMap<CopyId, Rc<CanvasEnvironment>>,
    /// What the drawing read of `environments` (08 §9.1): by independent
    /// root identity and readout path, the value and whether the calling
    /// engine gave it, so that a kept drawing is used again for another
    /// scope only where it reads the same, from the same place.
    pub context_reads: BTreeMap<(Rc<str>, &'static str), (Value, bool)>,
    /// Root parameters by name, without `$`.
    pub arguments: Record,
    /// `"<runtime identity>@state.local:$x"` → value.
    pub states: Record,
    /// Example states belong to their written definition, so an instance's
    /// own local cannot override a same-named template local.
    pub example_states: BTreeMap<Rc<str>, (DefId, Value)>,
    /// Data member → value.
    pub data: Record,
    /// Contract member → status.
    pub statuses: Record,
    /// Runtime identity or `"*"` → readout path → value.
    pub forced: Record,
    /// The modes the root inherits, by axis.
    pub modes: Record,
    /// The root's example being drawn (03 §6): its name keys the root's
    /// copy and its arguments, states and forced readouts come under the
    /// scope's own (08 §9.1 item 1).
    pub example: Option<crate::compile::Example>,
    /// A required root parameter found no value: the root has no children.
    pub missing: bool,
    /// How many mounts are running: what a mount reads sets what lasts
    /// until the tree opens again.
    pub mounting: u32,
    /// The global readouts the mounts read, inside computations or not.
    pub mount_reads: BTreeSet<&'static str>,
    /// Each thing's nodes its properties read outside any computation: what
    /// its node in the tree is made of (08 §9.2 item 1).
    pub roots: BTreeMap<ThingRef, Vec<NodeId>>,
}

#[derive(Debug, Clone)]
pub(crate) struct CanvasEnvironment {
    /// The independent root's runtime identity.
    pub identity: Rc<str>,
    pub values: desen_frame::message::EnvironmentValues,
    pub update: desen_frame::message::EnvironmentUpdate,
    pub readouts: BTreeMap<&'static str, Value>,
}

impl CanvasEnvironment {
    /// The environment an independent root reads on a canvas (08 §9.1): its
    /// runtime identity's entry of `scope.environments`, if any, merged
    /// over the drawing's own environment.
    pub fn of(
        identity: Rc<str>,
        environment: Option<&desen_frame::message::EnvironmentValues>,
        entry: Option<&Value>,
    ) -> CanvasEnvironment {
        let update = super::globals::environment_update(entry.unwrap_or(&Value::None));
        let mut values = environment.cloned().unwrap_or_else(super::globals::default_environment);
        super::apply_update(&mut values, &update);
        let readouts = super::globals::environment_readouts(&values).into_iter().collect();
        CanvasEnvironment { identity, values, update, readouts }
    }
}

impl Canvas {
    /// About how many heap bytes its records, contexts and example hold.
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let Canvas {
            environments,
            contexts,
            context_reads,
            arguments,
            states,
            example_states,
            data,
            statuses,
            forced,
            modes,
            example,
            missing: _,
            mounting: _,
            mount_reads,
            roots,
        } = self;
        let mut total = [environments, arguments, states, data, statuses, forced, modes]
            .into_iter()
            .map(|record| record.heap_bytes(seen))
            .sum::<usize>()
            + Count::Most.map(contexts.len(), size_of::<CopyId>(), size_of::<Rc<CanvasEnvironment>>())
            + Count::Most.map(
                context_reads.len(),
                size_of::<(Rc<str>, &'static str)>(),
                size_of::<(Value, bool)>(),
            )
            + Count::Most.map(example_states.len(), size_of::<Rc<str>>(), size_of::<(DefId, Value)>())
            + Count::Most.set(mount_reads.len(), size_of::<&'static str>())
            + Count::Most.map(roots.len(), size_of::<ThingRef>(), size_of::<Vec<NodeId>>())
            + roots.values().map(|nodes| nodes.capacity() * size_of::<NodeId>()).sum::<usize>();
        for context in contexts.values() {
            if seen.insert(Rc::as_ptr(context) as *const u8 as usize) {
                total += 2 * size_of::<usize>()
                    + size_of::<CanvasEnvironment>()
                    + Value::text_bytes(&context.identity, seen)
                    + environment_bytes(&context.values)
                    + update_bytes(&context.update)
                    + Count::Most.map(context.readouts.len(), size_of::<&'static str>(), size_of::<Value>())
                    + context.readouts.values().map(|value| value.heap_bytes(seen)).sum::<usize>();
            }
        }
        for ((identity, _), (value, _)) in context_reads {
            total += Value::text_bytes(identity, seen) + value.heap_bytes(seen);
        }
        for (name, (_, value)) in example_states {
            total += Value::text_bytes(name, seen) + value.heap_bytes(seen);
        }
        if let Some(crate::compile::Example { name, arguments, states, forced }) = example {
            total += name.as_ref().map_or(0, |name| Value::text_bytes(name, seen));
            for value in [arguments, states, forced].into_iter().flatten() {
                total += value.heap_bytes(seen);
            }
        }
        total
    }

    /// A forced readout of a thing: its own entry, then `"*"`'s.
    pub fn forced(&self, identity: &str, path: &str) -> Option<Value> {
        [identity, "*"].into_iter().find_map(|at| self.forced_at(at, path))
    }

    /// A forced global readout: only `"*"`'s entry, as a global readout
    /// has one value for the whole drawing (schema/00 §10 item 9).
    pub fn forced_global(&self, path: &str) -> Option<Value> {
        self.forced_at("*", path)
    }

    fn forced_at(&self, at: &str, path: &str) -> Option<Value> {
        match self.forced.get(at) {
            Some(Value::Record(paths)) => paths.get(path).cloned(),
            _ => None,
        }
    }
}

impl World {
    pub fn thing(&self, r: ThingRef) -> Option<&ThingRec> {
        self.things
            .get(r.index as usize)
            .filter(|e| e.generation == r.generation)
            .and_then(|e| e.rec.as_ref())
    }

    pub fn thing_mut(&mut self, r: ThingRef) -> Option<&mut ThingRec> {
        self.things
            .get_mut(r.index as usize)
            .filter(|e| e.generation == r.generation)
            .and_then(|e| e.rec.as_mut())
    }

    /// Lets go of each kept drawing that holds a handle no state holds:
    /// what else holds the handle decides when it goes, as in an engine
    /// that keeps no drawing (08 §9.1). A key that comes back opens its
    /// tree again.
    pub(crate) fn let_go_unheld_drawings(&mut self) {
        let requests = &self.requests;
        self.drawings.let_go_holding(|id| requests.unheld(id));
    }

    /// Fits the kept drawings to the room the engine gives them (08 §9.1):
    /// the most recently used are kept first; one that does not fit goes.
    pub(crate) fn fit_drawings(&mut self, g: &mut G) {
        self.drawings.drain();
        let held = self.drawings.held();
        // With nothing held there is no room to find; fitting still gives
        // back the slots of drawings that went.
        let room = if held == 0 { 0 } else { self.room(g, held) };
        self.drawings.fit(room);
    }

    /// What the engine itself holds, counted from below without walking
    /// its values, as far as it takes to find room for `held` bytes: its
    /// graph's slots, its program, and the results its graph alone holds
    /// as last weighed; then its thing tables; then the results that
    /// changed since they were weighed.
    pub(crate) fn room(&mut self, g: &mut G, held: usize) -> usize {
        let mut room = g.slot_bytes()
            + self.program_bytes()
            + g.sole_bytes()
            + self.images.allocation_bounds().0
            + self.media.as_ref().map_or(0, |media| {
                media.heap_bytes(Count::Least, &mut crate::base::hash::WordSet::default())
            })
            + self.selections.owned_bytes(Count::Least);
        if held > room {
            room += self.thing_bytes(Count::Least);
        }
        if held > room {
            // Values a running evaluation still holds count as shared:
            // weighing them now can only find less than they hold.
            let weighed = g.sole_bytes();
            room = room - weighed + g.settle_sole(Value::sole_bytes);
        }
        room
    }

    /// The bytes the engine's program holds, weighed once a program.
    fn program_bytes(&mut self) -> usize {
        if let Some((program, bytes)) = &self.program_bytes
            && program.upgrade().is_some_and(|program| Rc::ptr_eq(&program, &self.program))
        {
            return *bytes;
        }
        let bytes = self.program.heap_bytes(&mut crate::base::hash::WordSet::default(), Count::Least);
        self.program_bytes = Some((Rc::downgrade(&self.program), bytes));
        bytes
    }

    /// The bytes of the thing table: each thing's record and its tables,
    /// each at its own element size, its B-trees bounded as `count` says.
    pub(crate) fn thing_bytes(&self, count: Count) -> usize {
        self.things.capacity() * std::mem::size_of::<ThingEntry>()
            + self
                .things
                .iter()
                .filter_map(|entry| entry.rec.as_ref())
                .map(|t| t.table_bytes(count))
                .sum::<usize>()
    }

    /// About how many bytes the world holds beside its graph and program:
    /// its tables at their element sizes and the values in them, each
    /// shared value once across the calls that share `seen`. A kept
    /// drawing's runtime is weighed this way.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        let mut total = 0usize;
        self.weigh_parts(seen, &mut |_, bytes| total = total.saturating_add(bytes));
        total
    }

    /// Weighs the world part by part, as `heap_bytes` sums them: `part`
    /// gets each part's name and bytes. Every field is named, so a new one
    /// is not left out unweighed. A canvas runs no task (08 §9.1), so its
    /// task, transaction, emits and requests stay empty; a test build
    /// checks that for every kept drawing.
    pub(crate) fn weigh_parts(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        part: &mut dyn FnMut(&'static str, usize),
    ) {
        use std::mem::size_of;
        let World {
            read_owner,
            reports,
            program: _,
            things,
            free_things,
            slots,
            free_slots,
            copies,
            free_copies,
            watchers,
            free_watchers,
            nodes,
            // This sparse owner's real allocation is charged to the same
            // Memory returned by images.allocation_bounds below.
            accessibility: _,
            presentations,
            root: _,
            root_slot: _,
            destinations,
            pending_navigation,
            dirty_parents,
            visibility_events,
            layout_update_events,
            layout_updated_frame,
            layout_handlers,
            update_handlers,
            lifecycle_listeners,
            lifecycle_cache,
            package_owners,
            root_modes: _,
            source_entry: _,
            source_pending_entry: _,
            reload,
            structure: _,
            id_structure: _,
            layout_epoch: _,
            readout_epochs,
            id_index: _,
            globals,
            package_files,
            entry_arguments,
            store,
            stored_bytes: _,
            persisted,
            rng: _,
            mount_seq: _,
            task_seq: _,
            task: _,
            last_time: _,
            clocks,
            clock_seq: _,
            timers,
            marks,
            flags: _,
            emits,
            dispatch_depth: _,
            builtin_depth: _,
            renames,
            rename_seq: _,
            moves,
            txn: _,
            live,
            history,
            requests,
            images,
            media,
            selections,
            diagnostics,
            reported,
            budgets,
            leaf_info,
            fixed_leaves,
            launched: _,
            environment_values,
            canvas,
            exact: _,
            drawings,
            replaced,
            program_bytes: _,
        } = self;
        let text = Value::text_bytes;
        let held = |thing: &ThingRec, seen: &mut crate::base::hash::WordSet<usize>| {
            text(&thing.identity, seen)
                + thing.holds.values().map(|(_, value)| value.heap_bytes(seen)).sum::<usize>()
                + [&thing.own.history, &thing.template_decls.history]
                    .into_iter()
                    .flatten()
                    .map(|stack| stack.heap_bytes(seen))
                    .sum::<usize>()
        };
        let things_held = things
            .iter()
            .filter_map(|entry| entry.rec.as_ref())
            .map(|thing| held(thing, seen))
            .sum::<usize>();
        part("things", self.thing_bytes(Count::Most) + things_held);
        part(
            "free lists",
            (free_things.capacity()
                + free_slots.capacity()
                + free_copies.capacity()
                + free_watchers.capacity())
                * size_of::<u32>(),
        );
        let slots_held = slots
            .iter()
            .flatten()
            .map(|slot| {
                let Slot {
                    def: _,
                    parent: _,
                    lexical: _,
                    arguments,
                    overlay: _,
                    source: _,
                    applied_source,
                    copies,
                    dirty: _,
                    renames_seen: _,
                } = slot;
                arguments.as_ref().map_or(0, |arguments| arguments.heap_bytes(seen))
                    + applied_source
                        .as_ref()
                        .map_or(0, |(_, list)| Value::List(list.clone()).heap_bytes(seen))
                    + copies.capacity() * size_of::<CopyId>()
            })
            .sum::<usize>();
        part("slots", slots.capacity() * size_of::<Option<Slot>>() + slots_held);
        let copies_held = copies
            .iter()
            .flatten()
            .map(|copy| {
                let Copy {
                    slot: _,
                    key,
                    item_source,
                    item: _,
                    index_source,
                    index: _,
                    params,
                    bind_aliases: _,
                    mounted: _,
                    applied: _,
                    thing: _,
                    dirty: _,
                } = copy;
                key.heap_bytes(seen)
                    + item_source.as_ref().map_or(0, |value| value.heap_bytes(seen))
                    + index_source.as_ref().map_or(0, |value| value.heap_bytes(seen))
                    + Count::Most.map(params.len(), size_of::<usize>(), size_of::<NodeId>())
            })
            .sum::<usize>();
        part("copies", copies.capacity() * size_of::<Option<Copy>>() + copies_held);
        let watchers_held = watchers
            .iter()
            .flatten()
            .map(|watcher| {
                let Watcher {
                    thing: _,
                    layer: _,
                    line: _,
                    changes: _,
                    test: _,
                    holds: _,
                    baseline,
                    fresh: _,
                    pending: _,
                    previous,
                    dirty: _,
                } = watcher;
                baseline.heap_bytes(seen) + previous.heap_bytes(seen)
            })
            .sum::<usize>();
        part("watchers", watchers.capacity() * size_of::<Option<Watcher>>() + watchers_held);
        let owner = if seen.insert(Rc::as_ptr(read_owner) as usize) { 2 * size_of::<usize>() } else { 0 };
        part(
            "source reports",
            owner + reports.capacity() * size_of::<std::rc::Weak<std::cell::RefCell<super::Places>>>(),
        );
        part("nodes", nodes.bytes());
        part("presentations", presentations.heap_bytes(seen));
        let mut infos = leaf_info.capacity() * size_of::<Option<Rc<LeafInfo>>>();
        for info in leaf_info.iter().flatten() {
            if seen.insert(Rc::as_ptr(info) as *const u8 as usize) {
                infos += 2 * size_of::<usize>()
                    + size_of::<LeafInfo>()
                    + info.default.heap_bytes(seen)
                    + info.ty.as_ref().map_or(0, |ty| ty.heap_bytes(seen, Count::Most));
            }
        }
        part("leaf info", infos);
        let mut fixed = fixed_leaves.capacity() * size_of::<Vec<Option<Option<Value>>>>();
        for leaves in fixed_leaves {
            fixed += leaves.capacity() * size_of::<Option<Option<Value>>>()
                + leaves.iter().flatten().flatten().map(|value| value.heap_bytes(seen)).sum::<usize>();
        }
        part("fixed leaves", fixed);
        part("globals", Count::Most.map(globals.len(), size_of::<&'static str>(), size_of::<NodeId>()));
        part(
            "readout epochs",
            Count::Most.map(readout_epochs.len(), size_of::<&'static str>(), size_of::<NodeId>()),
        );
        part("canvas", canvas.as_ref().map_or(0, |canvas| size_of::<Canvas>() + canvas.heap_bytes(seen)));
        part("environment", environment_values.as_ref().map_or(0, environment_bytes));
        part("layout handlers", layout_handlers.capacity() * size_of::<ThingRef>());
        part("update handlers", update_handlers.capacity() * size_of::<ThingRef>());
        part("lifecycle listeners", lifecycle_listeners.capacity() * size_of::<ThingRef>());
        part("lifecycle cache", lifecycle_cache.heap_bytes());
        part("package owners", package_owners.capacity() * size_of::<ThingRef>());
        // Root modes live in their native graph cell and are weighed there.
        part("entry arguments", entry_arguments.as_ref().map_or(0, |arguments| arguments.heap_bytes(seen)));
        part("reload state", reload.as_ref().map_or(0, |reload| reload.heap_bytes(seen)));
        part(
            "diagnostics",
            diagnostics.capacity() * size_of::<Diagnostic>()
                + diagnostics.iter().map(Diagnostic::heap_bytes).sum::<usize>(),
        );
        let reported_texts = reported.iter().map(|(_, text)| Value::text_bytes(text, seen)).sum::<usize>();
        part(
            "reported",
            Count::Most.set(reported.len(), size_of::<(&'static str, Rc<str>)>()) + reported_texts,
        );
        let stored = persisted.iter().map(|persisted| persisted.stored.heap_bytes(seen)).sum::<usize>();
        part("persisted", persisted.capacity() * size_of::<Persisted>() + stored);
        let renamed = renames
            .iter()
            .map(|rename| {
                rename.path.capacity() * size_of::<Rc<str>>()
                    + rename.from.heap_bytes(seen)
                    + rename.to.heap_bytes(seen)
            })
            .sum::<usize>();
        part("renames", renames.capacity() * size_of::<Rename>() + renamed);
        part("moves", moves.capacity() * size_of::<(ThingRef, Leaf)>());
        part("marks", marks.capacity() * size_of::<Mark>());
        part(
            "store",
            Count::Most.map(store.len(), 32, size_of::<Vec<u8>>())
                + store.values().map(Vec::capacity).sum::<usize>(),
        );
        let written = live.written.values().map(|value| value.heap_bytes(seen)).sum::<usize>();
        part(
            "live",
            Count::Most.map(live.cells.len(), size_of::<NodeId>(), size_of::<(u64, Declared)>())
                + Count::Most.map(live.handles.len(), size_of::<NodeId>(), size_of::<BTreeMap<u64, u64>>())
                + live.handles.values().map(|h| Count::Most.map(h.len(), 8, 8)).sum::<usize>()
                + Count::Most.map(live.written.len(), size_of::<NodeId>(), size_of::<Value>())
                + written,
        );
        part(
            "package files",
            match package_files {
                PackageFiles::None => 0,
                PackageFiles::Entries(entries) => {
                    entries.capacity() * size_of::<(String, Vec<u8>)>()
                        + entries
                            .iter()
                            .map(|(name, bytes)| name.capacity() + bytes.capacity())
                            .sum::<usize>()
                }
                PackageFiles::Contents(contents) => {
                    contents.capacity() * size_of::<(String, crate::syntax::document::Content)>()
                        + contents
                            .iter()
                            .map(|(name, content)| {
                                name.capacity()
                                    + match content {
                                        crate::syntax::document::Content::Text(text) => {
                                            Value::Text(text.clone()).heap_bytes(seen)
                                        }
                                        crate::syntax::document::Content::File(file) => {
                                            Value::File(file.clone()).heap_bytes(seen)
                                        }
                                    }
                            })
                            .sum::<usize>()
                }
                PackageFiles::Value(value) => value.heap_bytes(seen),
            },
        );
        let routes = destinations.iter().map(|destination| destination.heap_bytes(seen)).sum::<usize>();
        part("destinations", destinations.capacity() * size_of::<super::navigation::Destination>() + routes);
        let commands = pending_navigation.iter().map(|command| command.heap_bytes(seen)).sum::<usize>();
        part(
            "pending navigation",
            pending_navigation.capacity() * size_of::<super::navigation::Command>() + commands,
        );
        part(
            "dirty parents",
            Count::Most.set(dirty_parents.parents.len(), size_of::<ThingRef>())
                + Count::Most.set(dirty_parents.paths.len(), size_of::<ThingRef>()),
        );
        part("visibility events", visibility_events.capacity() * size_of::<(ThingRef, bool)>());
        part("layout update events", layout_update_events.capacity() * size_of::<ThingRef>());
        part("layout updated frame", Count::Most.set(layout_updated_frame.len(), size_of::<ThingRef>()));
        part(
            "clocks",
            Count::Most.map(clocks.len(), size_of::<u64>(), size_of::<super::clocks::ClockTimer>()),
        );
        part("action timers", timers.heap_bytes(seen));
        part("emits", emits.capacity() * size_of::<Emitted>());
        part("budgets", budgets.capacity() * size_of::<Budget>());
        part("history", history.heap_bytes(seen));
        part("requests", requests.heap_bytes());
        part("image resources", images.allocation_bounds().1);
        part("media resources", media.as_ref().map_or(0, |media| media.heap_bytes(Count::Most, seen)));
        part("selection scopes", selections.heap_bytes(seen));
        part("drawings", drawings.held());
        let replaced_held = replaced.iter().map(|value| value.heap_bytes(seen)).sum::<usize>();
        part("replaced", replaced.capacity() * size_of::<Value>() + replaced_held);
    }

    /// Lets the part `name` (`weigh_parts`) go alone: what the allocator
    /// gets back.
    #[cfg(test)]
    pub(crate) fn let_part_go(&mut self, name: &str) -> usize {
        use super::canvas::let_go;
        match name {
            "things" => let_go(&mut self.things, Vec::new()),
            "free lists" => {
                let_go(&mut self.free_things, Vec::new())
                    + let_go(&mut self.free_slots, Vec::new())
                    + let_go(&mut self.free_copies, Vec::new())
                    + let_go(&mut self.free_watchers, Vec::new())
            }
            "slots" => let_go(&mut self.slots, Vec::new()),
            "copies" => let_go(&mut self.copies, Vec::new()),
            "watchers" => let_go(&mut self.watchers, Vec::new()),
            "source reports" => {
                let_go(&mut self.reports, Vec::new()) + let_go(&mut self.read_owner, Rc::new(()))
            }
            "nodes" => let_go(&mut self.nodes, NodeKinds::default()),
            "presentations" => let_go(&mut self.presentations, super::presentation::Presentations::default()),
            "leaf info" => let_go(&mut self.leaf_info, Vec::new()),
            "fixed leaves" => let_go(&mut self.fixed_leaves, Vec::new()),
            "globals" => let_go(&mut self.globals, BTreeMap::new()),
            "readout epochs" => let_go(&mut self.readout_epochs, BTreeMap::new()),
            "canvas" => let_go(&mut self.canvas, None),
            "environment" => let_go(&mut self.environment_values, None),
            "layout handlers" => let_go(&mut self.layout_handlers, Vec::new()),
            "update handlers" => let_go(&mut self.update_handlers, Vec::new()),
            "lifecycle listeners" => let_go(&mut self.lifecycle_listeners, Vec::new()),
            "lifecycle cache" => let_go(&mut self.lifecycle_cache, LifecycleCache::default()),
            "package owners" => let_go(&mut self.package_owners, Vec::new()),
            "entry arguments" => let_go(&mut self.entry_arguments, None),
            "reload state" => let_go(&mut self.reload, None),
            "diagnostics" => let_go(&mut self.diagnostics, Vec::new()),
            "reported" => let_go(&mut self.reported, BTreeSet::new()),
            "persisted" => let_go(&mut self.persisted, Vec::new()),
            "renames" => let_go(&mut self.renames, Vec::new()),
            "moves" => let_go(&mut self.moves, Vec::new()),
            "marks" => let_go(&mut self.marks, Vec::new()),
            "store" => let_go(&mut self.store, BTreeMap::new()),
            "live" => let_go(&mut self.live, Tally::default()),
            "package files" => let_go(&mut self.package_files, PackageFiles::None),
            "destinations" => let_go(&mut self.destinations, Vec::new()),
            "pending navigation" => let_go(&mut self.pending_navigation, VecDeque::new()),
            "dirty parents" => let_go(&mut self.dirty_parents, DirtyParents::default()),
            "visibility events" => let_go(&mut self.visibility_events, Vec::new()),
            "layout update events" => let_go(&mut self.layout_update_events, Vec::new()),
            "layout updated frame" => let_go(&mut self.layout_updated_frame, BTreeSet::new()),
            "clocks" => let_go(&mut self.clocks, BTreeMap::new()),
            "action timers" => let_go(&mut self.timers, super::clocks::Timers::default()),
            "emits" => let_go(&mut self.emits, VecDeque::new()),
            "budgets" => let_go(&mut self.budgets, Vec::new()),
            "history" => let_go(&mut self.history, super::history::Histories::default()),
            "requests" => let_go(&mut self.requests, super::requests::Requests::default()),
            "image resources" => let_go(&mut self.images, super::images::Catalog::default()),
            "media resources" => let_go(&mut self.media, None),
            "selection scopes" => let_go(&mut self.selections, super::selection::Scopes::default()),
            "drawings" => let_go(&mut self.drawings, super::canvas::Drawings::default()),
            "replaced" => let_go(&mut self.replaced, Vec::new()),
            _ => panic!("the world has no part {name}"),
        }
    }

    /// Each part (`weigh_parts`) let go alone, in the reverse of the order
    /// the weight counts them, so that a value two parts hold goes with the
    /// part that counted it: the part's name, what the weight counted for
    /// it and what the allocator got back.
    #[cfg(test)]
    pub(crate) fn let_parts_go(&mut self) -> Vec<(&'static str, usize, usize)> {
        let mut parts = Vec::new();
        self.weigh_parts(&mut crate::base::hash::WordSet::default(), &mut |name, bytes| {
            parts.push((name, bytes))
        });
        parts.into_iter().rev().map(|(name, counted)| (name, counted, self.let_part_go(name))).collect()
    }

    /// Whether the world holds no task, transaction, emit or request:
    /// what a canvas, which runs no task, never holds.
    #[cfg(test)]
    pub(crate) fn runs_no_task(&self) -> bool {
        self.task.is_none()
            && self.txn.is_none()
            && self.emits.is_empty()
            && self.requests.is_idle()
            && self.timers.is_idle()
    }

    pub fn is_mounted(&self, r: ThingRef) -> bool {
        self.thing(r).is_some_and(|t| !t.leaving)
    }

    pub fn slot(&self, id: SlotId) -> Option<&Slot> {
        self.slots.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// A slot to change; the open transaction keeps it as it was first.
    pub fn slot_mut(&mut self, id: SlotId) -> Option<&mut Slot> {
        let slot = self.slots.get_mut(id.0 as usize).and_then(Option::as_mut)?;
        if let Some(txn) = self.txn.as_mut()
            && !txn.born_slots.contains(&id)
        {
            txn.slots.entry(id).or_insert_with(|| SlotState {
                copies: slot.copies.clone(),
                applied_source: slot.applied_source.clone(),
                dirty: slot.dirty,
                renames_seen: slot.renames_seen,
            });
        }
        Some(slot)
    }

    pub fn copy(&self, id: CopyId) -> Option<&Copy> {
        self.copies.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// A copy to change; the open transaction keeps it as it was first.
    pub fn copy_mut(&mut self, id: CopyId) -> Option<&mut Copy> {
        let copy = self.copies.get_mut(id.0 as usize).and_then(Option::as_mut)?;
        if let Some(txn) = self.txn.as_mut()
            && !txn.born_copies.contains(&id)
        {
            txn.copies.entry(id).or_insert_with(|| CopyState {
                key: copy.key.clone(),
                item_source: copy.item_source.clone(),
                item: copy.item,
                index_source: copy.index_source.clone(),
                index: copy.index,
                thing: copy.thing,
                applied: copy.applied,
                dirty: copy.dirty,
            });
        }
        Some(copy)
    }

    /// Marks a slot's source changed: a maintenance input, which no
    /// transaction owns (07 §8.1).
    pub fn set_slot_dirty(&mut self, id: SlotId) {
        if let Some(slot) = self.slots.get_mut(id.0 as usize).and_then(Option::as_mut) {
            slot.dirty = true;
            let parent = slot.parent;
            self.mark_parent_dirty(parent);
        }
    }

    /// Marks a copy's `existence.mounted` changed, like `set_slot_dirty`.
    pub fn set_copy_dirty(&mut self, id: CopyId) {
        if let Some(copy) = self.copies.get_mut(id.0 as usize).and_then(Option::as_mut) {
            copy.dirty = true;
            let slot = copy.slot;
            let parent = self.slot(slot).and_then(|slot| slot.parent);
            self.mark_parent_dirty(parent);
        }
    }

    fn mark_parent_dirty(&mut self, parent: Option<ThingRef>) {
        let Some(parent) = parent else {
            self.dirty_parents.full = true;
            return;
        };
        self.dirty_parents.parents.insert(parent);
        let mut at = Some(parent);
        while let Some(current) = at {
            let Some(thing) = self.thing(current) else {
                self.dirty_parents.full = true;
                return;
            };
            at = thing.parent;
            if !self.dirty_parents.paths.insert(current) {
                break;
            }
        }
    }

    pub fn watcher(&self, id: WatcherId) -> Option<&Watcher> {
        self.watchers.get(id.0 as usize).and_then(Option::as_ref)
    }

    pub fn watcher_mut(&mut self, id: WatcherId) -> Option<&mut Watcher> {
        self.watchers.get_mut(id.0 as usize).and_then(Option::as_mut)
    }

    /// Adds a thing; the open transaction records it as created.
    pub fn add_thing(&mut self, rec: ThingRec) -> ThingRef {
        self.invalidate_lifecycle_cache();
        let package_owner = self.canvas.is_none()
            && self
                .program
                .def(rec.def)
                .is_some_and(|def| def.leaves.slot(crate::leaf!("structure.package.source")).is_some());
        // Mount indexes contain only real handler/listener owners. Resolution
        // stays current: a listener's target can change with mounted structure.
        let handles = |path| {
            self.canvas.is_none()
                && [rec.template, Some(rec.def)]
                    .into_iter()
                    .flatten()
                    .filter_map(|d| self.program.def(d))
                    .any(|d| {
                        d.layer.handlers.iter().any(|line| {
                        matches!(&line.kind, crate::compile::HandlerKind::Event { path: p, .. } if *p == path)
                    })
                    })
        };
        let handles_layout = handles("lifecycle.layout");
        let handles_update = handles("lifecycle.update");
        let lifecycle_listener = self.canvas.is_none()
            && [rec.template, Some(rec.def)].into_iter().flatten().filter_map(|d| self.program.def(d)).any(
                |d| {
                    d.layer.handlers.iter().any(|line| {
                        matches!(&line.kind, crate::compile::HandlerKind::Listen {
                            target: crate::compile::CaptureTarget::Event { path, .. }, ..
                        } if matches!(*path, "lifecycle.update" | "lifecycle.layout"))
                    })
                },
            );
        let r = if let Some(index) = self.free_things.pop()
            && let Some(entry) = self.things.get_mut(index as usize)
        {
            entry.rec = Some(rec);
            ThingRef { index, generation: entry.generation }
        } else {
            let index = self.things.len() as u32;
            self.things.push(ThingEntry { generation: 0, rec: Some(rec) });
            ThingRef { index, generation: 0 }
        };
        if let Some(txn) = self.txn.as_mut() {
            txn.born_things.push(r);
        }
        if handles_layout {
            self.layout_handlers.push(r);
        }
        if handles_update {
            self.update_handlers.push(r);
        }
        if lifecycle_listener {
            self.lifecycle_listeners.push(r);
        }
        if package_owner {
            self.package_owners.push(r);
        }
        r
    }

    /// The mounted things whose lines handle `lifecycle.layout`, in tree
    /// pre-order: the things of `pre_order` that one such line could run
    /// on. Forgets the ones whose place was freed.
    /// Candidates are registered at mount, kept in native tree order and
    /// validated against the arena generation. Covered destinations remain.
    pub fn package_owners(&mut self) -> Vec<ThingRef> {
        let things = &self.things;
        self.package_owners.retain(|r| {
            things
                .get(r.index as usize)
                .is_some_and(|entry| entry.generation == r.generation && entry.rec.is_some())
        });
        let mut keyed: Vec<_> =
            self.package_owners.iter().filter_map(|&r| Some((self.tree_key(r)?, r))).collect();
        keyed.sort();
        keyed.into_iter().map(|(_, r)| r).collect()
    }

    pub fn invalidate_lifecycle_cache(&mut self) {
        self.lifecycle_cache = LifecycleCache::default();
    }
    fn prepare_lifecycle_cache(&mut self, g: &G) {
        let version = g.version(self.structure);
        if self.lifecycle_cache.version != version {
            self.invalidate_lifecycle_cache();
            self.lifecycle_cache.version = version;
            // Do not prune temporarily buried records: rollback revives SAME refs.
            let things = &self.things;
            let current =
                |r: &ThingRef| things.get(r.index as usize).is_some_and(|e| e.generation == r.generation);
            self.layout_handlers.retain(current);
            self.update_handlers.retain(current);
            self.lifecycle_listeners.retain(current);
        }
    }
    fn cache_lifecycle_keys(&mut self, owners: &[ThingRef]) {
        let missing: BTreeSet<_> =
            owners.iter().copied().filter(|r| !self.lifecycle_cache.keys.contains_key(r)).collect();
        if missing.is_empty() {
            return;
        }
        let prepared: Vec<_> = {
            // Share the existing sibling-prefix index across real owners.
            let mut keys = OrderKeys::new(self);
            missing.into_iter().map(|r| (r, keys.checked_key(r))).collect()
        };
        self.lifecycle_cache.keys.extend(prepared);
    }
    fn prepare_lifecycle_targets(&mut self, g: &G, path: &'static str) -> Option<usize> {
        self.prepare_lifecycle_cache(g);
        let slot = match path {
            "lifecycle.update" => 0,
            "lifecycle.layout" => 1,
            _ => return None,
        };
        if self.lifecycle_cache.targets[slot].is_some() {
            return Some(slot);
        }
        let own = if slot == 0 { &self.update_handlers } else { &self.layout_handlers };
        let mut targets: BTreeSet<_> = own.iter().copied().filter(|&r| self.is_mounted(r)).collect();
        let listeners = self.lifecycle_listeners.clone();
        self.cache_lifecycle_keys(&listeners);
        for listener in listeners {
            if !self.lifecycle_cache.keys.get(&listener).is_some_and(Option::is_some) {
                continue;
            }
            let Some(t) = self.thing(listener).filter(|t| !t.listeners_detached) else { continue };
            for (layer, def) in [(LayerKind::Template, t.template), (LayerKind::Own, Some(t.def))] {
                let Some(d) = def.and_then(|d| self.program.def(d)) else { continue };
                for line in &d.layer.handlers {
                    let crate::compile::HandlerKind::Listen {
                        thing: name,
                        target: crate::compile::CaptureTarget::Event { path: event, .. },
                    } = &line.kind
                    else {
                        continue;
                    };
                    if *event != path {
                        continue;
                    }
                    if let Some(target) = super::names::listened(self, Site::Thing(listener, layer), name)
                        .filter(|&r| self.is_mounted(r))
                    {
                        targets.insert(target);
                    }
                }
            }
        }
        let owners: Vec<_> = targets.iter().copied().collect();
        self.cache_lifecycle_keys(&owners);
        targets.retain(|r| self.lifecycle_cache.keys.get(r).is_some_and(Option::is_some));
        self.lifecycle_cache.targets[slot] = Some(targets);
        Some(slot)
    }
    pub fn lifecycle_targets(&mut self, g: &G, path: &'static str) -> Vec<ThingRef> {
        let Some(slot) = self.prepare_lifecycle_targets(g, path) else { return Vec::new() };
        self.lifecycle_cache.targets[slot].iter().flatten().copied().collect()
    }
    pub fn lifecycle_update_member(&mut self, g: &G, thing: ThingRef) -> bool {
        self.prepare_lifecycle_targets(g, "lifecycle.update");
        self.lifecycle_cache.targets[0].as_ref().is_some_and(|set| set.contains(&thing))
    }
    pub fn order_lifecycle(&mut self, g: &G, owners: Vec<ThingRef>) -> Vec<ThingRef> {
        self.prepare_lifecycle_cache(g);
        self.cache_lifecycle_keys(&owners);
        let mut keyed: Vec<_> = owners
            .into_iter()
            .filter_map(|r| Some((self.lifecycle_cache.keys.get(&r)?.as_ref()?.clone(), r)))
            .collect();
        if keyed.len() > 1 {
            keyed.sort();
        }
        keyed.into_iter().map(|(_, r)| r).collect()
    }
    pub fn lifecycle_listener_owners(&mut self, g: &G) -> Vec<ThingRef> {
        self.prepare_lifecycle_cache(g);
        let owners: Vec<_> = self
            .lifecycle_listeners
            .iter()
            .copied()
            .filter(|&r| self.thing(r).is_some_and(|t| !t.listeners_detached))
            .collect();
        self.order_lifecycle(g, owners)
    }

    /// A mounted thing's place in `pre_order`, as a key that sorts in that
    /// order; `None` when `pre_order` does not reach it.
    fn tree_key(&self, r: ThingRef) -> Option<Vec<u32>> {
        let mut key = Vec::new();
        let mut at = r;
        loop {
            let t = self.thing(at)?;
            let Some(parent) = t.parent else {
                let root = if self.destinations.is_empty() {
                    (self.root == Some(at)).then_some(0)
                } else {
                    self.destinations.iter().position(|d| d.root == at)
                };
                key.push(u32::try_from(root?).ok()?);
                break;
            };
            let copy = self.copy(t.copy)?;
            let slot = self.slot(copy.slot)?;
            let copy_at = slot.copies.iter().position(|&c| c == t.copy)?;
            let slot_at = self.thing(parent)?.children.iter().position(|&s| s == copy.slot)?;
            (copy.thing == Some(at)).then_some(())?;
            key.push(u32::try_from(copy_at).ok()?);
            key.push(u32::try_from(slot_at).ok()?);
            at = parent;
        }
        key.reverse();
        Some(key)
    }

    /// Takes a thing's record out without freeing its place: the thing
    /// reads as removed until `put_thing` or `release_thing`.
    pub fn take_thing(&mut self, r: ThingRef) -> Option<ThingRec> {
        self.things.get_mut(r.index as usize).filter(|e| e.generation == r.generation)?.rec.take()
    }

    /// Puts a taken record back.
    pub fn put_thing(&mut self, r: ThingRef, rec: ThingRec) {
        if let Some(entry) =
            self.things.get_mut(r.index as usize).filter(|e| e.generation == r.generation && e.rec.is_none())
        {
            entry.rec = Some(rec);
            self.dirty_parents.full = true;
        }
    }

    /// Frees a taken thing's place; its generation moves on, so old
    /// references are detached (07 §8.5).
    pub fn release_thing(&mut self, r: ThingRef) {
        if let Some(entry) =
            self.things.get_mut(r.index as usize).filter(|e| e.generation == r.generation && e.rec.is_none())
        {
            entry.generation = entry.generation.wrapping_add(1);
            self.free_things.push(r.index);
        }
    }

    /// Adds a slot; the open transaction records it as created.
    pub fn add_slot(&mut self, slot: Slot) -> SlotId {
        let id = if let Some(index) = self.free_slots.pop()
            && let Some(entry) = self.slots.get_mut(index as usize)
        {
            *entry = Some(slot);
            SlotId(index)
        } else {
            self.slots.push(Some(slot));
            SlotId(self.slots.len() as u32 - 1)
        };
        if let Some(txn) = self.txn.as_mut() {
            txn.born_slots.insert(id);
        }
        id
    }

    /// Takes a slot out without freeing its place, like `take_thing`.
    pub fn take_slot(&mut self, id: SlotId) -> Option<Slot> {
        self.slots.get_mut(id.0 as usize)?.take()
    }

    pub fn put_slot(&mut self, id: SlotId, slot: Slot) {
        if let Some(entry) = self.slots.get_mut(id.0 as usize).filter(|e| e.is_none()) {
            *entry = Some(slot);
            self.dirty_parents.full = true;
        }
    }

    /// Frees a taken slot's place.
    pub fn release_slot(&mut self, id: SlotId) {
        if self.slots.get(id.0 as usize).is_some_and(Option::is_none) {
            self.free_slots.push(id.0);
        }
    }

    /// Adds a copy; the open transaction records it as created.
    pub fn add_copy(&mut self, copy: Copy) -> CopyId {
        let id = if let Some(index) = self.free_copies.pop()
            && let Some(entry) = self.copies.get_mut(index as usize)
        {
            *entry = Some(copy);
            CopyId(index)
        } else {
            self.copies.push(Some(copy));
            CopyId(self.copies.len() as u32 - 1)
        };
        if let Some(txn) = self.txn.as_mut() {
            txn.born_copies.insert(id);
        }
        id
    }

    /// Takes a copy out without freeing its place, like `take_thing`.
    pub fn take_copy(&mut self, id: CopyId) -> Option<Copy> {
        self.copies.get_mut(id.0 as usize)?.take()
    }

    pub fn put_copy(&mut self, id: CopyId, copy: Copy) {
        if let Some(entry) = self.copies.get_mut(id.0 as usize).filter(|e| e.is_none()) {
            *entry = Some(copy);
            self.dirty_parents.full = true;
        }
    }

    /// Frees a taken copy's place.
    pub fn release_copy(&mut self, id: CopyId) {
        if self.copies.get(id.0 as usize).is_some_and(Option::is_none) {
            self.free_copies.push(id.0);
        }
    }

    pub fn add_watcher(&mut self, watcher: Watcher) -> WatcherId {
        if let Some(index) = self.free_watchers.pop()
            && let Some(entry) = self.watchers.get_mut(index as usize)
        {
            *entry = Some(watcher);
            return WatcherId(index);
        }
        self.watchers.push(Some(watcher));
        WatcherId(self.watchers.len() as u32 - 1)
    }

    /// Takes a watcher out without freeing its place, like `take_thing`.
    pub fn take_watcher(&mut self, id: WatcherId) -> Option<Watcher> {
        self.watchers.get_mut(id.0 as usize)?.take()
    }

    pub fn put_watcher(&mut self, id: WatcherId, watcher: Watcher) {
        if let Some(entry) = self.watchers.get_mut(id.0 as usize).filter(|e| e.is_none()) {
            *entry = Some(watcher);
        }
    }

    /// Frees a taken watcher's place.
    pub fn release_watcher(&mut self, id: WatcherId) {
        if self.watchers.get(id.0 as usize).is_some_and(Option::is_none) {
            self.free_watchers.push(id.0);
        }
    }

    /// The def and layer a site's lines are written in.
    pub fn site_def(&self, site: Site) -> Option<DefId> {
        let (def, template, layer) = match site {
            Site::Definition(def) => return Some(def),
            Site::Thing(r, layer) => {
                let t = self.thing(r)?;
                (t.def, t.template, layer)
            }
            Site::Copy(c, layer) => {
                let def = self.slot(self.copy(c)?.slot)?.def;
                (def, self.program.def(def)?.instance_of, layer)
            }
        };
        match layer {
            LayerKind::Template => template,
            LayerKind::Own => Some(def),
        }
    }

    /// The thing `self` names at a site, if it exists yet.
    pub fn site_thing(&self, site: Site) -> Option<ThingRef> {
        match site {
            Site::Thing(r, _) => Some(r),
            Site::Copy(..) | Site::Definition(..) => None,
        }
    }

    /// The logical parent of a site's thing (or of the thing a copy would
    /// mount).
    pub fn site_parent(&self, site: Site) -> Option<ThingRef> {
        match site {
            Site::Definition(..) => None,
            Site::Thing(r, _) => self.thing(r)?.parent,
            Site::Copy(c, _) => self.slot(self.copy(c)?.slot)?.parent,
        }
    }

    /// Where a thing's diagnostics point (10 §5.1 items 3–4).
    pub fn thing_origin(&self, r: ThingRef) -> Option<Origin> {
        let t = self.thing(r)?;
        Some(Origin { identity: t.identity.clone(), file: self.program.file_path(t.def) })
    }

    /// Where a site's diagnostics point: its thing, or for a copy that is
    /// not mounted, its definition.
    pub fn site_origin(&self, site: Site) -> Origin {
        let origin = match site {
            Site::Definition(def) => Some(Origin {
                identity: Rc::from(if self.canvas.is_some() {
                    self.program.identity(def)
                } else {
                    self.program.runtime_identity(def)
                }),
                file: self.program.file_path(def),
            }),
            Site::Thing(r, _) => self.thing_origin(r),
            Site::Copy(c, _) => self.copy(c).and_then(|copy| self.slot(copy.slot)).map(|slot| Origin {
                identity: Rc::from(if self.canvas.is_some() {
                    self.program.identity(slot.def)
                } else {
                    self.program.runtime_identity(slot.def)
                }),
                file: self.program.file_path(slot.def),
            }),
        };
        origin.unwrap_or_else(|| Origin { identity: Rc::from(""), file: Rc::from("") })
    }

    /// The things of the tree in pre-order (07 §1).
    pub fn pre_order(&self) -> Vec<ThingRef> {
        let mut out = Vec::new();
        let mut stack: Vec<ThingRef> = if self.destinations.is_empty() {
            self.root.into_iter().collect()
        } else {
            self.destinations.iter().rev().map(|d| d.root).collect()
        };
        while let Some(r) = stack.pop() {
            let Some(t) = self.thing(r) else { continue };
            out.push(r);
            for slot in t.children.iter().rev() {
                for copy in self.slot(*slot).map(|s| s.copies.as_slice()).unwrap_or(&[]).iter().rev() {
                    if let Some(child) = self.copy(*copy).and_then(|c| c.thing) {
                        stack.push(child);
                    }
                }
            }
        }
        out
    }

    /// The child things of a thing, in order.
    pub fn child_things(&self, r: ThingRef) -> Vec<ThingRef> {
        let Some(t) = self.thing(r) else { return Vec::new() };
        t.children
            .iter()
            .filter_map(|s| self.slot(*s))
            .flat_map(|s| s.copies.iter())
            .filter_map(|c| self.copy(*c).and_then(|c| c.thing))
            .collect()
    }

    /// A sort key of a thing's place in tree pre-order: the positions of
    /// its slot and copy at every level from the root.
    pub fn order_key(&self, r: ThingRef) -> Vec<u32> {
        let mut key = Vec::new();
        let mut at = Some(r);
        while let Some(current) = at {
            let Some(t) = self.thing(current) else { break };
            let Some(copy) = self.copy(t.copy) else { break };
            let Some(parent) = t.parent else {
                if self.destinations.len() > 1 {
                    key.push(self.destinations.iter().position(|d| d.root == current).unwrap_or(0) as u32);
                }
                break;
            };
            let slot_pos = self.thing(parent).and_then(|p| sibling_position(&p.children, &copy.slot));
            let copy_pos = self.slot(copy.slot).and_then(|s| sibling_position(&s.copies, &t.copy));
            key.push(copy_pos.unwrap_or(0) as u32);
            key.push(slot_pos.unwrap_or(0) as u32);
            at = Some(parent);
        }
        key.reverse();
        key
    }

    pub fn now(&self) -> f64 {
        self.task.as_ref().map_or(self.last_time, |t| t.time)
    }

    /// Reports a runtime diagnostic (10 §5): once per code and identity in
    /// a task.
    pub fn report(&mut self, code: &'static str, message: String, origin: Option<Origin>) {
        let key = (code, origin.as_ref().map_or_else(|| Rc::from(""), |o| o.identity.clone()));
        if !self.reported.insert(key) {
            return;
        }
        let mut diagnostic = Diagnostic::new(code, message);
        if let Some(origin) = origin.filter(|o| !o.identity.is_empty()) {
            diagnostic =
                diagnostic.in_file(origin.file.to_string()).with_identity(origin.identity.to_string());
        }
        if let Some(task) = &self.task {
            diagnostic.task = Some(task.seq);
            diagnostic.time = Some(task.time);
        }
        self.diagnostics.push(diagnostic);
    }
}

/// The runtime identity of the thing a diagnostic is about and the file
/// its definition is written in (10 §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub identity: Rc<str>,
    pub file: Rc<str>,
}

/// What the runtime needs of a leaf's schema row, parsed once.
#[derive(Debug, Clone)]
pub(crate) struct LeafInfo {
    pub default: Value,
    pub ty: Option<crate::types::Type>,
    pub range: Option<super::props::Range>,
}
