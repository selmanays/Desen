//! Ordinary contract action handles (06 sections 2.6 and 3.6).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use desen_frame::{Request, Response, ResponsePart};

use super::dispatch;
use super::scope::Cx;
use super::world::{Effect, G, Payload, Site};
use crate::binding::{Failure, ResponseBody};
use crate::eval::{EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::types::Type;
use crate::value::{HandleRef, Record, Value};

/// OPEN_HANDLES (07 section 16); sources do not consume this budget.
const OPEN_HANDLES: usize = 64;

#[derive(Clone)]
pub(crate) struct Entry {
    pub reference: HandleRef,
    pub fields: NodeId,
    pub member: Rc<str>,
    pub open: bool,
    request: Option<u64>,
    arguments: Vec<(Rc<str>, Value)>,
    rejected: bool,
    effect: Option<usize>,
}

struct Pending {
    handle: u64,
    body: ResponseBody,
    terminal: bool,
}

pub(crate) struct Delivery {
    pub id: u64,
    pub failure: Option<Failure>,
}

#[derive(Default)]
pub(crate) struct Handles {
    owner: Rc<()>,
    next: u64,
    open: usize,
    pub entries: BTreeMap<u64, Entry>,
    pending: BTreeMap<u64, Pending>,
    garbage: BTreeSet<u64>,
    pub undo: Vec<(u64, Option<Entry>)>,
    pub starts: Vec<u64>,
    pub deliveries: VecDeque<Delivery>,
    pub dirty: BTreeSet<u64>,
    pub collect: BTreeSet<u64>,
}

impl Handles {
    fn remember(&mut self, id: u64) {
        self.undo.push((id, self.entries.get(&id).cloned()));
    }

    pub fn rollback(&mut self, g: &mut G, mark: usize) {
        while self.undo.len() > mark {
            let Some((id, old)) = self.undo.pop() else { break };
            if let Some(current) = self.entries.remove(&id) {
                self.open -= usize::from(current.open);
                if old.is_none() {
                    g.remove(current.fields);
                }
            }
            if let Some(old) = old {
                self.open += usize::from(old.open);
                self.entries.insert(id, old);
            }
        }
    }

    pub fn accepts(&self, request: u64) -> bool {
        self.pending.get(&request).is_some_and(|p| {
            self.entries.get(&p.handle).is_some_and(|h| h.open && h.request == Some(request))
        })
    }

    pub fn prune(&mut self) {
        for request in std::mem::take(&mut self.garbage) {
            if self.pending.get(&request).is_none_or(|p| p.terminal || !self.accepts(request)) {
                self.pending.remove(&request);
            }
        }
    }
}

fn fields(id: Value, status: &str, result: Value, error: Value) -> Value {
    Value::record(
        [
            (Rc::from("id"), id),
            (Rc::from("status"), Value::symbol(status)),
            (Rc::from("result"), result),
            (Rc::from("error"), error),
            (Rc::from("progress"), Value::None),
            (Rc::from("last"), Value::None),
        ]
        .into_iter()
        .collect(),
    )
}

pub(crate) fn field(cx: &mut Cx<'_>, g: &mut G, handle: &HandleRef, name: &str) -> EvalResult<Value> {
    if !Rc::ptr_eq(&handle.owner, &cx.w.handles.owner) {
        return Err(EvalError::new("R7011", "The handle belongs to another runtime."));
    }
    let Some(entry) = cx.w.handles.entries.get(&handle.id) else {
        return Err(EvalError::new("R7011", "The handle was discarded."));
    };
    let node = entry.fields;
    let Value::Record(record) = cx.read(g, node)? else { return Ok(Value::None) };
    Ok(record.get(name).cloned().unwrap_or(Value::None))
}

pub(crate) fn invoke(
    cx: &mut Cx<'_>,
    g: &mut G,
    member: Rc<str>,
    arguments: Vec<(Rc<str>, Value)>,
) -> EvalResult<Value> {
    let result =
        cx.w.requests
            .adapter
            .as_ref()
            .and_then(|a| a.contract().member(&member))
            .map(|m| m.result.clone())
            .ok_or_else(|| EvalError::new("R7005", "The contract action is missing."))?;
    cx.w.handles.next += 1;
    let id = cx.w.handles.next;
    let reference = HandleRef { owner: cx.w.handles.owner.clone(), id, result: Rc::new(result) };
    let cell = g.cell(fields(Value::text(&format!("h{id}")), "pending", Value::None, Value::None));
    cx.w.handles.remember(id);
    let rejected = cx.w.handles.open >= OPEN_HANDLES;
    let effect = cx.w.task.as_mut().map(|task| {
        let index = task.effects.len();
        task.effects.push(super::world::TaskEffect::Invoke(id));
        index
    });
    cx.w.handles.entries.insert(
        id,
        Entry {
            reference: reference.clone(),
            fields: cell,
            member,
            open: true,
            request: None,
            arguments,
            rejected,
            effect,
        },
    );
    cx.w.handles.open += 1;
    cx.w.handles.starts.push(id);
    Ok(Value::Handle(reference))
}

fn effect(cx: &mut Cx<'_>, request: Request) {
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.push(super::world::TaskEffect::Ready(Effect::Request(Box::new(request))));
    }
}

fn finish(cx: &mut Cx<'_>, g: &mut G, id: u64, status: &str, result: Value, error: Value) {
    let Some(entry) = cx.w.handles.entries.get(&id).cloned().filter(|e| e.open) else { return };
    cx.w.handles.remember(id);
    cx.w.handles.open -= 1;
    if let Some(entry) = cx.w.handles.entries.get_mut(&id) {
        entry.open = false;
        entry.arguments.clear();
    }
    if let Some(request) = entry.request {
        cx.w.handles.garbage.insert(request);
    }
    cx.w.handles.dirty.insert(id);
    cx.w.handles.collect.insert(id);
    g.write(entry.fields, fields(Value::text(&format!("h{id}")), status, result, error));
}

fn failure(cx: &mut Cx<'_>, g: &mut G, id: u64, error: Failure) {
    if let Some(d) = &error.diagnostic {
        cx.w.report(d.code, d.message.clone(), None);
    }
    finish(cx, g, id, "error", Value::None, error.error_value());
}

/// Requests only leave after their creating transaction successfully commits.
pub(crate) fn commit(cx: &mut Cx<'_>, g: &mut G) {
    for id in std::mem::take(&mut cx.w.handles.starts) {
        let Some(entry) = cx.w.handles.entries.get(&id).cloned() else { continue };
        if let Some(slot) = entry.effect.and_then(|i| cx.w.task.as_mut().and_then(|t| t.effects.get_mut(i))) {
            *slot = super::world::TaskEffect::Discarded;
        }
        if !entry.open {
            continue;
        }
        let result = if entry.rejected {
            Err(Failure::engine(
                "network",
                "R7208",
                format!("More than {OPEN_HANDLES} contract action handles are open."),
            ))
        } else {
            cx.w.requests
                .adapter
                .as_ref()
                .ok_or_else(Failure::network)
                .and_then(|a| a.request(&entry.member, &entry.arguments))
        };
        match result {
            Ok(request) => {
                let request_id = cx.w.requests.id();
                if let Some(entry) = cx.w.handles.entries.get_mut(&id) {
                    entry.request = Some(request_id);
                    entry.arguments.clear();
                }
                cx.w.handles
                    .pending
                    .insert(request_id, Pending { handle: id, body: ResponseBody::new(), terminal: false });
                cx.w.handles.garbage.insert(request_id);
                if let Some(slot) =
                    entry.effect.and_then(|i| cx.w.task.as_mut().and_then(|t| t.effects.get_mut(i)))
                {
                    *slot = super::world::TaskEffect::Ready(Effect::Request(Box::new(Request::Http(
                        super::request::http(request_id, request),
                    ))));
                }
            }
            Err(error) => {
                if entry.rejected {
                    cx.w.handles.deliveries.push_back(Delivery { id, failure: Some(error) });
                } else {
                    failure(cx, g, id, error);
                    cx.w.handles.deliveries.push_back(Delivery { id, failure: None });
                }
            }
        }
    }
}

pub(crate) fn cancel(cx: &mut Cx<'_>, g: &mut G, value: Value) -> EvalResult<()> {
    let handle = match value {
        Value::None => return Ok(()),
        Value::Handle(handle) => handle,
        _ => return Err(EvalError::new("R7006", "Cancel needs a handle.")),
    };
    field(cx, g, &handle, "status")?;
    let Some(entry) = cx.w.handles.entries.get(&handle.id).cloned().filter(|e| e.open) else { return Ok(()) };
    finish(cx, g, handle.id, "cancelled", Value::None, Value::None);
    if let Some(id) = entry.request {
        effect(cx, Request::HttpCancel { id });
    }
    cx.w.handles.deliveries.push_back(Delivery { id: handle.id, failure: None });
    Ok(())
}

pub(crate) fn response(cx: &mut Cx<'_>, g: &mut G, response: &Response) {
    let Some(pending) = cx.w.handles.pending.get_mut(&response.request) else { return };
    let id = pending.handle;
    match &response.part {
        ResponsePart::Head { status, .. } => {
            pending.body.head(*status);
            return;
        }
        ResponsePart::Chunk { bytes } => {
            pending.body.chunk(bytes);
            return;
        }
        ResponsePart::Progress { .. } => return,
        ResponsePart::End | ResponsePart::Error { .. } => pending.terminal = true,
    }
    let Some(entry) = cx.w.handles.entries.get(&id).cloned() else { return };
    let result = if matches!(response.part, ResponsePart::Error { .. }) {
        Err(Failure::network())
    } else {
        cx.w.requests
            .adapter
            .as_ref()
            .ok_or_else(Failure::network)
            .and_then(|a| a.finish(&entry.member, &pending.body))
    };
    cx.w.handles.garbage.insert(response.request);
    match result {
        Ok(value) => finish(cx, g, id, "success", value, Value::None),
        Err(error) => failure(cx, g, id, error),
    }
    deliver(cx, g, id);
}

pub(crate) fn follow_up(cx: &mut Cx<'_>, g: &mut G, delivery: Delivery) {
    if let Some(error) = delivery.failure {
        if cx.w.handles.entries.get(&delivery.id).is_none_or(|h| !h.open) {
            return;
        }
        failure(cx, g, delivery.id, error);
    }
    deliver(cx, g, delivery.id);
}

/// Terminal handles survive exactly while live state refers to them.
pub(crate) fn collect(cx: &mut Cx<'_>, g: &mut G) {
    let candidates = std::mem::take(&mut cx.w.handles.collect);
    for id in candidates {
        if cx.w.handles.deliveries.iter().any(|d| d.id == id) {
            cx.w.handles.collect.insert(id);
        } else if !cx.w.live.handles.contains_key(&id)
            && cx.w.handles.entries.get(&id).is_some_and(|h| !h.open)
            && let Some(entry) = cx.w.handles.entries.remove(&id)
        {
            g.remove(entry.fields);
        }
    }
}

pub(crate) fn deliver(cx: &mut Cx<'_>, g: &mut G, id: u64) {
    let Some(entry) = cx.w.handles.entries.get(&id).cloned() else { return };
    let Ok(Value::Record(fields)) = cx.read(g, entry.fields) else { return };
    let payload = Payload::record(Value::record(
        ["status", "result", "error"]
            .map(|name| (Rc::from(name), fields.get(name).cloned().unwrap_or(Value::None)))
            .into_iter()
            .collect(),
    ));
    // Subscriptions follow their current cell, including derived and parameter reads.
    for thing in cx.w.pre_order() {
        let Some(t) = cx.w.thing(thing) else { continue };
        let program = cx.w.program.clone();
        let layers = [(super::LayerKind::Template, t.template), (super::LayerKind::Own, Some(t.def))];
        for (layer, def) in layers {
            let Some(def) = def.and_then(|d| program.def(d)) else { continue };
            for line in &def.layer.handlers {
                let crate::compile::HandlerKind::Handle { path, name } = &line.kind else { continue };
                if *path != "network.response" || !cx.w.is_mounted(thing) {
                    continue;
                }
                let site = Site::Thing(thing, layer);
                let value = super::props::eval_at(
                    cx,
                    g,
                    site,
                    &Value::expr(crate::syntax::node::Node::Var { name: name.clone() }),
                );
                match value {
                    Ok(Value::Handle(held)) if held == entry.reference => {
                        dispatch::run_value(cx, g, site, &line.value, Some(&payload))
                    }
                    Err(error) => cx.w.report(error.code, error.message, Some(cx.w.site_origin(site))),
                    _ => {}
                }
            }
        }
    }
    dispatch::drain(cx, g);
    let members = cx.w.requests.adapter.as_ref().map_or(Vec::new(), |a| a.refreshes(&entry.member).to_vec());
    super::source::refresh(cx, g, &members);
}

/// Explicit example fields enter the same reference model as live requests.
/// This conversion is used only at the existing authored example boundary.
pub(crate) fn sample(cx: &mut Cx<'_>, g: &mut G, value: Value, ty: &Type) -> EvalResult<Value> {
    fn contains_handle(
        ty: &Type,
        types: &crate::compile::ProgramTypes,
        seen: &mut BTreeSet<crate::types::TypeName>,
    ) -> bool {
        match ty {
            Type::Handle(_) => true,
            Type::Named(name) if seen.insert(name.clone()) => {
                types.resolve(ty).is_some_and(|t| contains_handle(&t.definition, types, seen))
            }
            Type::List(inner) | Type::Map(inner) | Type::Optional(inner) => {
                contains_handle(inner, types, seen)
            }
            Type::Record(fields) => fields.iter().any(|f| contains_handle(&f.ty, types, seen)),
            Type::Union(members) => members.iter().any(|t| contains_handle(t, types, seen)),
            _ => false,
        }
    }
    let program = cx.w.program.clone();
    if !contains_handle(ty, &program.types, &mut BTreeSet::new()) {
        return super::evaluate::convert(value, ty, &program.types);
    }
    let value = crate::eval::sample_fields(&value, ty, &program.types)?;
    fn convert(cx: &mut Cx<'_>, g: &mut G, value: Value, ty: &Type, depth: usize) -> EvalResult<Value> {
        if depth > 256 {
            return Err(EvalError::new("R7008", "The example value nests too deeply."));
        }
        let program = cx.w.program.clone();
        let ty = program.types.unfold(ty);
        match (&value, &ty) {
            (Value::None, Type::Optional(_)) => Ok(value),
            (_, Type::Optional(inner)) => convert(cx, g, value, inner, depth + 1),
            (Value::Record(_), Type::Handle(result)) => {
                let fields = value;
                cx.w.handles.next += 1;
                let id = cx.w.handles.next;
                let reference =
                    HandleRef { owner: cx.w.handles.owner.clone(), id, result: Rc::new((**result).clone()) };
                cx.w.handles.entries.insert(
                    id,
                    Entry {
                        reference: reference.clone(),
                        fields: g.cell(fields),
                        member: Rc::from(""),
                        open: false,
                        request: None,
                        arguments: Vec::new(),
                        rejected: false,
                        effect: None,
                    },
                );
                Ok(Value::Handle(reference))
            }
            (Value::List(items), Type::List(element)) => {
                let out = items
                    .iter()
                    .map(|v| convert(cx, g, v.clone(), element, depth + 1))
                    .collect::<EvalResult<Vec<_>>>()?;
                Ok(Value::list(out))
            }
            (Value::Record(fields), Type::Map(element)) => {
                let out = fields
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), convert(cx, g, v.clone(), element, depth + 1)?)))
                    .collect::<EvalResult<Record>>()?;
                Ok(Value::record(out))
            }
            (Value::Record(fields), Type::Record(types)) => {
                let out = types
                    .iter()
                    .map(|field| {
                        let given = match fields.get(&field.name) {
                            Some(value) => value.clone(),
                            None if field.ty.is_optional() => Value::None,
                            None => {
                                return Err(EvalError::new(
                                    "R7006",
                                    format!("The example has no required `{}` field.", field.name),
                                ));
                            }
                        };
                        Ok((field.name.clone(), convert(cx, g, given, &field.ty, depth + 1)?))
                    })
                    .collect::<EvalResult<Record>>()?;
                Ok(Value::record(out))
            }
            (_, Type::Union(members)) => {
                for member in members.iter() {
                    if let Ok(converted) = crate::eval::sample_fields(&value, member, &program.types) {
                        return convert(cx, g, converted, member, depth + 1);
                    }
                }
                Err(EvalError::new("R7006", "The sample does not fit a union member."))
            }
            _ => super::evaluate::convert(value, &ty, &program.types),
        }
    }
    convert(cx, g, value, ty, 0)
}
