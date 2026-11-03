//! Authored ME1–ME5 ownership. Decoder pixels stay in the shell.
use super::evaluate::Step;
use super::scope::Cx;
use super::world::{Effect, G, NodeKind};
use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use crate::eval::EvalResult;
use crate::eval::select::{self, LocationStep};
use crate::paint::FrameIds;
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::value::{ThingRef, Value};
use desen_frame::{
    DataPart, DataReply, MediaKind, MediaOpen, MediaSettings, MediaSource, ReplyValue, Request,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::mem::size_of;
use std::rc::Rc;

type Key = (u64, Leaf);

pub(super) fn paint_node(thing: &super::world::ThingRec, leaf: Leaf) -> Option<NodeId> {
    (leaf == crate::leaf!("content.video.source"))
        .then(|| thing.readouts.get("content.video.natural-size").copied())
        .flatten()
}

#[derive(Debug)]
struct Input {
    thing: ThingRef,
    node: NodeId,
    binding: Option<TimeBinding>,
    seek: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct TimeBinding {
    cell: NodeId,
    path: Option<Vec<LocationStep>>,
    // Only an unresolved native location retains its evaluated path steps.
    unresolved: Vec<Step>,
}

impl TimeBinding {
    fn heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        self.path.as_ref().map_or(0, |path| {
            path.capacity() * size_of::<LocationStep>()
                + path
                    .iter()
                    .map(|step| match step {
                        LocationStep::Field(name) => count.text(name, seen),
                        LocationStep::Index(_) => 0,
                    })
                    .sum::<usize>()
        }) + self.unresolved.capacity() * size_of::<Step>()
            + self
                .unresolved
                .iter()
                .map(|step| match step {
                    Step::Field(name) => count.text(name, seen),
                    Step::Index(value) => value.bytes(seen, count),
                    Step::Select { field, value } | Step::Tree { field, value } => {
                        count.text(field, seen) + value.bytes(seen, count)
                    }
                })
                .sum::<usize>()
    }
}

#[derive(Debug)]
enum Undo {
    Entry(Key, Option<Entry>),
    Binding(Key, Option<TimeBinding>),
    Detached(Key, Option<TimeBinding>, bool),
    Seek(Key, bool),
}

#[derive(Debug, Clone)]
struct Entry {
    id: u64,
    source: Value,
    last: Value,
    settings: MediaSettings,
    blocked: bool,
    // Undo copies desired controls, but observes the same physical decoder.
    facts: Rc<Cell<Facts>>,
}

#[derive(Debug, Clone, Copy)]
struct Facts {
    status: &'static str,
    duration: Option<f64>,
    natural: Option<[u32; 2]>,
    time: Option<f64>,
    failed: bool,
    // The exact successful shell-to-lvalue write, not a future authored seek.
    echo: Option<(NodeId, u64)>,
}

impl Entry {
    fn status(&self) -> &'static str {
        let status = self.facts.get().status;
        if self.blocked && matches!(status, "ready" | "playing") { "blocked" } else { status }
    }

    fn awaiting_activation(&self) -> bool {
        self.blocked || self.facts.get().status == "blocked"
    }
}

#[derive(Debug, Default)]
pub(crate) struct Media {
    ids: Option<FrameIds>,
    inputs: BTreeMap<Key, Input>,
    entries: BTreeMap<Key, Entry>,
    requests: BTreeMap<u64, Key>,
    bindings: BTreeMap<NodeId, BTreeSet<Key>>,
    dirty: BTreeSet<Key>,
    blocked: BTreeSet<Key>,
    undo: Vec<Undo>,
    revision: u64,
}

impl Media {
    pub(crate) fn bind_ids(&mut self, ids: &FrameIds) {
        assert!(self.entries.is_empty() || self.ids.as_ref().is_some_and(|old| old.same(ids)));
        self.ids = Some(ids.clone());
    }

    pub(crate) fn heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        let value_bytes = |entry: &Entry, seen: &mut WordSet<usize>| {
            entry.source.bytes(seen, count)
                + entry.last.bytes(seen, count)
                + count
                    .shared(
                        Rc::as_ptr(&entry.facts) as usize,
                        Rc::strong_count(&entry.facts),
                        2 * size_of::<usize>() + size_of::<Cell<Facts>>(),
                        seen,
                    )
                    .unwrap_or(0)
        };
        size_of::<Self>()
            + count.map(self.inputs.len(), size_of::<Key>(), size_of::<Input>())
            + count.map(self.entries.len(), size_of::<Key>(), size_of::<Entry>())
            + count.map(self.requests.len(), size_of::<u64>(), size_of::<Key>())
            + count.set(self.dirty.len(), size_of::<Key>())
            + count.set(self.blocked.len(), size_of::<Key>())
            + count.map(self.bindings.len(), size_of::<NodeId>(), size_of::<BTreeSet<Key>>())
            + self.bindings.values().map(|keys| count.set(keys.len(), size_of::<Key>())).sum::<usize>()
            + self
                .inputs
                .values()
                .filter_map(|input| input.binding.as_ref())
                .map(|binding| binding.heap_bytes(count, seen))
                .sum::<usize>()
            + self.undo.capacity() * size_of::<Undo>()
            + self.entries.values().map(|entry| value_bytes(entry, seen)).sum::<usize>()
            + self
                .undo
                .iter()
                .map(|undo| match undo {
                    Undo::Entry(_, Some(entry)) => value_bytes(entry, seen),
                    Undo::Binding(_, Some(binding)) | Undo::Detached(_, Some(binding), _) => {
                        binding.heap_bytes(count, seen)
                    }
                    _ => 0,
                })
                .sum::<usize>()
            + self.ids.as_ref().map_or(0, |ids| ids.shared_heap_bytes(count, seen))
    }

    fn remember(&mut self, key: Key) {
        self.undo.push(Undo::Entry(key, self.entries.get(&key).cloned()));
    }

    fn set_binding(&mut self, key: Key, next: Option<TimeBinding>, remember: bool) {
        let Some(input) = self.inputs.get_mut(&key) else { return };
        if input.binding == next {
            return;
        }
        let old = input.binding.clone();
        if remember {
            self.undo.push(Undo::Binding(key, old.clone()));
        }
        if let Some(old) = old
            && let Some(keys) = self.bindings.get_mut(&old.cell)
        {
            keys.remove(&key);
            if keys.is_empty() {
                self.bindings.remove(&old.cell);
            }
        }
        if let Some(next) = &next {
            self.bindings.entry(next.cell).or_default().insert(key);
        }
        input.binding = next;
    }

    fn set_seek(&mut self, key: Key, next: bool) {
        let Some(input) = self.inputs.get_mut(&key) else { return };
        if input.seek != next {
            self.undo.push(Undo::Seek(key, input.seek));
            input.seek = next;
        }
    }

    fn remove(&mut self, key: Key) -> Option<Entry> {
        self.blocked.remove(&key);
        let entry = self.entries.remove(&key)?;
        self.requests.remove(&entry.id);
        Some(entry)
    }
}

struct Paths {
    kind: MediaKind,
    leaves: [Leaf; 7],
    status: &'static str,
    duration: &'static str,
    natural: Option<&'static str>,
}

fn paths(source: Leaf) -> Paths {
    if source == crate::leaf!("content.video.source") {
        Paths {
            kind: MediaKind::Video,
            leaves: [
                source,
                crate::leaf!("content.video.playing"),
                crate::leaf!("content.video.time"),
                crate::leaf!("content.video.loop"),
                crate::leaf!("content.video.muted"),
                crate::leaf!("content.video.volume"),
                crate::leaf!("content.video.rate"),
            ],
            status: "content.video.status",
            duration: "content.video.duration",
            natural: Some("content.video.natural-size"),
        }
    } else {
        Paths {
            kind: MediaKind::Audio,
            leaves: [
                source,
                crate::leaf!("content.audio.playing"),
                crate::leaf!("content.audio.time"),
                crate::leaf!("content.audio.loop"),
                crate::leaf!("content.audio.muted"),
                crate::leaf!("content.audio.volume"),
                crate::leaf!("content.audio.rate"),
            ],
            status: "content.audio.status",
            duration: "content.audio.duration",
            natural: None,
        }
    }
}

pub(crate) fn source_leaves() -> [Leaf; 2] {
    [crate::leaf!("content.video.source"), crate::leaf!("content.audio.source")]
}

pub(crate) fn uses(program: &crate::compile::Program) -> bool {
    program.defs.iter().any(|def| source_leaves().iter().any(|&leaf| def.leaves.slot(leaf).is_some()))
}

pub(crate) fn input(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, source: Leaf) -> EvalResult<Value> {
    let leaves = paths(source).leaves;
    let mut values = Vec::with_capacity(7);
    for (index, leaf) in leaves.into_iter().enumerate() {
        let value = if index == 2 {
            super::props::assigned(cx, g, thing, leaf, true).unwrap_or(Value::None)
        } else {
            super::props::leaf(cx, g, thing, leaf)?
        };
        values.push(value);
    }
    let binding = time_binding(cx, g, thing, leaves[2])?;
    if let Some(serial) = cx.w.thing(thing).map(|thing| thing.mount_seq) {
        let remember = cx.w.txn.is_some() || !cx.w.marks.is_empty();
        if let Some(media) = cx.w.media.as_mut() {
            media.set_binding((serial, source), binding, remember);
        }
    }
    Ok(Value::list(values))
}

fn time_binding(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Option<TimeBinding>> {
    let Some((layer, value)) = super::props::winning_line(cx, g, thing, leaf) else { return Ok(None) };
    let Ok(target) = super::actions::binding_target(cx, g, super::world::Site::Thing(thing, layer), &value)
    else {
        return Ok(None);
    };
    let root = cx.read(g, target.cell)?;
    let path = select::location(&root, &target.steps, &mut |cost| cx.w.step(cost))?;
    let unresolved = if path.is_none() { target.steps } else { Vec::new() };
    Ok(Some(TimeBinding { cell: target.cell, path, unresolved }))
}

/// An actual authored write reaches only media bound to this native cell.
/// Built-in shell synchronization never enters this route.
pub(crate) fn authored_write(
    cx: &mut Cx<'_>,
    g: &mut G,
    target: &super::actions::Target,
    before: &Value,
    after: &Value,
) -> EvalResult<Vec<Key>> {
    let keys =
        cx.w.media
            .as_ref()
            .and_then(|media| media.bindings.get(&target.cell))
            .map(|keys| keys.iter().copied().collect::<Vec<_>>())
            .unwrap_or_default();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let mut observed = Vec::new();
    let mut written = select::location(before, &target.steps, &mut |cost| cx.w.step(cost))?;
    if written.is_none() {
        written = select::location(after, &target.steps, &mut |cost| cx.w.step(cost))?;
    }
    let Some(written) = written else { return Ok(observed) };
    for key in keys {
        let Some(node) = cx.w.media.as_ref().and_then(|media| media.inputs.get(&key)).map(|input| input.node)
        else {
            continue;
        };
        // Refresh only an actual dependent's cached binding. Dynamic index and
        // forwarded bind paths use the ordinary checker/VM owner here.
        if cx.read(g, node).is_err() {
            continue;
        }
        let Some(binding) =
            cx.w.media
                .as_ref()
                .and_then(|media| media.inputs.get(&key))
                .and_then(|input| input.binding.clone())
                .filter(|binding| binding.cell == target.cell)
        else {
            continue;
        };
        let path = match binding.path {
            Some(path) => Some(path),
            None => select::location(after, &binding.unresolved, &mut |cost| cx.w.step(cost))?,
        };
        if let Some(path) = path
            && (path.starts_with(&written) || written.starts_with(&path))
        {
            observed.push(key);
        }
    }
    Ok(observed)
}

/// Only a successful state/source write creates a seek intent. In particular,
/// a rejected source rewrite cannot leave an intent outside a handler value.
pub(crate) fn accept_write(cx: &mut Cx<'_>, observed: Vec<Key>) {
    if let Some(media) = cx.w.media.as_mut() {
        for key in observed {
            media.set_seek(key, true);
            media.dirty.insert(key);
        }
    }
}

pub(crate) fn prepare(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    if cx.w.canvas.is_some() {
        return;
    }
    let Some((serial, def)) = cx.w.thing(thing).map(|t| (t.mount_seq, t.def)) else { return };
    for source in source_leaves() {
        if cx.w.program.def(def).is_none_or(|def| def.leaves.slot(source).is_none()) {
            continue;
        }
        let key = (serial, source);
        if cx.w.media.as_ref().is_none_or(|media| media.ids.is_none()) {
            let ids = FrameIds::default();
            cx.w.media.get_or_insert_with(Default::default).bind_ids(&ids);
            cx.w.requests.share_frame_ids(&ids);
        }
        if cx.w.media.as_ref().is_none_or(|media| !media.inputs.contains_key(&key)) {
            let node = cx.derived(g, NodeKind::MediaInput { thing, source });
            g.set_eager(node, true);
            cx.w.media
                .get_or_insert_with(Default::default)
                .inputs
                .insert(key, Input { thing, node, binding: None, seek: false });
        }
        refresh(cx, g, key);
    }
}

pub(crate) fn changed(cx: &mut Cx<'_>, thing: ThingRef, source: Leaf) {
    if let Some(serial) = cx.w.thing(thing).map(|t| t.mount_seq)
        && let Some(media) = cx.w.media.as_mut()
    {
        media.dirty.insert((serial, source));
    }
}

pub(crate) fn pending(cx: &Cx<'_>) -> bool {
    cx.w.media.as_ref().is_some_and(|media| !media.dirty.is_empty())
}

pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    let dirty = cx.w.media.as_mut().map(|media| std::mem::take(&mut media.dirty)).unwrap_or_default();
    for key in dirty {
        refresh(cx, g, key);
    }
}

fn effect(cx: &mut Cx<'_>, request: Request) {
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.push(Effect::Request(request));
    }
}

fn readouts(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    source: Leaf,
    status: &'static str,
    duration: Option<f64>,
    natural: Option<[u32; 2]>,
) {
    let p = paths(source);
    let duration = duration.map_or(Value::None, Value::Duration);
    let natural = natural.map_or(Value::None, |[width, height]| {
        Value::record(
            [
                ("width".into(), Value::Number(f64::from(width))),
                ("height".into(), Value::Number(f64::from(height))),
            ]
            .into_iter()
            .collect(),
        )
    });
    for (path, value) in
        [(Some(p.status), Value::symbol(status)), (Some(p.duration), duration), (p.natural, natural)]
    {
        if let Some(path) = path
            && let Some(cell) = super::props::readout_cell(cx, g, thing, path)
        {
            super::transaction::write_kept(cx.w, g, cell, value);
        }
    }
}

fn source(cx: &Cx<'_>, value: &Value) -> Option<MediaSource> {
    match value {
        Value::Text(url)
            if crate::binding::image_url(url)
                && cx.w.requests.adapter.as_ref().is_some_and(|a| a.allows_image(url)) =>
        {
            Some(MediaSource::Url(url.to_string()))
        }
        Value::File(file) => {
            if let Some(reference) = file.shell_reference() {
                if !cx.w.requests.owns_file(file) {
                    return None;
                }
                Some(MediaSource::File(desen_frame::File {
                    reference,
                    name: file.name().into(),
                    mime_type: file.mime_type().into(),
                    size: file.size(),
                    bytes: None,
                }))
            } else {
                file.bytes().map(|bytes| MediaSource::Content {
                    name: file.name().into(),
                    mime_type: file.mime_type().into(),
                    bytes: bytes.to_vec(),
                })
            }
        }
        _ => None,
    }
}

fn controls(snapshot: &Value) -> Option<MediaSettings> {
    let Value::List(values) = snapshot else { return None };
    if values.len() != 7 {
        return None;
    }
    let boolean = |index| match values.get(index)? {
        Value::Boolean(value) => Some(*value),
        _ => None,
    };
    let number = |index| match values.get(index)? {
        Value::Number(value) => Some(*value),
        _ => None,
    };
    let time = match values.get(2)? {
        Value::None => None,
        Value::Duration(time) => Some(*time),
        _ => return None,
    };
    let settings = MediaSettings {
        playing: boolean(1)?,
        time,
        looping: boolean(3)?,
        muted: boolean(4)?,
        volume: number(5)?,
        rate: number(6)?,
    };
    settings.valid().then_some(settings)
}

fn refresh(cx: &mut Cx<'_>, g: &mut G, key: Key) {
    let Some((thing, node)) = cx.w.media.as_ref().and_then(|m| m.inputs.get(&key)).map(|i| (i.thing, i.node))
    else {
        return;
    };
    if !cx.w.is_mounted(thing) {
        return;
    }
    let snapshot = cx.read(g, node).unwrap_or(Value::None);
    let explicit_seek = {
        let Some(media) = cx.w.media.as_mut() else { return };
        let Some(input) = media.inputs.get(&key) else { return };
        let explicit_seek = input.seek;
        media.set_seek(key, false);
        explicit_seek
    };
    let Some(settings) = controls(&snapshot) else {
        retire(cx, key);
        readouts(cx, g, thing, key.1, "error", None, None);
        return;
    };
    let Value::List(fields) = &snapshot else { return };
    let value = fields[0].clone();
    if value.is_none() {
        retire(cx, key);
        readouts(cx, g, thing, key.1, "empty", None, None);
        return;
    }
    let valid = match &value {
        Value::Text(url) => {
            crate::binding::image_url(url)
                && cx.w.requests.adapter.as_ref().is_some_and(|a| a.allows_image(url))
        }
        Value::File(file) => {
            if file.shell_reference().is_some() {
                cx.w.requests.owns_file(file)
            } else {
                file.bytes().is_some()
            }
        }
        _ => false,
    };
    if !valid {
        retire(cx, key);
        readouts(cx, g, thing, key.1, "error", None, None);
        return;
    }
    let old = cx.w.media.as_ref().and_then(|m| m.entries.get(&key)).cloned();
    if let Some(entry) = old.as_ref().filter(|entry| !explicit_seek && entry.last.same(&snapshot)) {
        // Rollback may restore desired controls after newer decoder facts.
        let facts = entry.facts.get();
        readouts(cx, g, thing, key.1, entry.status(), facts.duration, facts.natural);
        return;
    }
    let (id, open_source) = match old.as_ref().filter(|entry| entry.source.same(&value)) {
        Some(entry) => (entry.id, None),
        None => {
            let Some(source) = source(cx, &value) else {
                retire(cx, key);
                readouts(cx, g, thing, key.1, "error", None, None);
                return;
            };
            retire(cx, key);
            (cx.w.requests.allocate_id(), Some(source))
        }
    };
    let replace = open_source.is_some();
    let blocked = settings.playing
        && !settings.muted
        && settings.volume > 0.0
        && !super::requests::activation(cx.w)
        && (replace
            || old.as_ref().is_some_and(|entry| {
                !entry.settings.playing
                    || entry.settings.muted
                    || entry.settings.volume == 0.0
                    || entry.awaiting_activation()
            }));
    let mut sent = settings;
    if blocked {
        sent.playing = false;
    }
    if !explicit_seek
        && old.as_ref().is_some_and(|entry| {
            let facts = entry.facts.get();
            let echo = facts.time == settings.time
                && facts.echo.is_some_and(|(cell, _)| {
                    cx.w.media
                        .as_ref()
                        .and_then(|media| media.inputs.get(&key))
                        .and_then(|input| input.binding.as_ref())
                        .is_some_and(|binding| binding.cell == cell)
                });
            // New source means a new playback position. A previous decoder's
            // synchronization is not a new authored seek into that source.
            echo || (!replace && entry.settings.time == settings.time)
        })
    {
        sent.time = None;
    }
    let mut entry = old.filter(|_| !replace).unwrap_or_else(|| Entry {
        id,
        source: value.clone(),
        last: Value::None,
        settings,
        blocked,
        facts: Rc::new(Cell::new(Facts {
            status: "loading",
            duration: None,
            natural: None,
            time: None,
            failed: false,
            echo: None,
        })),
    });
    entry.last = snapshot;
    entry.settings = settings;
    entry.blocked = blocked;
    let Some(media) = cx.w.media.as_mut() else { return };
    media.remember(key);
    media.requests.insert(id, key);
    if blocked {
        media.blocked.insert(key);
    } else {
        media.blocked.remove(&key);
    }
    media.entries.insert(key, entry.clone());
    if let Some(source) = open_source {
        effect(
            cx,
            Request::MediaOpen(Box::new(MediaOpen { id, kind: paths(key.1).kind, source, settings: sent })),
        );
    } else {
        effect(cx, Request::MediaUpdate { id, settings: sent });
    }
    let facts = entry.facts.get();
    readouts(cx, g, thing, key.1, entry.status(), facts.duration, facts.natural);
}

fn retire(cx: &mut Cx<'_>, key: Key) {
    if let Some(media) = cx.w.media.as_mut() {
        if !media.entries.contains_key(&key) {
            return;
        }
        if cx.w.txn.is_some() {
            media.remember(key);
        }
        if let Some(entry) = media.remove(key) {
            media.revision = media.revision.wrapping_add(1);
            effect(cx, Request::MediaClose { id: entry.id });
        }
    }
}

pub(crate) fn strip(cx: &mut Cx<'_>, g: &mut G, serial: u64) {
    for source in source_leaves() {
        let remember = cx.w.txn.is_some();
        if let Some(media) = cx.w.media.as_mut() {
            let key = (serial, source);
            if remember && let Some(input) = media.inputs.get(&key) {
                media.undo.push(Undo::Detached(key, input.binding.clone(), input.seek));
            }
            media.set_binding(key, None, false);
        }
        if let Some(input) = cx.w.media.as_mut().and_then(|m| m.inputs.remove(&(serial, source))) {
            cx.remove_node(g, input.node);
        }
        if let Some(media) = cx.w.media.as_mut() {
            media.dirty.remove(&(serial, source));
        }
    }
}

pub(crate) fn finish(cx: &mut Cx<'_>, serial: u64) {
    for source in source_leaves() {
        retire(cx, (serial, source));
    }
}

pub(crate) fn response(cx: &mut Cx<'_>, g: &mut G, reply: &DataReply) -> bool {
    let Some(key) = cx.w.media.as_ref().and_then(|m| m.requests.get(&reply.request)).copied() else {
        return false;
    };
    let Some(thing) = cx.w.media.as_ref().and_then(|m| m.inputs.get(&key)).map(|i| i.thing) else {
        return true;
    };
    let Some(entry) = cx.w.media.as_ref().and_then(|m| m.entries.get(&key)).cloned() else { return true };
    let previous = entry.facts.get();
    if previous.failed {
        return true;
    }
    let mut facts = previous;
    let mut time = None;
    match &reply.part {
        DataPart::Update { value } | DataPart::End { value } => {
            let ReplyValue::Record(fields) = value else { return true };
            let get = |name| fields.iter().find(|(key, _)| key == name).map(|(_, value)| value);
            let Some(ReplyValue::Text(status)) = get("status") else { return true };
            let status = match status.as_str() {
                "loading" => "loading",
                "ready" => "ready",
                "playing" => "playing",
                "ended" => "ended",
                "blocked" => "blocked",
                "error" => "error",
                _ => return true,
            };
            let duration = match get("duration") {
                Some(ReplyValue::None) | None => None,
                Some(ReplyValue::Number(n)) if n.is_finite() && *n >= 0.0 => Some(*n),
                _ => return true,
            };
            let natural = match get("natural-size") {
                Some(ReplyValue::None) | None => None,
                Some(ReplyValue::Record(fields)) => {
                    let dimension = |name| {
                        fields.iter().find(|(key, _)| key == name).and_then(|(_, value)| match value {
                            ReplyValue::Number(n)
                                if n.is_finite()
                                    && *n > 0.0
                                    && *n <= f64::from(u32::MAX)
                                    && n.fract() == 0.0 =>
                            {
                                Some(*n as u32)
                            }
                            _ => None,
                        })
                    };
                    let (Some(width), Some(height)) = (dimension("width"), dimension("height")) else {
                        return true;
                    };
                    Some([width, height])
                }
                _ => return true,
            };
            if let Some(value) = get("time") {
                let ReplyValue::Number(n) = value else { return true };
                if !n.is_finite() || *n < 0.0 {
                    return true;
                }
                time = Some(duration.map_or(*n, |limit| n.min(limit)));
            }
            facts.status = status;
            facts.duration = duration;
            facts.natural = natural;
            facts.failed = status == "error";
        }
        DataPart::Error { .. } | DataPart::Cancelled => {
            facts.status = "error";
            facts.failed = true;
            facts.duration = None;
            facts.natural = None;
        }
    }
    if let Some(time) = time {
        facts.time = Some(time);
        facts.echo = None;
        let leaf = paths(key.1).leaves[2];
        let two_way = super::props::source_kind(cx, g, thing, leaf) == super::BindSource::TwoWay;
        // Uncontrolled/one-way held values use write_kept inside the shared bind writer.
        // A two-way state write remains transactional under L07 section4.2.
        let written = super::props::synchronize_write(cx, g, thing, leaf, Value::Duration(time));
        if two_way
            && written.is_ok()
            && let Some((layer, line)) = super::props::winning_line(cx, g, thing, leaf)
            && let Some(cell) =
                super::actions::history_target(cx, g, super::world::Site::Thing(thing, layer), &line)
            && let Some(version) = g.version(cell)
        {
            facts.echo = Some((cell, version));
        }
    }
    // Shared only by desired snapshots of this same request generation. A
    // rollback may restore those snapshots, never the physical decoder fact.
    entry.facts.set(facts);
    let Some(media) = cx.w.media.as_mut() else { return true };
    if previous.natural != facts.natural || previous.status != facts.status {
        media.revision = media.revision.wrapping_add(1);
    }
    if entry.awaiting_activation() {
        media.blocked.insert(key);
    } else {
        media.blocked.remove(&key);
    }
    readouts(cx, g, thing, key.1, entry.status(), facts.duration, facts.natural);
    true
}

pub(crate) fn activation(cx: &mut Cx<'_>) {
    if !super::requests::activation(cx.w) {
        return;
    }
    let keys = cx.w.media.as_ref().map(|m| m.blocked.iter().copied().collect::<Vec<_>>()).unwrap_or_default();
    for key in keys {
        let Some(mut entry) = cx.w.media.as_ref().and_then(|m| m.entries.get(&key)).cloned() else {
            continue;
        };
        if !entry.settings.playing || entry.facts.get().failed {
            continue;
        }
        let mut settings = entry.settings;
        settings.time = None;
        let Some(media) = cx.w.media.as_mut() else { return };
        entry.blocked = false;
        media.blocked.remove(&key);
        media.entries.insert(key, entry.clone());
        effect(cx, Request::MediaUpdate { id: entry.id, settings });
    }
}

pub(crate) fn checkpoint(cx: &Cx<'_>) -> usize {
    cx.w.media.as_ref().map_or(0, |m| m.undo.len())
}
pub(crate) fn commit(cx: &mut Cx<'_>) {
    if let Some(media) = cx.w.media.as_mut() {
        media.undo.clear();
    }
}
pub(crate) fn rollback(cx: &mut Cx<'_>, checkpoint: usize) {
    let Some(media) = cx.w.media.as_mut() else { return };
    let changed = media.undo.len() > checkpoint;
    while media.undo.len() > checkpoint {
        let Some(undo) = media.undo.pop() else { break };
        let key = match undo {
            Undo::Entry(key, old) => {
                media.remove(key);
                if let Some(entry) = old {
                    media.requests.insert(entry.id, key);
                    if entry.awaiting_activation() {
                        media.blocked.insert(key);
                    }
                    media.entries.insert(key, entry);
                }
                key
            }
            Undo::Binding(key, binding) => {
                media.set_binding(key, binding, false);
                key
            }
            Undo::Detached(key, binding, seek) => {
                media.set_binding(key, binding, false);
                if let Some(input) = media.inputs.get_mut(&key) {
                    input.seek = seek;
                }
                key
            }
            Undo::Seek(key, seek) => {
                if let Some(input) = media.inputs.get_mut(&key) {
                    input.seek = seek;
                }
                key
            }
        };
        if media.inputs.contains_key(&key) {
            media.dirty.insert(key);
        }
    }
    if changed {
        media.revision = media.revision.wrapping_add(1);
    }
}

impl Media {
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn has_video(&self, owner: u64) -> bool {
        self.inputs.contains_key(&(owner, crate::leaf!("content.video.source")))
    }
    pub(crate) fn video(&self, owner: u64) -> Option<(u64, u32, u32)> {
        let entry = self.entries.get(&(owner, crate::leaf!("content.video.source")))?;
        let facts = entry.facts.get();
        let [width, height] = facts.natural?;
        (!facts.failed).then_some((entry.id, width, height))
    }
}

impl Media {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleValue {
        use super::oracle::{OracleValue, boolean, optional, real, record, sequence, text, uint};
        fn key(&(mount, leaf): &Key) -> OracleValue {
            record([("mount", uint(mount)), ("leaf", text(leaf.path()))])
        }
        fn binding<'a>(b: &'a TimeBinding, o: &super::oracle::Observer<'a>) -> OracleValue {
            record([
                ("cell", o.cell_address(b.cell)),
                (
                    "path",
                    optional(b.path.as_ref(), |path| {
                        sequence(path.iter().map(|s| match s {
                            LocationStep::Field(f) => record([("field", text(f))]),
                            LocationStep::Index(i) => record([("index", uint(*i as u64))]),
                        }))
                    }),
                ),
                (
                    "unresolved",
                    sequence(b.unresolved.iter().map(|s| match s {
                        Step::Field(f) => record([("field", text(f))]),
                        Step::Index(v) => record([("index", o.value(v))]),
                        Step::Select { field, value } => {
                            record([("select", text(field)), ("value", o.value(value))])
                        }
                        Step::Tree { field, value } => {
                            record([("tree", text(field)), ("value", o.value(value))])
                        }
                    })),
                ),
            ])
        }
        fn entry<'a>(
            e: &'a Entry,
            o: &super::oracle::Observer<'a>,
            aliases: &std::cell::RefCell<Vec<&'a Rc<Cell<Facts>>>>,
        ) -> OracleValue {
            let mut seen = aliases.borrow_mut();
            let alias = seen.iter().position(|held| Rc::ptr_eq(held, &e.facts)).unwrap_or_else(|| {
                let n = seen.len();
                seen.push(&e.facts);
                n
            });
            drop(seen);
            let f = e.facts.get();
            let s = &e.settings;
            record([
                ("id", uint(e.id)),
                ("physical_alias", uint(alias as u64)),
                ("source", o.value(&e.source)),
                ("last", o.value(&e.last)),
                ("blocked", boolean(e.blocked)),
                (
                    "settings",
                    record([
                        ("playing", boolean(s.playing)),
                        ("time", optional(s.time, real)),
                        ("looping", boolean(s.looping)),
                        ("muted", boolean(s.muted)),
                        ("volume", real(s.volume)),
                        ("rate", real(s.rate)),
                    ]),
                ),
                (
                    "physical",
                    record([
                        ("status", text(f.status)),
                        ("duration", optional(f.duration, real)),
                        ("natural", optional(f.natural, |v| sequence(v.map(|n| uint(n as u64))))),
                        ("time", optional(f.time, real)),
                        ("failed", boolean(f.failed)),
                        (
                            "echo",
                            optional(f.echo, |(cell, bits)| {
                                record([
                                    ("cell", o.cell_address(cell)),
                                    ("written_time", OracleValue::Number(bits)),
                                ])
                            }),
                        ),
                    ]),
                ),
            ])
        }
        let aliases = std::cell::RefCell::new(Vec::new());
        record([
            ("frame_cursor", optional(self.ids.as_ref(), |ids| uint(ids.oracle_cursor()))),
            (
                "inputs",
                sequence(self.inputs.iter().map(|(k, v)| {
                    record([
                        ("key", key(k)),
                        ("thing", o.thing_semantic(v.thing)),
                        ("binding", optional(v.binding.as_ref(), |b| binding(b, o))),
                        ("seek", boolean(v.seek)),
                    ])
                })),
            ),
            (
                "entries",
                sequence(
                    self.entries
                        .iter()
                        .map(|(k, v)| record([("key", key(k)), ("entry", entry(v, o, &aliases))])),
                ),
            ),
            (
                "requests",
                sequence(self.requests.iter().map(|(&id, k)| record([("id", uint(id)), ("key", key(k))]))),
            ),
            (
                "bindings",
                super::oracle::sorted(self.bindings.iter().map(|(&cell, keys)| {
                    record([("cell", o.cell_address(cell)), ("owners", sequence(keys.iter().map(key)))])
                })),
            ),
            ("dirty", sequence(self.dirty.iter().map(key))),
            ("blocked", sequence(self.blocked.iter().map(key))),
            (
                "undo",
                sequence(self.undo.iter().map(|u| match u {
                    Undo::Entry(k, e) => record([
                        ("kind", text("entry")),
                        ("key", key(k)),
                        ("before", optional(e.as_ref(), |e| entry(e, o, &aliases))),
                    ]),
                    Undo::Binding(k, b) => record([
                        ("kind", text("binding")),
                        ("key", key(k)),
                        ("before", optional(b.as_ref(), |b| binding(b, o))),
                    ]),
                    Undo::Detached(k, b, s) => record([
                        ("kind", text("detached")),
                        ("key", key(k)),
                        ("before", optional(b.as_ref(), |b| binding(b, o))),
                        ("seek", boolean(*s)),
                    ]),
                    Undo::Seek(k, s) => {
                        record([("kind", text("seek")), ("key", key(k)), ("before", boolean(*s))])
                    }
                })),
            ),
        ])
    }
}

#[cfg(test)]
mod oracle_physical_owner_tests {
    use super::*;
    use crate::runtime::tests::{Harness, package};
    #[test]
    fn oracle_media_physical_decoder_facts_are_observed_without_retaining_handles() {
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", "thing s\n")]));
        let key = (1, crate::leaf!("content.audio.source"));
        let mut media = Media::default();
        media.entries.insert(
            key,
            Entry {
                id: 17,
                source: Value::Text("https://media.example.test/clip.mp3".into()),
                last: Value::None,
                settings: MediaSettings {
                    playing: false,
                    time: None,
                    looping: false,
                    muted: false,
                    volume: 1.0,
                    rate: 1.0,
                },
                blocked: false,
                facts: Rc::new(Cell::new(Facts {
                    status: "ready",
                    duration: Some(1000.0),
                    natural: None,
                    time: Some(0.0),
                    failed: false,
                    echo: None,
                })),
            },
        );
        media.requests.insert(17, key);
        h.rt.w.media = Some(Box::new(media));
        let before = h.rt.oracle_observation();
        let entry = &h.rt.w.media.as_ref().unwrap().entries[&key];
        let retained = Rc::strong_count(&entry.facts);
        let mut fact = entry.facts.get();
        fact.time = Some(250.0);
        entry.facts.set(fact);
        let after = h.rt.oracle_observation();
        assert_ne!(
            before, after,
            "next physical media write/seek echo depends on the actual decoder fact even when authored values match"
        );
        assert_eq!(after, h.rt.oracle_observation(), "observing the actual owner does not consume it");
        assert_eq!(
            retained,
            Rc::strong_count(&h.rt.w.media.as_ref().unwrap().entries[&key].facts),
            "the oracle does not clone a physical owner"
        );
        assert_eq!(h.rt.w.media.as_ref().unwrap().entries[&key].facts.get().time, Some(250.0));
    }
}
