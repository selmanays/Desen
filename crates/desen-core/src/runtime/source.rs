//! Contract sources owned by logical declarations (04 §5, 07 §8).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use desen_frame::{Request, Response, ResponsePart};

use super::props;
use super::scope::Cx;
use super::world::{Effect, G, LayerKind, NodeKind, Site};
use crate::binding::{Adapter, Failure, ResponseBody};
use crate::eval::{EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::types::Type;
use crate::value::{Record, SourceRef, ThingRef, Value};

pub(crate) type Key = (ThingRef, LayerKind, usize);

#[derive(Debug, Clone)]
pub(crate) struct Source {
    pub reference: NodeId,
    pub fields: NodeId,
    pub state: NodeId,
    pub base_value: NodeId,
    pub arguments: NodeId,
    pub applied: Option<Value>,
    pub request: Option<u64>,
    pub has_base: bool,
}

#[derive(Debug)]
pub(crate) struct Pending {
    key: Key,
    body: ResponseBody,
    terminal: bool,
}

#[derive(Default)]
pub(crate) struct Sources {
    owner: Rc<()>,
    pub adapter: Option<Adapter>,
    pub entries: BTreeMap<Key, Source>,
    pending: BTreeMap<u64, Pending>,
    garbage: BTreeSet<u64>,
    pub dirty: BTreeSet<Key>,
    next_request: u64,
    pub undo: Vec<(Key, Option<Source>)>,
}

impl Sources {
    fn keys(&self, thing: ThingRef) -> Vec<Key> {
        self.entries
            .range((thing, LayerKind::Template, 0)..=(thing, LayerKind::Own, usize::MAX))
            .map(|(key, _)| *key)
            .collect()
    }

    fn remember(&mut self, key: Key) {
        self.undo.push((key, self.entries.get(&key).cloned()));
    }

    pub fn rollback(&mut self, mark: usize) {
        while self.undo.len() > mark {
            let Some((key, old)) = self.undo.pop() else { break };
            match old {
                Some(old) => {
                    self.entries.insert(key, old);
                }
                None => {
                    self.entries.remove(&key);
                }
            }
        }
    }

    pub fn accepts(&self, id: u64) -> bool {
        self.pending
            .get(&id)
            .is_some_and(|pending| self.entries.get(&pending.key).is_some_and(|s| s.request == Some(id)))
    }

    pub fn prune(&mut self) {
        for id in std::mem::take(&mut self.garbage) {
            let keep = self.pending.get(&id).is_some_and(|pending| {
                !pending.terminal && self.entries.get(&pending.key).is_some_and(|s| s.request == Some(id))
            });
            if !keep {
                self.pending.remove(&id);
            }
        }
    }
}

fn key(source: &SourceRef) -> Key {
    (source.thing, if source.template { LayerKind::Template } else { LayerKind::Own }, source.index)
}

pub(crate) fn create(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind, index: usize) -> NodeId {
    let program = cx.w.program.clone();
    let result =
        cx.w.site_def(Site::Thing(thing, layer))
            .and_then(|d| program.def(d))
            .and_then(|d| d.layer.sources.get(index))
            .and_then(|d| d.member.as_ref())
            .and_then(|name| program.data.get(name))
            .map_or(Type::Any, |m| m.result.clone());
    let reference = g.cell(Value::Source(SourceRef {
        owner: cx.w.sources.owner.clone(),
        thing,
        template: layer == LayerKind::Template,
        index,
        result: Rc::new(result),
    }));
    let fields = cx.derived(g, NodeKind::DataSource { thing, layer, index });
    let arguments = cx.derived(g, NodeKind::DataArguments { thing, layer, index });
    g.set_eager(arguments, cx.w.canvas.is_none());
    let state = g.cell(Value::None);
    let key = (thing, layer, index);
    let base_value = g.cell(empty(cx, key));
    cx.w.sources.remember(key);
    cx.w.sources.entries.insert(
        key,
        Source {
            reference,
            fields,
            state,
            base_value,
            arguments,
            applied: None,
            request: None,
            has_base: false,
        },
    );
    reference
}

pub(crate) fn field(cx: &mut Cx<'_>, g: &mut G, source: &SourceRef, field: &str) -> EvalResult<Value> {
    if !Rc::ptr_eq(&source.owner, &cx.w.sources.owner) || cx.w.thing(source.thing).is_none() {
        return Err(EvalError::new("R7011", "The source is not mounted."));
    }
    let node =
        cx.w.sources
            .entries
            .get(&key(source))
            .map(|s| s.fields)
            .ok_or_else(|| EvalError::new("R7011", "The source is not mounted."))?;
    let Value::Record(fields) = cx.read(g, node)? else { return Ok(Value::None) };
    Ok(fields.get(field).cloned().unwrap_or(Value::None))
}

pub(crate) fn arguments(cx: &mut Cx<'_>, g: &mut G, key: Key) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let site = Site::Thing(key.0, key.1);
    let decl =
        cx.w.site_def(site)
            .and_then(|d| program.def(d))
            .and_then(|d| d.layer.sources.get(key.2))
            .ok_or_else(|| EvalError::new("R7011", "The source is not mounted."))?;
    let Some(member) = decl.member.as_ref().and_then(|n| program.data.get(n)).filter(|_| !decl.unloaded)
    else {
        return Ok(Value::None);
    };
    let mut fields = Record::new();
    let mut bound = true;
    for (name, ty) in &member.params {
        let value = match decl.args.iter().find(|(n, _)| n == name) {
            Some((_, value)) => props::eval_at(cx, g, site, value)?,
            None => Value::None,
        };
        if value.is_none() && !crate::types::assignable(&Type::None, ty, &program.types) {
            bound = false;
        }
        // The none gate precedes conversion; a required none has no request.
        let value =
            if value.is_none() { value } else { super::evaluate::convert(value, ty, &program.types)? };
        fields.insert(name.clone(), value);
    }
    Ok(if bound { Value::record(fields) } else { Value::None })
}

fn empty(cx: &Cx<'_>, key: Key) -> Value {
    let program = &cx.w.program;
    let result =
        cx.w.site_def(Site::Thing(key.0, key.1))
            .and_then(|d| program.def(d))
            .and_then(|d| d.layer.sources.get(key.2))
            .and_then(|d| d.member.as_ref())
            .and_then(|n| program.data.get(n))
            .map(|m| program.types.unfold(&m.result));
    match result {
        Some(Type::List(_)) => Value::list(Vec::new()),
        Some(Type::Map(_)) => Value::record(Record::new()),
        _ => Value::None,
    }
}

fn record(value: Value, status: &str, error: Value, reloading: bool) -> Value {
    Value::record(
        [
            (Rc::from("value"), value),
            (Rc::from("status"), Value::symbol(status)),
            (Rc::from("error"), error),
            (Rc::from("more"), Value::Boolean(false)),
            (Rc::from("reloading"), Value::Boolean(reloading)),
            (Rc::from("paging"), Value::Boolean(false)),
        ]
        .into_iter()
        .collect(),
    )
}

pub(crate) fn fields(cx: &mut Cx<'_>, g: &mut G, key: Key) -> EvalResult<Value> {
    if cx.w.canvas.is_some() {
        return super::canvas::source(cx, g, Site::Thing(key.0, key.1), key.2);
    }
    let source =
        cx.w.sources
            .entries
            .get(&key)
            .cloned()
            .ok_or_else(|| EvalError::new("R7011", "The source is not mounted."))?;
    let state = cx.read(g, source.state)?;
    if !state.is_none() {
        return Ok(state);
    }
    let args = cx.read(g, source.arguments)?;
    Ok(record(empty(cx, key), if args.is_none() { "empty" } else { "loading" }, Value::None, false))
}

fn write(cx: &mut Cx<'_>, g: &mut G, key: Key, value: Value) {
    if let Some(source) = cx.w.sources.entries.get(&key).cloned() {
        if let Value::Record(fields) = &value
            && let Some(base) = fields.get("value")
        {
            if let Ok(before) = cx.read(g, source.base_value) {
                cx.w.live.written.entry(source.base_value).or_insert(before);
            }
            g.write(source.base_value, base.clone());
        }
        g.write(source.state, value);
    }
}

fn effect(cx: &mut Cx<'_>, request: Request) {
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::Request(Box::new(request)));
    }
}

fn cancel(cx: &mut Cx<'_>, key: Key) {
    if let Some(id) = cx.w.sources.entries.get_mut(&key).and_then(|s| s.request.take()) {
        cx.w.sources.garbage.insert(id);
        effect(cx, Request::HttpCancel { id });
    }
}

fn member(cx: &Cx<'_>, key: Key) -> Option<Rc<str>> {
    cx.w.site_def(Site::Thing(key.0, key.1))
        .and_then(|d| cx.w.program.def(d))
        .and_then(|d| d.layer.sources.get(key.2))
        .and_then(|d| d.member.clone())
}

fn failure(cx: &mut Cx<'_>, g: &mut G, key: Key, failure: Failure) {
    let base = cx.w.sources.entries.get(&key).is_some_and(|s| s.has_base);
    let before = fields(cx, g, key).ok();
    let (value, status) = match before.as_ref().filter(|_| base) {
        Some(Value::Record(fields)) => (
            fields.get("value").cloned().unwrap_or(Value::None),
            fields.get("status").cloned().unwrap_or(Value::symbol("error")),
        ),
        _ => (empty(cx, key), Value::symbol("error")),
    };
    let Value::Symbol(status) = status else { return };
    write(cx, g, key, record(value, &status, failure.error_value(), false));
    if let Some(diagnostic) = failure.diagnostic {
        let origin = cx.w.site_origin(Site::Thing(key.0, key.1));
        cx.w.report(diagnostic.code, diagnostic.message, Some(origin));
    }
}

/// Starts or replaces this declaration's full request; one tuple never shares a request with another.
fn load(cx: &mut Cx<'_>, g: &mut G, key: Key, args: Value, reload: bool) {
    cx.w.sources.remember(key);
    cancel(cx, key);
    let base = reload && cx.w.sources.entries.get(&key).is_some_and(|s| s.has_base);
    let before = fields(cx, g, key).ok();
    if let Some(source) = cx.w.sources.entries.get_mut(&key) {
        source.applied = Some(args.clone());
        source.has_base = base;
    }
    let value = if base {
        match before {
            Some(Value::Record(fields)) => {
                let mut fields = (*fields).clone();
                fields.insert(Rc::from("reloading"), Value::Boolean(true));
                Value::record(fields)
            }
            _ => return,
        }
    } else {
        record(empty(cx, key), if args.is_none() { "empty" } else { "loading" }, Value::None, false)
    };
    write(cx, g, key, value);
    let Value::Record(args) = args else { return };
    let Some(name) = member(cx, key) else { return };
    let request = match &cx.w.sources.adapter {
        Some(adapter) => adapter.request(&name, args.entries()),
        None => Err(Failure::engine("unbound", "R7302", format!("The member `{name}` has no binding."))),
    };
    match request {
        Ok(request) => {
            cx.w.sources.next_request += 1;
            let id = cx.w.sources.next_request;
            if let Some(source) = cx.w.sources.entries.get_mut(&key) {
                source.request = Some(id);
            }
            cx.w.sources.pending.insert(id, Pending { key, body: ResponseBody::new(), terminal: false });
            cx.w.sources.garbage.insert(id);
            effect(cx, Request::Http(http(id, request)));
        }
        Err(error) => failure(cx, g, key, error),
    }
}

pub(crate) fn start(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    if cx.w.canvas.is_some() {
        return;
    }
    let keys: Vec<_> = cx.w.sources.keys(thing);
    for key in keys {
        update(cx, g, key);
    }
}

fn update(cx: &mut Cx<'_>, g: &mut G, key: Key) {
    let Some(source) = cx.w.sources.entries.get(&key).cloned() else { return };
    cx.w.sources.dirty.remove(&key);
    match cx.read(g, source.arguments) {
        Ok(args) if source.applied.as_ref() != Some(&args) => load(cx, g, key, args, false),
        Ok(_) => {}
        Err(error) => {
            let origin = cx.w.site_origin(Site::Thing(key.0, key.1));
            cx.w.report(error.code, error.message, Some(origin));
        }
    }
}

pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    for key in std::mem::take(&mut cx.w.sources.dirty) {
        if cx.w.is_mounted(key.0) {
            update(cx, g, key);
        }
    }
}

pub(crate) fn reload(cx: &mut Cx<'_>, g: &mut G, reference: &SourceRef) -> EvalResult<()> {
    let key = key(reference);
    if !Rc::ptr_eq(&reference.owner, &cx.w.sources.owner) || !cx.w.is_mounted(key.0) {
        return Err(EvalError::new("R7011", "The source is not mounted."));
    }
    let source =
        cx.w.sources
            .entries
            .get(&key)
            .cloned()
            .ok_or_else(|| EvalError::new("R7011", "The source is not mounted."))?;
    let args = cx.read(g, source.arguments)?;
    if !args.is_none() {
        let same = source.applied.as_ref() == Some(&args);
        load(cx, g, key, args, same);
    }
    Ok(())
}

pub(crate) fn unmount(cx: &mut Cx<'_>, thing: ThingRef) {
    let keys: Vec<_> = cx.w.sources.keys(thing);
    for key in keys {
        cx.w.sources.remember(key);
        cancel(cx, key);
    }
}

pub(crate) fn remove(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    let keys: Vec<_> = cx.w.sources.keys(thing);
    for key in keys {
        cx.w.sources.dirty.remove(&key);
        if let Some(source) = cx.w.sources.entries.remove(&key) {
            cx.remove_node(g, source.fields);
            cx.remove_node(g, source.arguments);
            g.remove(source.reference);
            g.remove(source.state);
            g.remove(source.base_value);
        }
    }
}

pub(crate) fn response(cx: &mut Cx<'_>, g: &mut G, response: &Response) {
    let Some(pending) = cx.w.sources.pending.get_mut(&response.request) else { return };
    let key = pending.key;
    if cx.w.sources.entries.get(&key).is_none_or(|s| s.request != Some(response.request)) {
        return;
    }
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
    cx.w.sources.garbage.insert(response.request);
    let result = if matches!(response.part, ResponsePart::Error { .. }) {
        Err(Failure::network())
    } else {
        let Some(name) = member(cx, key) else { return };
        let Some(adapter) = &cx.w.sources.adapter else { return };
        let Some(pending) = cx.w.sources.pending.get(&response.request) else { return };
        adapter.finish(&name, &pending.body)
    };
    cx.w.sources.remember(key);
    if let Some(source) = cx.w.sources.entries.get_mut(&key) {
        source.request = None;
    }
    match result {
        Ok(value) => {
            let empty = match &value {
                Value::None => true,
                Value::List(items) => items.is_empty(),
                Value::Record(fields) => fields.is_empty(),
                _ => false,
            };
            if let Some(source) = cx.w.sources.entries.get_mut(&key) {
                source.has_base = true;
            }
            write(cx, g, key, record(value, if empty { "empty" } else { "ready" }, Value::None, false));
        }
        Err(error) => failure(cx, g, key, error),
    }
}

fn http(id: u64, request: crate::binding::HttpRequest) -> desen_frame::HttpRequest {
    use crate::binding::Method;
    use desen_frame::{CredentialHeader, Header, HttpBody, HttpMethod, HttpRequest};
    HttpRequest {
        id,
        method: match request.method {
            Method::Get => HttpMethod::Get,
            Method::Post => HttpMethod::Post,
            Method::Put => HttpMethod::Put,
            Method::Patch => HttpMethod::Patch,
            Method::Delete => HttpMethod::Delete,
        },
        url: request.url,
        headers: request.headers.into_iter().map(|(name, value)| Header { name, value }).collect(),
        body: request.body.map(HttpBody::Bytes),
        credentials: request
            .credentials
            .into_iter()
            .map(|h| CredentialHeader { slot: h.slot, header: h.header, format: h.format })
            .collect(),
        cookies: request.cookies,
        stream: None,
        timeout: request.timeout,
    }
}
