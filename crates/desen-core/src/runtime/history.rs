//! Local-state history (04 §4): snapshots share immutable values, while
//! stack changes follow the same savepoints as ordinary state writes.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use desen_frame::{GestureKind, GesturePhase};

use super::world::{G, LayerKind, TaskKind, World};
use crate::base::bytes::Count;
use crate::interaction::constants::{HISTORY_STEPS, TYPING_MERGE_MS};
use crate::reactive::NodeId;
use crate::value::{ThingRef, Value};

/// Input facts supplied by the engine; gesture boundaries close after
/// the ending task's handlers and follow-up transactions have settled.
#[derive(Debug, Clone)]
pub enum HistoryInput<I = ThingRef> {
    PointerPress(u64),
    PointerEnd(u64),
    PointerCancelAll,
    /// A real recognized gesture; its kind is never a synthetic pointer id.
    Gesture {
        kind: GestureKind,
        phase: GesturePhase,
    },
    Keyboard,
    MoveKey {
        thing: I,
        key: Rc<str>,
        repeat: bool,
        release: bool,
    },
    Typing {
        thing: I,
    },
    /// Focus or an independent caret movement: ends typing only.
    Boundary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Owner(pub ThingRef, pub LayerKind);

#[derive(Debug, Clone)]
struct Step {
    id: u64,
    group: u64,
    values: BTreeMap<NodeId, (Value, Value)>,
}

impl Step {
    /// The bytes of a shared step, if `seen` has not counted it yet.
    fn heap_bytes(step: &Rc<Step>, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        if !seen.insert(Rc::as_ptr(step) as usize) {
            return 0;
        }
        let Step { id: _, group: _, values } = &**step;
        2 * size_of::<usize>()
            + size_of::<Step>()
            + Count::Most.map(values.len(), size_of::<NodeId>(), size_of::<(Value, Value)>())
            + values
                .values()
                .map(|(before, after)| before.heap_bytes(seen) + after.heap_bytes(seen))
                .sum::<usize>()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Stack {
    cells: Vec<NodeId>,
    signal: NodeId,
    mounting: bool,
    pending_layout: bool,
    undo: VecDeque<Rc<Step>>,
    redo: Vec<Rc<Step>>,
    open: Option<(u64, Rc<Step>)>,
    /// The history group key `group-history` gave the step of the merge
    /// group it names; that step joins the group when it closes (04 §4.3
    /// item 5).
    joining: Option<(u64, Value)>,
    /// The open history group: its key and the id of its step, the last
    /// undo step, while no other step, `undo`, `redo` or `clear-history`
    /// has ended it.
    group: Option<(Value, u64)>,
    /// The last authored step that changed each cell, for layout sync.
    causes: BTreeMap<NodeId, u64>,
    replayed: BTreeSet<NodeId>,
}

impl Stack {
    /// The bytes of a shared stack, if `seen` has not counted it yet.
    pub(crate) fn heap_bytes(self: &Rc<Self>, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        if !seen.insert(Rc::as_ptr(self) as usize) {
            return 0;
        }
        let Stack {
            cells,
            signal: _,
            mounting: _,
            pending_layout: _,
            undo,
            redo,
            open,
            joining,
            group,
            causes,
            replayed,
        } = &**self;
        2 * size_of::<usize>()
            + size_of::<Stack>()
            + cells.capacity() * size_of::<NodeId>()
            + (undo.capacity() + redo.capacity()) * size_of::<Rc<Step>>()
            + undo
                .iter()
                .chain(redo)
                .chain(open.as_ref().map(|(_, step)| step))
                .map(|step| Step::heap_bytes(step, seen))
                .sum::<usize>()
            + joining.as_ref().map_or(0, |(_, key)| key.heap_bytes(seen))
            + group.as_ref().map_or(0, |(key, _)| key.heap_bytes(seen))
            + Count::Most.map(causes.len(), size_of::<NodeId>(), size_of::<u64>())
            + Count::Most.set(replayed.len(), size_of::<NodeId>())
    }

    fn changed(&self) -> bool {
        self.open.as_ref().is_some_and(|(_, step)| !step.values.is_empty())
    }

    fn available(&self, redo: bool) -> bool {
        if redo { !self.changed() && !self.redo.is_empty() } else { self.changed() || !self.undo.is_empty() }
    }

    fn bits(&self) -> f64 {
        f64::from(u8::from(self.available(false)) + 2 * u8::from(self.available(true)))
    }

    /// Closes the open step. A step `group-history` keyed joins the open
    /// group of an equal key, or opens a new group; any other step ends
    /// the group. A step without a net change is no step and leaves the
    /// group as it is (04 §4.2 item 3, §4.3 item 5).
    fn close(&mut self) {
        let Some((held, step)) = self.open.take() else { return };
        let joining = self.joining.take_if(|(group, _)| *group == held).map(|(_, key)| key);
        if step.values.is_empty() {
            return;
        }
        self.redo.clear();
        if let Some(key) = joining {
            let id = match &self.group {
                Some((open, id)) if open.same(&key) => Some(*id),
                _ => None,
            };
            if let Some(target) = id.and_then(|id| self.undo.back_mut().filter(|back| back.id == id)) {
                let target = Rc::make_mut(target);
                for (cell, (before, after)) in &step.values {
                    update(target, *cell, before.clone(), after.clone());
                }
                let into = target.id;
                for cause in self.causes.values_mut() {
                    if *cause == step.id {
                        *cause = into;
                    }
                }
                if target.values.is_empty() {
                    self.undo.pop_back();
                    self.group = None;
                }
                return;
            }
            self.group = Some((key, step.id));
        } else {
            self.group = None;
        }
        self.undo.push_back(step);
        if self.undo.len() > HISTORY_STEPS {
            self.undo.pop_front();
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Task,
    Pointer,
    Typing,
    Move,
}

impl Context {
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        let Context {
            serial: _,
            group: _,
            task_group: _,
            mode: _,
            pointer: _,
            gesture,
            typing: _,
            typing_target: _,
            typing_accepted: _,
            task_changed: _,
            moving,
            ending: _,
            initial_layout: _,
        } = self;
        moving.as_ref().map_or(0, |(_, name, _)| Value::text_bytes(name, seen))
            + gesture.as_ref().map_or(0, |(_, kinds)| kinds.capacity() * std::mem::size_of::<GestureKind>())
    }
}

#[derive(Debug, Clone, Default)]
struct Context {
    serial: u64,
    group: u64,
    task_group: u64,
    mode: Mode,
    pointer: Option<(u64, u64)>,
    gesture: Option<(u64, Vec<GestureKind>)>,
    typing: Option<(ThingRef, u64, f64)>,
    typing_target: Option<ThingRef>,
    typing_accepted: bool,
    task_changed: bool,
    moving: Option<(ThingRef, Rc<str>, u64)>,
    ending: bool,
    initial_layout: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Histories {
    cells: BTreeMap<NodeId, Owner>,
    owners: BTreeSet<Owner>,
    journal: Vec<(Owner, Rc<Stack>)>,
    context: Context,
    /// Only accepted built-in writes through input.value may merge typing.
    pub via_input: bool,
    /// Layout's sync prefix appends to the step that produced that cell.
    pub syncing: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Checkpoint {
    at: usize,
    context: Context,
}

impl Histories {
    /// About how many heap bytes the histories hold: their tables as most
    /// their B-trees hold, and each stack and step once across the calls
    /// that share `seen`.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let Histories { cells, owners, journal, context, via_input: _, syncing: _ } = self;
        Count::Most.map(cells.len(), size_of::<NodeId>(), size_of::<Owner>())
            + Count::Most.set(owners.len(), size_of::<Owner>())
            + journal.capacity() * size_of::<(Owner, Rc<Stack>)>()
            + journal.iter().map(|(_, stack)| stack.heap_bytes(seen)).sum::<usize>()
            + context.heap_bytes(seen)
    }

    fn next(&mut self) -> u64 {
        self.context.serial += 1;
        self.context.serial
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint { at: self.journal.len(), context: self.context.clone() }
    }

    pub fn contains(&self, cell: NodeId) -> bool {
        self.cells.contains_key(&cell)
    }
}

fn stack(w: &World, owner: Owner) -> Option<&Rc<Stack>> {
    let t = w.thing(owner.0)?;
    match owner.1 {
        LayerKind::Own => t.own.history.as_ref(),
        LayerKind::Template => t.template_decls.history.as_ref(),
    }
}

fn stack_mut(w: &mut World, owner: Owner) -> Option<&mut Option<Rc<Stack>>> {
    let t = w.thing_mut(owner.0)?;
    Some(match owner.1 {
        LayerKind::Own => &mut t.own.history,
        LayerKind::Template => &mut t.template_decls.history,
    })
}

fn change(w: &mut World, g: &mut G, owner: Owner, f: impl FnOnce(&mut Stack)) {
    let Some(before) = stack(w, owner).cloned() else { return };
    if w.txn.is_some() || !w.marks.is_empty() {
        w.history.journal.push((owner, before));
    }
    let Some(Some(entry)) = stack_mut(w, owner) else { return };
    let entry = Rc::make_mut(entry);
    f(entry);
    g.write(entry.signal, Value::Number(entry.bits()));
}

pub(crate) fn rollback(w: &mut World, checkpoint: Checkpoint) {
    while w.history.journal.len() > checkpoint.at {
        let Some((owner, old)) = w.history.journal.pop() else { break };
        if let Some(entry) = stack_mut(w, owner) {
            *entry = Some(old);
        }
    }
    w.history.context = checkpoint.context;
}

pub(crate) fn commit(w: &mut World) {
    w.history.journal.clear();
}

pub(crate) fn install(w: &mut World, g: &mut G, thing: ThingRef, layer: LayerKind) {
    if w.canvas.is_some() {
        return;
    }
    let Some(t) = w.thing(thing) else { return };
    let (def, nodes) = match layer {
        LayerKind::Own => (Some(t.def), &t.own),
        LayerKind::Template => (t.template, &t.template_decls),
    };
    let Some(d) = def.and_then(|d| w.program.def(d)) else { return };
    let Some(names) = &d.layer.history else { return };
    let cells: Vec<_> = names
        .iter()
        .filter_map(|name| {
            let i = d.layer.locals.iter().position(|local| &local.name == name)?;
            nodes.locals.get(i).copied()
        })
        .collect();
    let owner = Owner(thing, layer);
    w.history.cells.extend(cells.iter().map(|cell| (*cell, owner)));
    w.history.owners.insert(owner);
    let history = Stack {
        cells,
        signal: g.cell(Value::Number(0.0)),
        mounting: true,
        pending_layout: true,
        undo: VecDeque::new(),
        redo: Vec::new(),
        open: None,
        joining: None,
        group: None,
        causes: BTreeMap::new(),
        replayed: BTreeSet::new(),
    };
    if let Some(entry) = stack_mut(w, owner) {
        *entry = Some(Rc::new(history));
    }
}

pub(crate) fn forget(w: &mut World, g: &mut G, owner: Owner, entry: Option<&Rc<Stack>>) {
    w.history.owners.remove(&owner);
    if let Some(entry) = entry {
        for cell in &entry.cells {
            w.history.cells.remove(cell);
        }
        g.remove(entry.signal);
    }
}

fn owners(w: &World) -> Vec<Owner> {
    w.history.owners.iter().copied().collect()
}

fn close_all(w: &mut World, g: &mut G) {
    for owner in owners(w) {
        if stack(w, owner).is_some_and(|s| s.open.is_some()) {
            change(w, g, owner, Stack::close);
        }
    }
}

fn close_group(w: &mut World, g: &mut G, group: u64) {
    for owner in owners(w) {
        if stack(w, owner).is_some_and(|s| s.open.as_ref().is_some_and(|(id, _)| *id == group)) {
            change(w, g, owner, Stack::close);
        }
    }
}

pub(crate) fn begin(w: &mut World, g: &mut G, _kind: TaskKind) {
    if let Some((_, group, time)) = w.history.context.typing
        && w.now() - time >= TYPING_MERGE_MS
    {
        close_group(w, g, group);
        w.history.context.typing = None;
    }
    let task_group = w.history.next();
    let (mode, group) = if let Some((group, _)) = &w.history.context.gesture {
        (Mode::Pointer, *group)
    } else {
        match w.history.context.pointer {
            Some((_, group)) => (Mode::Pointer, group),
            None => (Mode::Task, task_group),
        }
    };
    w.history.context.task_group = task_group;
    w.history.context.mode = mode;
    w.history.context.group = group;
    w.history.context.ending = false;
    w.history.context.typing_target = None;
    w.history.context.typing_accepted = false;
    w.history.context.task_changed = false;
    w.history.context.initial_layout = false;
}

/// The first layout's sync and settle complete the mounted stack's baseline.
/// Later layout tasks use the usual authored causes and ordinary writes.
pub(crate) fn sync(w: &mut World, _g: &mut G, active: bool) {
    w.history.syncing = active;
    if active {
        w.history.context.initial_layout = true;
        if let Some(txn) = w.txn.as_mut() {
            txn.history.context.initial_layout = true;
        }
    }
}

/// A converged layout consumes initialization even when it wrote no bind.
/// It completes before the authored lifecycle.layout handlers run.
pub(crate) fn layout_complete(w: &mut World) {
    for owner in owners(w) {
        if stack(w, owner).is_some_and(|s| s.pending_layout)
            && let Some(Some(entry)) = stack_mut(w, owner)
        {
            Rc::make_mut(entry).pending_layout = false;
        }
    }
}

pub(crate) fn input(w: &mut World, g: &mut G, input: HistoryInput) {
    if matches!(&input, HistoryInput::Keyboard | HistoryInput::Typing { .. } | HistoryInput::MoveKey { .. })
        && let Some((group, kinds)) = w.history.context.gesture.take()
    {
        close_group(w, g, group);
        let continuation = w.history.next();
        w.history.context.gesture = Some((continuation, kinds));
    }
    match input {
        HistoryInput::PointerPress(id) => {
            close_all(w, g);
            let group = w.history.next();
            w.history.context.pointer = Some((id, group));
            w.history.context.group = group;
            w.history.context.mode = Mode::Pointer;
            w.history.context.typing = None;
            w.history.context.moving = None;
        }
        HistoryInput::PointerEnd(id) => {
            if let Some((pointer, group)) = w.history.context.pointer
                && pointer == id
            {
                w.history.context.group = group;
                w.history.context.mode = Mode::Pointer;
                w.history.context.ending = true;
            }
        }
        HistoryInput::PointerCancelAll => {
            let group = w
                .history
                .context
                .gesture
                .as_ref()
                .map(|(group, _)| *group)
                .or_else(|| w.history.context.pointer.map(|(_, group)| group));
            if let Some(group) = group {
                w.history.context.group = group;
                w.history.context.mode = Mode::Pointer;
                w.history.context.ending = true;
            }
        }
        HistoryInput::Gesture { kind, phase } => {
            if phase == GesturePhase::Begin {
                if w.history.context.gesture.as_ref().is_some_and(|(_, kinds)| kinds.is_empty())
                    && let Some((group, _)) = w.history.context.gesture.take()
                {
                    close_group(w, g, group);
                }
                w.history.context.ending = false;
                if w.history.context.gesture.is_none() {
                    let group = match w.history.context.pointer.take() {
                        Some((_, group)) => group,
                        None => {
                            close_all(w, g);
                            w.history.next()
                        }
                    };
                    w.history.context.gesture = Some((group, Vec::new()));
                    w.history.context.typing = None;
                    w.history.context.moving = None;
                }
                if let Some((group, kinds)) = &mut w.history.context.gesture {
                    if !kinds.contains(&kind) {
                        kinds.push(kind);
                    }
                    w.history.context.group = *group;
                    w.history.context.mode = Mode::Pointer;
                }
            } else if matches!(phase, GesturePhase::End | GesturePhase::Cancel)
                && let Some((group, kinds)) = &mut w.history.context.gesture
            {
                kinds.retain(|active| *active != kind);
                w.history.context.group = *group;
                w.history.context.mode = Mode::Pointer;
                w.history.context.ending = kinds.is_empty();
            }
        }
        HistoryInput::Keyboard => {
            if let Some((_, group)) = w.history.context.pointer {
                close_group(w, g, group);
            }
            if let Some((_, _, group)) = w.history.context.moving.clone() {
                close_group(w, g, group);
            }
            let group = w.history.next();
            if let Some((id, _)) = w.history.context.pointer {
                w.history.context.pointer = Some((id, w.history.next()));
            }
            w.history.context.group = group;
            w.history.context.task_group = group;
            w.history.context.mode = Mode::Task;
            w.history.context.moving = None;
        }
        HistoryInput::Typing { thing } => {
            if w.history.context.mode == Mode::Pointer {
                close_group(w, g, w.history.context.group);
                if let Some((id, _)) = w.history.context.pointer {
                    w.history.context.pointer = Some((id, w.history.next()));
                }
            }
            let group = match w.history.context.typing {
                _ if w.history.context.mode == Mode::Typing
                    && w.history.context.typing_target == Some(thing) =>
                {
                    w.history.context.group
                }
                Some((previous, group, time)) if previous == thing && w.now() - time < TYPING_MERGE_MS => {
                    group
                }
                _ => {
                    if let Some((_, group, _)) = w.history.context.typing {
                        close_group(w, g, group);
                    }
                    w.history.next()
                }
            };
            w.history.context.mode = Mode::Typing;
            w.history.context.group = group;
            w.history.context.typing_target = Some(thing);
        }
        HistoryInput::MoveKey { thing, key, repeat, release } => {
            if let Some((id, group)) = w.history.context.pointer {
                close_group(w, g, group);
                w.history.context.pointer = Some((id, w.history.next()));
            }
            let group = match &w.history.context.moving {
                Some((previous, prior_key, group))
                    if *previous == thing && *prior_key == key && (repeat || release) =>
                {
                    *group
                }
                _ => {
                    close_all(w, g);
                    w.history.next()
                }
            };
            w.history.context.mode = Mode::Move;
            w.history.context.group = group;
            w.history.context.moving = Some((thing, key, group));
            w.history.context.typing = None;
            w.history.context.ending = release;
        }
        HistoryInput::Boundary => {
            if let Some((_, group, _)) = w.history.context.typing.take() {
                close_group(w, g, group);
            }
            w.history.context.typing_target = None;
        }
    }
    // An input boundary is an engine fact even if its authored writes roll back.
    let context = w.history.context.clone();
    if let Some(txn) = w.txn.as_mut() {
        let mut boundary = context;
        boundary.typing_accepted = txn.history.context.typing_accepted;
        boundary.task_changed = txn.history.context.task_changed;
        txn.history.context = boundary;
    }
}

pub(crate) fn end(w: &mut World, g: &mut G) {
    if !w.history.context.typing_accepted
        && w.history.context.task_changed
        && let Some((_, group, _)) = w.history.context.typing.take()
    {
        close_group(w, g, group);
    }
    let c = w.history.context.clone();
    for owner in owners(w) {
        if stack(w, owner).is_some_and(|s| s.mounting) {
            change(w, g, owner, |s| s.mounting = false);
        }
        let open = stack(w, owner).and_then(|s| s.open.as_ref()).map(|(group, _)| *group);
        let keep = !c.ending
            && (c.gesture.as_ref().is_some_and(|(group, _)| Some(*group) == open)
                || c.pointer.is_some_and(|(_, group)| Some(group) == open)
                || c.typing.is_some_and(|(_, group, _)| Some(group) == open)
                || c.moving.as_ref().is_some_and(|(_, _, group)| Some(*group) == open));
        if open.is_some() && !keep {
            change(w, g, owner, Stack::close);
        }
        // A `group-history` whose step made no change ends with its task.
        let held = stack(w, owner).and_then(|s| s.open.as_ref()).map(|(group, _)| *group);
        if stack(w, owner).is_some_and(|s| s.joining.as_ref().is_some_and(|(group, _)| Some(*group) != held))
        {
            change(w, g, owner, |s| s.joining = None);
        }
    }
    if w.history.context.ending {
        match w.history.context.mode {
            Mode::Pointer => {
                w.history.context.pointer = None;
                w.history.context.gesture = None;
            }
            Mode::Move => w.history.context.moving = None,
            _ => {}
        }
    }
}

fn update(step: &mut Step, cell: NodeId, before: Value, after: Value) {
    let first = step.values.get(&cell).map_or(before, |(value, _)| value.clone());
    if first.same(&after) {
        step.values.remove(&cell);
    } else {
        step.values.insert(cell, (first, after));
    }
}

/// Handler writes before a built-in accepts its text edit still belong
/// to that same task. Rejoin them when its typing classification is known.
fn accept_typing(w: &mut World, g: &mut G) {
    let (task_group, group) = (w.history.context.task_group, w.history.context.group);
    for owner in owners(w) {
        // This task's `group-history` names the step its writes join,
        // which is now the typing step (04 §4.3 item 5).
        if stack(w, owner).is_some_and(|s| s.joining.as_ref().is_some_and(|(id, _)| *id == task_group)) {
            change(w, g, owner, |s| {
                if let Some((id, _)) = s.joining.as_mut() {
                    *id = group;
                }
            });
        }
        if stack(w, owner).is_none_or(|s| s.open.as_ref().is_none_or(|(id, _)| *id != task_group)) {
            continue;
        }
        change(w, g, owner, |s| {
            let Some((_, pending)) = s.open.take() else { return };
            let mut step = if s.undo.back().is_some_and(|step| step.group == group)
                && let Some(step) = s.undo.pop_back()
            {
                step
            } else {
                Rc::new(Step { id: pending.id, group, values: BTreeMap::new() })
            };
            for (cell, (before, after)) in &pending.values {
                update(Rc::make_mut(&mut step), *cell, before.clone(), after.clone());
                s.causes.insert(*cell, step.id);
            }
            s.open = Some((group, step));
        });
    }
    w.history.context.typing_accepted = true;
}

pub(crate) fn record(w: &mut World, g: &mut G, cell: NodeId, before: Value, after: Value) {
    let Some(owner) = w.history.cells.get(&cell).copied() else { return };
    if before.same(&after) {
        return;
    }
    if stack(w, owner).is_some_and(|s| s.mounting || s.pending_layout && w.history.context.initial_layout) {
        return;
    }
    if w.history.syncing {
        if stack(w, owner).is_some_and(|s| s.replayed.contains(&cell)) {
            return;
        }
        let cause = stack(w, owner).and_then(|s| s.causes.get(&cell)).copied();
        if let Some(cause) = cause {
            let exists = stack(w, owner).is_some_and(|s| {
                s.open.as_ref().is_some_and(|(_, step)| step.id == cause)
                    || s.undo.iter().any(|step| step.id == cause)
            });
            if exists {
                change(w, g, owner, |s| {
                    let step = s
                        .open
                        .as_mut()
                        .map(|(_, step)| step)
                        .filter(|step| step.id == cause)
                        .or_else(|| s.undo.iter_mut().find(|step| step.id == cause));
                    if let Some(step) = step {
                        update(Rc::make_mut(step), cell, before, after);
                    }
                    s.undo.retain(|step| !step.values.is_empty());
                });
                return;
            }
        }
    }
    let candidate = w.history.context.mode == Mode::Typing;
    if candidate && w.history.via_input && !w.history.context.typing_accepted {
        accept_typing(w, g);
    }
    let typing = candidate && w.history.context.typing_accepted;
    let group = if candidate && !typing { w.history.context.task_group } else { w.history.context.group };
    w.history.context.task_changed = true;
    let id = w.history.next();
    change(w, g, owner, |s| {
        s.pending_layout = false;
        if s.open.as_ref().is_some_and(|(held, _)| *held != group) {
            s.close();
        }
        let (_, step) =
            s.open.get_or_insert_with(|| (group, Rc::new(Step { id, group, values: BTreeMap::new() })));
        update(Rc::make_mut(step), cell, before, after);
        s.causes.insert(cell, step.id);
        s.replayed.remove(&cell);
    });
    if typing
        && w.history.via_input
        && let Some(thing) = w.history.context.typing_target
    {
        w.history.context.typing = Some((thing, group, w.now()));
    }
}

/// The readout layer: a template file sees its template stack; other
/// callers see the own stack when present, otherwise the template stack.
pub(crate) fn owner(w: &World, thing: ThingRef, site: Option<super::world::Site>) -> Option<Owner> {
    let t = w.thing(thing)?;
    let template_file = t.template.and_then(|d| w.program.def(d)).map(|d| d.file);
    let site_file = site.and_then(|s| w.site_def(s)).and_then(|d| w.program.def(d)).map(|d| d.file);
    let layer = if template_file.is_some() && template_file == site_file {
        LayerKind::Template
    } else if t.own.history.is_some() {
        LayerKind::Own
    } else {
        LayerKind::Template
    };
    stack(w, Owner(thing, layer)).map(|_| Owner(thing, layer))
}

pub(crate) fn readout(w: &World, thing: ThingRef, site: Option<super::world::Site>) -> Option<NodeId> {
    stack(w, owner(w, thing, site)?).map(|s| s.signal)
}

/// The built-in considers eligible blocks before applying own-layer priority.
pub(crate) fn available_owner(w: &World, thing: ThingRef, redo: bool) -> Option<Owner> {
    [LayerKind::Own, LayerKind::Template]
        .into_iter()
        .map(|layer| Owner(thing, layer))
        .find(|owner| stack(w, *owner).is_some_and(|s| s.available(redo)))
}

pub(crate) fn nearest(w: &World, mut thing: ThingRef, redo: bool) -> Option<ThingRef> {
    loop {
        let t = w.thing(thing)?;
        if !t.leaving && available_owner(w, thing, redo).is_some() {
            return Some(thing);
        }
        thing = t.parent?;
    }
}

pub(crate) fn undo(w: &mut World, g: &mut G, owner: Owner, redo: bool) -> bool {
    close_all(w, g);
    let group = w.history.next();
    if let Some((id, _)) = w.history.context.pointer {
        w.history.context.pointer = Some((id, group));
    }
    if let Some((active, _)) = &mut w.history.context.gesture {
        *active = group;
    }
    w.history.context.group = group;
    w.history.context.task_group = group;
    w.history.context.mode = Mode::Task;
    w.history.context.typing_accepted = false;
    w.history.context.typing = None;
    w.history.context.moving = None;
    let step = stack(w, owner).and_then(|s| if redo { s.redo.last() } else { s.undo.back() }).cloned();
    let Some(step) = step else { return false };
    change(w, g, owner, |s| {
        if redo {
            s.redo.pop();
            s.undo.push_back(step.clone());
        } else {
            s.undo.pop_back();
            s.redo.push(step.clone());
        }
        s.group = None;
        for cell in step.values.keys() {
            // A normalization caused by replay is not a new authored step.
            s.causes.remove(cell);
            s.replayed.insert(*cell);
        }
    });
    for (cell, (before, after)) in &step.values {
        if let Ok(value) = g.read(*cell, &mut super::NoCompute) {
            w.live.written.entry(*cell).or_insert(value);
        }
        g.write(*cell, if redo { after.clone() } else { before.clone() });
    }
    true
}

pub(crate) fn undo_cell(w: &mut World, g: &mut G, cell: NodeId, redo: bool) -> bool {
    let Some(owner) = w.history.cells.get(&cell).copied() else { return false };
    undo(w, g, owner, redo)
}

/// Establishes the listed cells' current values as a new history baseline.
pub(crate) fn clear_cell(w: &mut World, g: &mut G, cell: NodeId) -> bool {
    let Some(owner) = w.history.cells.get(&cell).copied() else { return false };
    change(w, g, owner, |s| {
        s.undo.clear();
        s.redo.clear();
        s.open = None;
        s.joining = None;
        s.group = None;
        s.causes.clear();
        s.replayed.clear();
    });
    true
}

/// `group-history` (04 §4.3 item 5): the step of the current merge group
/// on the cell's stack joins the history group keyed `key` when it closes.
pub(crate) fn group_cell(w: &mut World, g: &mut G, cell: NodeId, key: Value) -> bool {
    let Some(owner) = w.history.cells.get(&cell).copied() else { return false };
    // The step this task's writes join, as `record` chooses it: before a
    // typing candidate is accepted, the task's own step.
    let context = &w.history.context;
    let group = if context.mode == Mode::Typing && !context.typing_accepted {
        context.task_group
    } else {
        context.group
    };
    change(w, g, owner, |s| s.joining = Some((group, key)));
    true
}

#[cfg(test)]
pub(super) fn oracle_signal(stack: &Stack) -> NodeId {
    stack.signal
}
#[cfg(test)]
pub(super) fn oracle_snapshot<'a>(w: &'a World, o: &super::oracle::Observer<'a>) -> super::OracleValue {
    use super::oracle::*;
    fn owner(owner: Owner, o: &super::oracle::Observer<'_>) -> OracleValue {
        record([("thing", o.thing_semantic(owner.0)), ("layer", text(layer(owner.1)))])
    }
    fn step<'a>(s: &'a Step, o: &super::oracle::Observer<'a>) -> OracleValue {
        record([
            ("id", uint(s.id)),
            ("group", uint(s.group)),
            (
                "values",
                sorted(s.values.iter().map(|(&cell, (before, after))| {
                    record([
                        ("cell", o.cell_address(cell)),
                        ("before", o.value(before)),
                        ("after", o.value(after)),
                    ])
                })),
            ),
        ])
    }
    fn stack<'a>(s: &'a Stack, o: &super::oracle::Observer<'a>) -> OracleValue {
        record([
            ("cells", sequence(s.cells.iter().map(|&n| o.cell_address(n)))),
            ("signal", o.cell(s.signal)),
            ("mounting", boolean(s.mounting)),
            ("pending_layout", boolean(s.pending_layout)),
            ("undo", sequence(s.undo.iter().map(|s| step(s, o)))),
            ("redo", sequence(s.redo.iter().map(|s| step(s, o)))),
            (
                "open",
                optional(s.open.as_ref(), |(group, s)| {
                    record([("group", uint(*group)), ("step", step(s, o))])
                }),
            ),
            (
                "joining",
                optional(s.joining.as_ref(), |(id, key)| record([("id", uint(*id)), ("key", o.value(key))])),
            ),
            (
                "group",
                optional(s.group.as_ref(), |(key, id)| record([("key", o.value(key)), ("id", uint(*id))])),
            ),
            (
                "causes",
                sorted(
                    s.causes
                        .iter()
                        .map(|(&cell, &id)| record([("cell", o.cell_address(cell)), ("step", uint(id))])),
                ),
            ),
            ("replayed", sorted(s.replayed.iter().map(|&cell| o.cell_address(cell)))),
        ])
    }
    let h = &w.history;
    let c = &h.context;
    let context = record([
        ("serial", uint(c.serial)),
        ("group", uint(c.group)),
        ("task_group", uint(c.task_group)),
        (
            "mode",
            text(match c.mode {
                Mode::Task => "task",
                Mode::Pointer => "pointer",
                Mode::Typing => "typing",
                Mode::Move => "move",
            }),
        ),
        ("pointer", optional(c.pointer, |(id, group)| record([("id", uint(id)), ("group", uint(group))]))),
        (
            "gesture",
            optional(c.gesture.as_ref(), |(group, kinds)| {
                record([
                    ("group", uint(*group)),
                    ("kinds", sequence(kinds.iter().map(|k| text(&format!("{k:?}"))))),
                ])
            }),
        ),
        (
            "typing",
            optional(c.typing, |(thing, group, time)| {
                record([("thing", o.thing_semantic(thing)), ("group", uint(group)), ("time", real(time))])
            }),
        ),
        ("typing_target", optional(c.typing_target, |r| o.thing_semantic(r))),
        ("typing_accepted", boolean(c.typing_accepted)),
        ("task_changed", boolean(c.task_changed)),
        (
            "moving",
            optional(c.moving.as_ref(), |(thing, key, group)| {
                record([("thing", o.thing_semantic(*thing)), ("key", text(key)), ("group", uint(*group))])
            }),
        ),
        ("ending", boolean(c.ending)),
        ("initial_layout", boolean(c.initial_layout)),
    ]);
    let stacks = w.pre_order().into_iter().flat_map(|r| {
        let t = w.thing(r).expect("actual history owner");
        [(LayerKind::Own, t.own.history.as_ref()), (LayerKind::Template, t.template_decls.history.as_ref())]
            .into_iter()
            .filter_map(move |(l, s)| {
                s.map(|s| record([("owner", owner(Owner(r, l), o)), ("stack", stack(s, o))]))
            })
    });
    record([
        (
            "cells",
            sorted(
                h.cells
                    .iter()
                    .map(|(&cell, &own)| record([("cell", o.cell_address(cell)), ("owner", owner(own, o))])),
            ),
        ),
        ("owners", sorted(h.owners.iter().map(|&own| owner(own, o)))),
        ("stacks", sequence(stacks)),
        (
            "journal",
            sequence(
                h.journal.iter().map(|(own, s)| record([("owner", owner(*own, o)), ("stack", stack(s, o))])),
            ),
        ),
        ("context", context),
        ("via_input", boolean(h.via_input)),
        ("syncing", boolean(h.syncing)),
    ])
}
