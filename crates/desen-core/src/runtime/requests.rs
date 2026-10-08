//! System request handles, shell effects and terminal deliveries (06 §2.6,
//! §3.6; 07 §3–§4; 09 §4.7).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use desen_frame::Request;
use desen_frame::message::{DataErrorKind, DataPart, DataReply, ReplyValue};

use super::dispatch;
use super::scope::{Cx, Scope};
use super::world::{Effect, G, LayerKind, Payload, Site, TaskKind, World};
use crate::compile::HandlerKind;
use crate::eval::{Env, EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::syntax::node::NameOrHole;
use crate::types::Type;
use crate::value::{FileRef, HandleRef, Record, Value, WeakFileRef};

const OPEN_HANDLES: usize = 64;
const RESPONSE_SIZE: usize = 16_777_216;

#[derive(Debug)]
struct Handle {
    reference: HandleRef,
    cell: NodeId,
    sent: bool,
    references: u64,
    cells: u64,
}

#[derive(Debug)]
pub(crate) struct Delivery {
    handle: HandleRef,
    fields: Option<Value>,
    kind: TaskKind,
    time: f64,
}

#[derive(Debug, Default)]
pub(crate) struct Requests {
    next_id: u64,
    handles: BTreeMap<u64, Handle>,
    files: BTreeMap<u64, WeakFileRef>,
    active: BTreeSet<u64>,
    cancelled: Vec<u64>,
    dirty_results: BTreeSet<u64>,
    released: Rc<RefCell<BTreeSet<u64>>>,
    released_files: Rc<RefCell<BTreeSet<u64>>>,
    pub follow_ups: VecDeque<Delivery>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Checkpoint {
    next_id: u64,
    follow_ups: usize,
    cancelled: usize,
}

impl Requests {
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            next_id: self.next_id,
            follow_ups: self.follow_ups.len(),
            cancelled: self.cancelled.len(),
        }
    }

    pub fn rollback(&mut self, g: &mut G, checkpoint: Checkpoint) {
        for (id, handle) in self.handles.split_off(&checkpoint.next_id.saturating_add(1)) {
            self.active.remove(&id);
            g.remove(handle.cell);
        }
        while self.cancelled.len() > checkpoint.cancelled {
            let Some(id) = self.cancelled.pop() else { break };
            if self.handles.contains_key(&id) {
                self.active.insert(id);
            }
        }
        self.follow_ups.truncate(checkpoint.follow_ups);
    }
}

pub(crate) fn supported(target: &NameOrHole) -> bool {
    matches!(target, NameOrHole::Name(name) if matches!(&**name, "system.file.open" | "system.directory.open"))
}

fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect())
}

fn fields(id: u64, status: &str, result: Value, error: Value) -> Value {
    record(&[
        ("id", Value::text(&format!("h{id}"))),
        ("status", Value::symbol(status)),
        ("progress", Value::None),
        ("result", result),
        ("last", Value::None),
        ("error", error),
    ])
}

fn failed(id: u64, kind: &str, message: &str) -> Value {
    fields(
        id,
        "error",
        Value::None,
        record(&[("kind", Value::symbol(kind)), ("message", Value::text(message))]),
    )
}

fn terminal(value: &Value) -> bool {
    matches!(value, Value::Record(r) if matches!(r.get("status"), Some(Value::Symbol(s)) if matches!(&**s, "success" | "error" | "cancelled")))
}

pub(crate) fn field(cx: &mut Cx<'_>, g: &mut G, reference: &HandleRef, name: &str) -> EvalResult<Value> {
    let handle =
        cx.w.requests
            .handles
            .get(&reference.id())
            .filter(|h| h.reference == *reference)
            .ok_or_else(|| EvalError::new("R7006", "The handle does not belong to this runtime."))?;
    let cell = handle.cell;
    let Value::Record(fields) = cx.read(g, cell)? else { return Ok(Value::None) };
    Ok(fields.get(name).cloned().unwrap_or(Value::None))
}

fn activation(w: &World) -> bool {
    matches!(
        w.task.as_ref().map(|t| t.kind),
        Some(TaskKind::Input { activation: true } | TaskKind::FollowUp { activation: true })
    )
}

fn follow_up(w: &mut World, handle: HandleRef, fields: Option<Value>) {
    let time = w.task.as_ref().map_or(w.last_time, |t| t.time);
    let kind = TaskKind::FollowUp { activation: activation(w) };
    w.requests.follow_ups.push_back(Delivery { handle, fields, kind, time });
}

/// The arguments have already been evaluated left to right by the action.
pub(crate) fn invoke(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    target: &NameOrHole,
    args: Record,
) -> EvalResult<Value> {
    if !supported(target) {
        return Err(EvalError::not_implemented("The action `invoke`"));
    }
    let NameOrHole::Name(target) = target else {
        return Err(EvalError::not_implemented("The action `invoke`"));
    };
    let (result_type, request) = if &**target == "system.file.open" {
        let multiple = match args.get("multiple") {
            None => false,
            Some(Value::Boolean(value)) => *value,
            _ => return Err(EvalError::new("R7006", "`multiple` must be a boolean.")),
        };
        let accept = match args.get("accept") {
            None => Vec::new(),
            Some(Value::List(items)) => items
                .iter()
                .map(|value| match value {
                    Value::Text(text) => Ok(text.to_string()),
                    _ => Err(EvalError::new("R7006", "`accept` must contain text.")),
                })
                .collect::<EvalResult<Vec<_>>>()?,
            _ => return Err(EvalError::new("R7006", "`accept` must be a list.")),
        };
        (Type::List(Box::new(Type::File)), Request::FileOpen { id: 0, multiple, accept })
    } else {
        (Type::Map(Box::new(Type::File)), Request::DirectoryOpen { id: 0 })
    };
    let open = cx.w.requests.active.len();
    cx.w.requests.next_id += 1;
    let id = cx.w.requests.next_id;
    let reference = HandleRef::new(id, result_type, cx.w.requests.released.clone());
    let cell = g.cell(fields(id, "pending", Value::None, Value::None));
    cx.w.requests
        .handles
        .insert(id, Handle { reference: reference.clone(), cell, sent: false, references: 0, cells: 0 });
    cx.w.requests.active.insert(id);
    if open >= OPEN_HANDLES {
        cx.w.report(
            "R7208",
            "There are already 64 open request handles.".to_string(),
            Some(cx.w.site_origin(site)),
        );
        follow_up(cx.w, reference.clone(), Some(failed(id, "network", "The open handle limit was reached.")));
    } else if !activation(cx.w) {
        cx.w.report(
            "R7102",
            "The request requires a gesture chain.".to_string(),
            Some(cx.w.site_origin(site)),
        );
        follow_up(
            cx.w,
            reference.clone(),
            Some(failed(id, "denied", "The request requires a gesture chain.")),
        );
    } else if let Some(task) = cx.w.task.as_mut() {
        let request = match request {
            Request::FileOpen { multiple, accept, .. } => Request::FileOpen { id, multiple, accept },
            _ => Request::DirectoryOpen { id },
        };
        task.effects.push(Effect::Request(request));
    }
    Ok(Value::Handle(reference))
}

pub(crate) fn cancel(cx: &mut Cx<'_>, g: &mut G, value: Value) -> EvalResult<()> {
    let reference = match value {
        Value::None => return Ok(()),
        Value::Handle(reference) => reference,
        _ => return Err(EvalError::new("R7006", "`cancel` needs a handle.")),
    };
    let Some(handle) = cx.w.requests.handles.get(&reference.id()).filter(|h| h.reference == reference) else {
        return Ok(());
    };
    let cell = handle.cell;
    if terminal(&cx.read(g, cell)?) {
        return Ok(());
    }
    g.write(cell, fields(reference.id(), "cancelled", Value::None, Value::None));
    cx.w.requests.active.remove(&reference.id());
    cx.w.requests.cancelled.push(reference.id());
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.push(Effect::Request(Request::RequestCancel { id: reference.id() }));
    }
    follow_up(cx.w, reference, None);
    Ok(())
}

/// Marks requests in this commit as sent; invoke + cancel in one
/// transaction removes both shell effects (06 §2.6).
pub(crate) fn commit(cx: &mut Cx<'_>, g: &mut G, start: usize) {
    let Some(mut task) = cx.w.task.take() else { return };
    let mut committed = task.effects.drain(start..).collect::<Vec<_>>();
    committed.retain(|effect| match effect {
        Effect::Request(Request::FileOpen { id, .. } | Request::DirectoryOpen { id }) => {
            let Some(handle) = cx.w.requests.handles.get(id) else { return false };
            let cell = handle.cell;
            let send = !cx.read(g, cell).is_ok_and(|value| terminal(&value));
            if send && let Some(handle) = cx.w.requests.handles.get_mut(id) {
                handle.sent = true;
            }
            send
        }
        Effect::Request(Request::RequestCancel { id }) => {
            cx.w.requests.handles.get(id).is_some_and(|h| h.sent)
        }
        _ => true,
    });
    task.effects.extend(committed);
    cx.w.task = Some(task);
    cx.w.requests.cancelled.clear();
}

fn reply_value(
    value: &ReplyValue,
    files: &mut BTreeMap<u64, WeakFileRef>,
    released: &Rc<RefCell<BTreeSet<u64>>>,
    bytes: &mut usize,
    depth: u32,
) -> EvalResult<Value> {
    if depth > 256 {
        return Err(EvalError::new("R7008", "The reply nests too deeply."));
    }
    if matches!(value, ReplyValue::List(items) if items.len() > 1_000_000)
        || matches!(value, ReplyValue::Record(items) if items.len() > 1_000_000)
    {
        return Err(EvalError::new("R7007", "The reply has too many collection entries."));
    }
    *bytes = bytes.saturating_add(match value {
        ReplyValue::Text(text) => text.len(),
        ReplyValue::File(file) => file.bytes.as_ref().map_or(0, Vec::len),
        _ => 0,
    });
    if *bytes > RESPONSE_SIZE {
        return Err(EvalError::new("R7303", "The reply exceeds RESPONSE_SIZE."));
    }
    Ok(match value {
        ReplyValue::None => Value::None,
        ReplyValue::Bool(value) => Value::Boolean(*value),
        ReplyValue::Number(value) => Value::number(*value)
            .ok_or_else(|| EvalError::new("R7303", "The reply contains a non-finite number."))?,
        ReplyValue::Text(value) => Value::text(value),
        ReplyValue::File(file) => {
            let data = file
                .bytes
                .clone()
                .ok_or_else(|| EvalError::new("R7303", "The selected file has no bytes."))?;
            if data.len() as u64 != file.size {
                return Err(EvalError::new("R7303", "The selected file size does not match its bytes."));
            }
            let reference = match files.get(&file.reference).and_then(WeakFileRef::upgrade) {
                Some(reference) => {
                    let same = FileRef::new(&file.name, &file.mime_type, data);
                    if reference.name() != same.name()
                        || reference.mime_type() != same.mime_type()
                        || reference.bytes() != same.bytes()
                    {
                        return Err(EvalError::new("R7303", "The shell changed an existing file reference."));
                    }
                    reference
                }
                None => {
                    FileRef::from_shell(&file.name, &file.mime_type, data, file.reference, released.clone())
                }
            };
            files.insert(file.reference, reference.downgrade());
            Value::File(reference)
        }
        ReplyValue::List(items) => Value::list(
            items
                .iter()
                .map(|v| reply_value(v, files, released, bytes, depth + 1))
                .collect::<EvalResult<_>>()?,
        ),
        ReplyValue::Record(items) => {
            let mut record = Record::new();
            for (key, value) in items {
                let Value::Text(key) = Value::text(key) else {
                    return Err(EvalError::new("R7303", "The map key is not text."));
                };
                *bytes = bytes.saturating_add(key.len());
                if record.get(&key).is_some() {
                    return Err(EvalError::new("R7303", "The reply has duplicate normalized map keys."));
                }
                record.insert(key, reply_value(value, files, released, bytes, depth + 1)?);
            }
            Value::record(record)
        }
    })
}

/// Applies a terminal shell reply in the caller's data task. Late replies
/// and updates are ignored; the two supported pickers have no updates.
pub(crate) fn data(cx: &mut Cx<'_>, g: &mut G, reply: &DataReply) {
    let Some(handle) = cx.w.requests.handles.get(&reply.request) else { return };
    let (reference, cell, sent) = (handle.reference.clone(), handle.cell, handle.sent);
    if !sent || cx.read(g, cell).is_ok_and(|value| terminal(&value)) {
        return;
    }
    let value = match &reply.part {
        DataPart::Update { .. } => return,
        DataPart::End { value } => {
            let converted =
                reply_value(value, &mut cx.w.requests.files, &cx.w.requests.released_files, &mut 0, 0)
                    .and_then(|value| {
                        super::evaluate::convert(value, reference.result_type(), &cx.w.program.types)
                    });
            match converted {
                Ok(value) => fields(reply.request, "success", value, Value::None),
                Err(error) => {
                    cx.w.report(error.code, error.message.clone(), None);
                    failed(
                        reply.request,
                        if error.code == "R7303" { "network" } else { "shape" },
                        &error.message,
                    )
                }
            }
        }
        DataPart::Error { kind, message } => failed(
            reply.request,
            match kind {
                DataErrorKind::Denied => "denied",
                DataErrorKind::Unsupported => "unsupported",
                DataErrorKind::Network => "network",
            },
            message,
        ),
        DataPart::Cancelled => fields(reply.request, "cancelled", Value::None, Value::None),
    };
    let success =
        matches!(&value, Value::Record(fields) if fields.get("status") == Some(&Value::symbol("success")));
    if success {
        g.write(cell, value);
        if let Some(txn) = cx.w.txn.as_mut() {
            txn.data = Some(reply.request);
        }
        if cx.w.requests.active.remove(&reply.request) {
            cx.w.requests.cancelled.push(reply.request);
        }
    } else {
        // Payload-free terminal facts survive a subscriber rollback.
        super::transaction::write_kept(cx.w, g, cell, value);
        cx.w.requests.active.remove(&reply.request);
    }
    cx.w.requests.dirty_results.insert(reply.request);
    deliver(cx, g, &reference);
}

fn deliver(cx: &mut Cx<'_>, g: &mut G, reference: &HandleRef) {
    let Some(handle) = cx.w.requests.handles.get(&reference.id()) else { return };
    let Ok(Value::Record(fields)) = cx.read(g, handle.cell) else { return };
    let payload = Payload::record(record(&[
        ("status", fields.get("status").cloned().unwrap_or(Value::None)),
        ("result", fields.get("result").cloned().unwrap_or(Value::None)),
        ("error", fields.get("error").cloned().unwrap_or(Value::None)),
    ]));
    for thing in cx.w.pre_order() {
        let Some(t) = cx.w.thing(thing) else { continue };
        let layers = [(LayerKind::Template, t.template), (LayerKind::Own, Some(t.def))];
        for (layer, def) in layers {
            let lines =
                def.and_then(|d| cx.w.program.def(d)).map_or_else(Vec::new, |d| d.layer.handlers.clone());
            for line in lines {
                let HandlerKind::Handle { path: "network.response", ref name } = line.kind else { continue };
                let site = Site::Thing(thing, layer);
                let mut scope = Scope { cx, g, site, event: None };
                if scope.var(name).is_ok_and(|value| value == Value::Handle(reference.clone())) {
                    dispatch::run_value(scope.cx, scope.g, site, &line.value, Some(&payload));
                }
            }
        }
    }
    dispatch::drain(cx, g);
}

pub(crate) fn next(w: &mut World) -> Option<Delivery> {
    w.requests.follow_ups.pop_front()
}

pub(crate) fn begin_delivery(cx: &mut Cx<'_>, g: &mut G, delivery: Delivery) {
    super::task::begin(cx, g, delivery.kind, delivery.time);
    let Some(handle) = cx.w.requests.handles.get(&delivery.handle.id()) else { return };
    if let Some(fields) = delivery.fields {
        let cell = handle.cell;
        if terminal(&cx.read(g, cell).unwrap_or(Value::None)) {
            return;
        }
        // These follow-ups carry failures with no payload. Keep the
        // terminal fact even if a subscriber's writes roll back.
        super::transaction::write_kept(cx.w, g, cell, fields);
        cx.w.requests.dirty_results.insert(delivery.handle.id());
        cx.w.requests.active.remove(&delivery.handle.id());
    }
    deliver(cx, g, &delivery.handle);
}

/// Changes in handle payloads and references, examined with the final
/// state of the transaction (07 §16). A handle's payload counts once.
pub(crate) struct LiveChange {
    pub removed: u64,
    pub added: u64,
    counts: Vec<(u64, u64, u64)>,
}

pub(crate) fn live_change(cx: &mut Cx<'_>, g: &mut G, refs: &BTreeMap<u64, i64>) -> LiveChange {
    let ids =
        cx.w.requests.dirty_results.iter().copied().chain(refs.keys().copied()).collect::<BTreeSet<_>>();
    let mut change = LiveChange { removed: 0, added: 0, counts: Vec::new() };
    let program = cx.w.program.clone();
    for id in ids {
        let Some(handle) = cx.w.requests.handles.get(&id) else { continue };
        let references =
            (i128::from(handle.references) + i128::from(refs.get(&id).copied().unwrap_or(0))).max(0) as u64;
        let unchanged = references > 0 && handle.references > 0 && !cx.w.requests.dirty_results.contains(&id);
        let (cell, old, result_type) = (handle.cell, handle.cells, handle.reference.result_type().clone());
        let cells = if references == 0 {
            0
        } else if unchanged {
            old
        } else if let Ok(Value::Record(fields)) = cx.read(g, cell) {
            let result = fields.get("result").unwrap_or(&Value::None);
            let last = fields.get("last").unwrap_or(&Value::None);
            super::transaction::count_value(&program.types, result, &result_type)
                .saturating_add(super::transaction::count_value(&program.types, last, &Type::None))
        } else {
            0
        };
        change.removed = change.removed.saturating_add(old);
        change.added = change.added.saturating_add(cells);
        change.counts.push((id, references, cells));
    }
    change
}

pub(crate) fn commit_live(w: &mut World, change: LiveChange) {
    for (id, references, cells) in change.counts {
        if let Some(handle) = w.requests.handles.get_mut(&id) {
            handle.references = references;
            handle.cells = cells;
            if references == 0 {
                w.requests.released.borrow_mut().insert(id);
            }
        }
    }
    w.requests.dirty_results.clear();
}

/// A result whose transaction exceeded LIVE_CELLS finishes without the
/// rejected payload. Its terminal subscription runs in a follow-up task.
pub(crate) fn reject_result(cx: &mut Cx<'_>, id: u64) {
    let Some(handle) = cx.w.requests.handles.get(&id) else { return };
    let reference = handle.reference.clone();
    follow_up(cx.w, reference, Some(failed(id, "shape", "The result exceeds the live state limit.")));
}

pub(crate) fn collect(cx: &mut Cx<'_>, g: &mut G) {
    let candidates = std::mem::take(&mut *cx.w.requests.released.borrow_mut());
    for id in candidates {
        let Some(handle) = cx.w.requests.handles.get(&id) else { continue };
        let cell = handle.cell;
        if handle.reference.unreferenced() && cx.read(g, cell).is_ok_and(|value| terminal(&value)) {
            cx.w.requests.handles.remove(&id);
            g.remove(cell);
        }
    }
    let files = std::mem::take(&mut *cx.w.requests.released_files.borrow_mut());
    for id in files {
        if cx.w.requests.files.get(&id).is_some_and(|file| file.upgrade().is_none()) {
            cx.w.requests.files.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn terminal_handles_are_reclaimed_when_forgotten_and_kept_when_observed() {
        let source = "thing s\n  interaction.pointer.click: set $h = invoke system.file.open()\n  interaction.pointer.double-click: set $retained = none\n  network.response($h): [if $retained == none then set $retained = $h, set $h = none]\n  content.text.value: \"{$retained.id}:{$retained.status}:{$retained.result[0].name}\"\n  state.local: { $h: handle<list<file>>?, $retained: handle<list<file>>? }\n";
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", source)]));
        let s = h.find("screens/s.dsn#s");
        for id in 1..=128 {
            h.click(s);
            let reply = DataReply {
                request: id,
                part: DataPart::End {
                    value: ReplyValue::List(vec![ReplyValue::File(desen_frame::File {
                        reference: id,
                        name: format!("{id}.dsn"),
                        mime_type: "text/plain".to_string(),
                        size: 1024,
                        bytes: Some(vec![b'a'; 1024]),
                    })]),
                },
            };
            h.rt.data_task(&mut *h.host, 2000.0 + id as f64, &reply);
            assert_eq!(h.rt.w.requests.handles.len(), 1, "only the first, retained handle survives");
            assert!(h.rt.w.requests.active.is_empty());
            assert!(h.rt.w.requests.files.len() <= 2, "weak file entries do not grow with past picks");
        }
        assert_eq!(h.leaf(s, "content.text.value"), Value::text("h1:success:1.dsn"));
        h.fire(s, "interaction.pointer.double-click", Payload::none());
        assert!(h.rt.w.requests.handles.is_empty());
        // The graph released the retained handle and its result this task.
        h.fire(s, "interaction.pointer.double-click", Payload::none());
        assert!(h.rt.w.requests.files.is_empty());
        assert!(h.diagnostics().is_empty());
    }
}

#[cfg(test)]
mod limits {
    use super::*;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn oversized_live_result_rolls_back_delivery_and_finishes_with_shape_error() {
        let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ");
        let many = format!("[{}]", vec!["$t"; 94].join(", "));
        let source = format!(
            "thing s\n  interaction.pointer.click: [{grow}, set $m = {many}, set $h = invoke system.directory.open()]\n  network.response($h): [set $seen = event.status, set $error = event.error.kind ?? \"\", increment $responses]\n  state.local: {{ $t = \"x\", $m: list<text> = [], $h: handle<map<file>>?, $seen: symbol = pending, $error: symbol | text = \"\", $responses = 0 }}\n"
        );
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", &source)]));
        let s = h.find("screens/s.dsn#s");
        h.click(s);
        let before = h.rt.w.live.total;
        assert!(before < super::super::transaction::LIVE_CELLS);
        let value = ReplyValue::Record(vec![(
            "x".repeat(400_000),
            ReplyValue::File(desen_frame::File {
                reference: 1,
                name: "empty.dsn".to_string(),
                mime_type: "text/plain".to_string(),
                size: 0,
                bytes: Some(Vec::new()),
            }),
        )]);
        h.rt.data_task(&mut *h.host, 2000.0, &DataReply { request: 1, part: DataPart::End { value } });
        assert_eq!(h.rt.w.live.total, before);
        assert_eq!(h.state(s, "seen"), Value::symbol("error"));
        assert_eq!(h.state(s, "error"), Value::symbol("shape"));
        assert_eq!(
            h.state(s, "responses"),
            Value::Number(1.0),
            "the successful delivery's writes rolled back"
        );
        assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7206")).count(), 1);
    }
}

#[cfg(test)]
mod failure_delivery {
    use super::*;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn terminal_failure_survives_an_oversized_subscriber_transaction() {
        let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ");
        let many = format!("[{}]", vec!["$t"; 94].join(", "));
        let source = format!(
            "thing s\n  interaction.pointer.click: [{grow}, set $m = {many}, set $h = invoke system.directory.open()]\n  network.response($h): if event.status == error then add $t to $m\n  content.text.value: \"{{$h.status}}:{{$h.error.kind}}\"\n  state.local: {{ $t = \"x\", $m: list<text> = [], $h: handle<map<file>>? }}\n"
        );
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", &source)]));
        let s = h.find("screens/s.dsn#s");
        h.click(s);
        let before = h.rt.w.live.total;
        let value = ReplyValue::Record(vec![(
            "x".repeat(400_000),
            ReplyValue::File(desen_frame::File {
                reference: 1,
                name: "empty.dsn".to_string(),
                mime_type: "text/plain".to_string(),
                size: 0,
                bytes: Some(Vec::new()),
            }),
        )]);
        h.rt.data_task(&mut *h.host, 2000.0, &DataReply { request: 1, part: DataPart::End { value } });
        assert_eq!(h.leaf(s, "content.text.value"), Value::text("error:shape"));
        assert!(h.rt.w.requests.active.is_empty());
        assert_eq!(h.rt.w.live.total, before);
        let Value::List(items) = h.state(s, "m") else { panic!() };
        assert_eq!(items.len(), 94);
        assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7206")).count(), 2);
    }
}

#[cfg(test)]
mod terminal_reply {
    use super::*;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn cancelled_and_error_replies_survive_an_oversized_subscriber_transaction() {
        let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ");
        let many = format!("[{}]", vec!["$t"; 94].join(", "));
        let source = format!(
            "thing s\n  interaction.pointer.click: [{grow}, set $m = {many}, set $h = invoke system.directory.open()]\n  network.response($h): add $t to $m\n  state.local: {{ $t = \"x\", $m: list<text> = [], $h: handle<map<file>>? }}\n  state.derived: {{ $status = $h.status, $kind = $h.error.kind }}\n"
        );
        for (part, status, kind) in [
            (DataPart::Cancelled, Value::symbol("cancelled"), Value::None),
            (
                DataPart::Error { kind: DataErrorKind::Network, message: "Read failed.".to_string() },
                Value::symbol("error"),
                Value::symbol("network"),
            ),
        ] {
            let mut h = Harness::launch(&package("s", &[("screens/s.dsn", &source)]));
            let s = h.find("screens/s.dsn#s");
            h.click(s);
            let before = h.rt.w.live.total;
            h.rt.data_task(&mut *h.host, 2000.0, &DataReply { request: 1, part });
            assert_eq!(h.state(s, "status"), status);
            assert_eq!(h.state(s, "kind"), kind);
            assert!(h.rt.w.requests.active.is_empty());
            assert_eq!(h.rt.w.live.total, before);
            let Value::List(items) = h.state(s, "m") else { panic!() };
            assert_eq!(items.len(), 94);
            assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7206")).count(), 1);
        }
    }
}
