//! System request handles, shell effects and terminal deliveries (06 §2.6,
//! §3.6; 07 §3–§4; 09 §4.7).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use desen_frame::message::{DataErrorKind, DataPart, DataReply, ReplyValue};
use desen_frame::{
    CredentialHeader, Header, HttpBody, HttpMethod, HttpRequest, Request, Response, ResponsePart, StoreFile,
    StoreOperation,
};

use super::dispatch;
use super::scope::{Cx, Scope};
use super::world::{Effect, G, LayerKind, Payload, Site, TaskKind, World};
use crate::base::bytes::Count;
use crate::binding::{Adapter, Failure, MemberKind, Method, ResponseBody};
use crate::compile::HandlerKind;
use crate::eval::{Env, EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::syntax::node::NameOrHole;
use crate::types::Type;
use crate::value::{FileRef, HandleRef, Record, Value, WeakFileRef};

const OPEN_HANDLES: usize = 64;
pub(super) const RESPONSE_SIZE: usize = 16_777_216;

#[derive(Debug)]
struct Handle {
    reference: HandleRef,
    cell: NodeId,
    sent: bool,
    references: u64,
    cells: u64,
    http: Option<Http>,
    updates_progress: bool,
    member: Option<Rc<str>>,
}

#[derive(Debug)]
pub(crate) struct Delivery {
    handle: HandleRef,
    fields: Option<Value>,
    kind: TaskKind,
    time: f64,
    chunk: Option<Value>,
    failure: Option<Failure>,
    stream_pump: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Requests {
    next_id: u64,
    frame_ids: Option<crate::paint::FrameIds>,
    handles: BTreeMap<u64, Handle>,
    files: BTreeMap<u64, WeakFileRef>,
    active: BTreeSet<u64>,
    cancelled: Vec<u64>,
    dirty_results: BTreeSet<u64>,
    released: Rc<RefCell<BTreeSet<u64>>>,
    released_files: Rc<RefCell<BTreeSet<u64>>>,
    pub follow_ups: VecDeque<Delivery>,
    pub adapter: Option<Adapter>,
    pub system_allowed: Option<bool>,
    pub forwarded: super::forwarded_system::Forwarded,
    pub forwarded_media: Option<Box<super::forwarded_system::Forwarded>>,
    pub sources: super::sources::Sources,
    clipboard: Option<ClipboardEntry>,
    pending_copies: Vec<ClipboardEntry>,
    pub invoked: Vec<u64>,
    pub samples: Option<super::samples::Samples>,
    pub authorization: super::authorization::Revisions,
}

#[derive(Debug)]
struct ClipboardEntry {
    owner: Rc<str>,
    package: Rc<str>,
    text: String,
    value: Option<Value>,
}

#[derive(Debug)]
struct Http {
    authorization: super::authorization::Snapshot,
    member: Rc<str>,
    body: ResponseBody,
    stream: Option<crate::binding::stream::StreamBody>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Checkpoint {
    next_id: u64,
    follow_ups: usize,
    cancelled: usize,
    pending_copies: usize,
    invoked: usize,
    samples: usize,
    sources: usize,
}

impl Requests {
    pub(crate) fn cursor(&self) -> u64 {
        self.next_id
    }
    pub(crate) fn pending_id(&self, id: u64) -> bool {
        self.active.contains(&id)
    }
    pub(crate) fn pending_ids(&self) -> BTreeSet<u64> {
        self.active.clone()
    }
    pub(crate) fn continue_after(&mut self, cursor: u64) {
        self.next_id = self.next_id.max(cursor);
        if let Some(ids) = &self.frame_ids {
            ids.continue_after(self.next_id);
        }
    }

    pub(crate) fn share_frame_ids(&mut self, ids: &crate::paint::FrameIds) {
        ids.continue_after(self.next_id);
        self.frame_ids = Some(ids.clone());
    }

    /// Source options can lend actual immutable File values, never a map
    /// shaped like a file. Keep only weak identity, so the original grant's
    /// last real owner remains responsible for its ordinary shell release.
    pub(crate) fn admit_source_files(&mut self, values: &Record) {
        self.files.retain(|_, file| file.upgrade().is_some());
        for (_, value) in values.iter() {
            self.admit_source_file_value(value);
        }
    }

    fn admit_source_file_value(&mut self, value: &Value) {
        if !value.has_runtime_references() {
            return;
        }
        match value {
            Value::File(file) => {
                if let Some(id) = file.shell_reference() {
                    self.files.insert(id, file.downgrade());
                }
            }
            Value::List(values) => {
                for value in values.iter() {
                    self.admit_source_file_value(value);
                }
            }
            Value::Record(values) => {
                for (_, value) in values.iter() {
                    self.admit_source_file_value(value);
                }
            }
            Value::Expr(node) => {
                crate::syntax::normal::for_each_child(node, &mut |value| self.admit_source_file_value(value));
            }
            _ => {}
        }
    }

    pub(crate) fn owns_file(&self, file: &FileRef) -> bool {
        file.shell_reference()
            .and_then(|id| self.files.get(&id))
            .and_then(WeakFileRef::upgrade)
            .is_some_and(|held| FileRef::ptr_eq(&held, file))
    }

    pub(crate) fn close_drag_offer(&mut self, id: u64) {
        self.active.remove(&id);
    }

    pub(crate) fn drag_offer(
        &mut self,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> EvalResult<Option<desen_frame::DragOffer>> {
        self.drag_offer_for(payload, input, pointer, effect, None)
    }

    pub(crate) fn refresh_drag_offer(
        &mut self,
        id: u64,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> EvalResult<Option<desen_frame::DragOffer>> {
        self.drag_offer_for(payload, input, pointer, effect, Some(id))
    }

    fn drag_offer_for(
        &mut self,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
        pending: Option<u64>,
    ) -> EvalResult<Option<desen_frame::DragOffer>> {
        use desen_frame::{DragFile, PartContent};
        if pending.is_some_and(|id| !self.active.contains(&id))
            || pending.is_none() && self.system_allowed == Some(false)
        {
            return Ok(None);
        }
        let file = |value: &FileRef| -> EvalResult<DragFile> {
            if value.bytes().is_some_and(|bytes| bytes.len() as u64 != value.size()) {
                return Err(EvalError::new(
                    "R7303",
                    "The exported file size does not match its actual bytes.",
                ));
            }
            // Inline bytes do not replace the original platform file custody.
            let source = if let Some(id) = value.shell_reference() {
                let held = self.files.get(&id).and_then(WeakFileRef::upgrade);
                if !held.as_ref().is_some_and(|held| FileRef::ptr_eq(held, value)) {
                    return Err(EvalError::new(
                        "R7303",
                        "The exported file is outside this world's actual grant ledger.",
                    ));
                }
                PartContent::File(desen_frame::File {
                    reference: id,
                    name: value.name().into(),
                    mime_type: value.mime_type().into(),
                    size: value.size(),
                    bytes: None,
                })
            } else if let Some(bytes) = value.bytes() {
                PartContent::Bytes(bytes.to_vec())
            } else {
                return Err(EvalError::new(
                    "R7303",
                    "The exported file has neither actual bytes nor a shell grant.",
                ));
            };
            Ok(DragFile {
                name: value.name().into(),
                mime_type: value.mime_type().into(),
                size: value.size(),
                source,
            })
        };
        let (text, files) = match payload {
            Value::Text(text) => (Some(text.to_string()), Vec::new()),
            Value::File(value) => (None, vec![file(value)?]),
            Value::List(values)
                if !values.is_empty() && values.iter().all(|value| matches!(value, Value::File(_))) =>
            {
                let mut files = Vec::with_capacity(values.len());
                for value in values.iter() {
                    if let Value::File(value) = value {
                        files.push(file(value)?);
                    }
                }
                (None, files)
            }
            _ => return Ok(None),
        };
        let id = if let Some(id) = pending {
            id
        } else {
            if self.active.len() >= OPEN_HANDLES {
                return Err(EvalError::new("R7005", "Too many open native requests."));
            }
            let id = self.allocate_id();
            self.active.insert(id);
            id
        };
        Ok(Some(desen_frame::DragOffer { id, input, pointer, effect, text, files, image: None }))
    }

    pub(crate) fn allocate_id(&mut self) -> u64 {
        self.next_id = self.frame_ids.as_ref().map_or_else(|| self.next_id + 1, |ids| ids.next());
        self.next_id
    }

    /// Whether the handle of request `id` is in the ledger and no state
    /// holds it as the last transaction committed.
    pub(crate) fn unheld(&self, id: u64) -> bool {
        self.handles.get(&id).is_some_and(|handle| handle.references == 0)
    }

    /// About how many heap bytes the requests' tables hold, each at its
    /// element size, and the two release sets they share with handles. A
    /// canvas runs no task, so it opens no request: the tables' entries are
    /// left at their size, and a test build checks they are empty.
    pub(crate) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let Requests {
            next_id: _,
            frame_ids: _,
            handles,
            files,
            active,
            cancelled,
            dirty_results,
            released,
            released_files,
            follow_ups,
            adapter: _,
            system_allowed: _,
            forwarded,
            forwarded_media,
            sources,
            clipboard: _,
            pending_copies,
            invoked,
            samples,
            authorization,
        } = self;
        let shared = |set: &Rc<RefCell<BTreeSet<u64>>>| {
            2 * size_of::<usize>()
                + size_of::<RefCell<BTreeSet<u64>>>()
                + Count::Most.set(set.borrow().len(), size_of::<u64>())
        };
        let mut seen = crate::base::hash::WordSet::default();
        let retained_http = handles
            .values()
            .map(|handle| {
                handle.http.as_ref().map_or(0, |http| {
                    Value::Text(http.member.clone()).heap_bytes(&mut seen)
                        + http.authorization.heap_bytes(&mut seen)
                        + http.body.heap_bytes()
                        + http.stream.as_ref().map_or(0, |stream| stream.heap_bytes())
                })
            })
            .sum::<usize>();
        let queued_payloads = follow_ups
            .iter()
            .map(|delivery| {
                delivery.fields.as_ref().map_or(0, |value| value.heap_bytes(&mut seen))
                    + delivery.chunk.as_ref().map_or(0, |value| value.heap_bytes(&mut seen))
                    + delivery.failure.as_ref().map_or(0, Failure::heap_bytes)
            })
            .sum::<usize>();
        Count::Most.map(handles.len(), size_of::<u64>(), size_of::<Handle>())
            + Count::Most.map(files.len(), size_of::<u64>(), size_of::<WeakFileRef>())
            + Count::Most.set(active.len(), size_of::<u64>())
            + cancelled.capacity() * size_of::<u64>()
            + Count::Most.set(dirty_results.len(), size_of::<u64>())
            + shared(released)
            + shared(released_files)
            + follow_ups.capacity() * size_of::<Delivery>()
            + pending_copies.capacity() * size_of::<ClipboardEntry>()
            + invoked.capacity() * size_of::<u64>()
            + samples
                .as_ref()
                .map_or(0, |samples| samples.heap_bytes(&mut crate::base::hash::WordSet::default()))
            + authorization.heap_bytes(&mut seen)
            + sources.heap_bytes()
            + forwarded.heap_bytes()
            + forwarded_media
                .as_ref()
                .map_or(0, |media| size_of::<super::forwarded_system::Forwarded>() + media.heap_bytes())
            + retained_http
            + handles
                .values()
                .map(|handle| handle.reference.retained_heap_bytes(&mut seen, Count::Most))
                .sum::<usize>()
            + queued_payloads
    }

    /// Whether no request, file, delivery or clipboard entry is held.
    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        self.forwarded.is_empty()
            && self.handles.is_empty()
            && self.files.is_empty()
            && self.active.is_empty()
            && self.dirty_results.is_empty()
            && self.follow_ups.is_empty()
            && self.adapter.is_none()
            && self.sources.is_empty()
            && self.clipboard.is_none()
            && self.pending_copies.is_empty()
            && self.invoked.is_empty()
            && self.samples.is_none()
            && self.authorization.is_empty()
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            next_id: self.next_id,
            follow_ups: self.follow_ups.len(),
            cancelled: self.cancelled.len(),
            pending_copies: self.pending_copies.len(),
            invoked: self.invoked.len(),
            samples: self.samples.as_ref().map_or(0, |samples| samples.checkpoint()),
            sources: self.sources.checkpoint(),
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
        self.pending_copies.truncate(checkpoint.pending_copies);
        self.invoked.truncate(checkpoint.invoked);
        if let Some(samples) = self.samples.as_mut() {
            samples.rollback(checkpoint.samples);
        }
        self.sources.rollback(checkpoint.sources);
    }
}

/// Immediate copy is a transaction effect; neither a failed handler nor a
/// rolled-back transaction can replace the private clipboard entry.
pub(crate) fn copy(cx: &mut Cx<'_>, site: Site, value: Value) -> EvalResult<()> {
    if cx.w.requests.system_allowed == Some(false) {
        cx.w.report("R7102", "The embedded package denies copy.".into(), Some(cx.w.site_origin(site)));
        return Ok(());
    }
    if matches!(value, Value::Handle(_)) {
        return Err(EvalError::not_implemented("The action `copy` with a handle operand"));
    }
    if !activation(cx.w) {
        cx.w.report("R7102", "Copy requires a gesture chain.".to_string(), Some(cx.w.site_origin(site)));
        return Ok(());
    }
    let (text, value) = match value {
        Value::Text(text) => (text.to_string(), None),
        value => {
            let Value::Text(text) = crate::eval::format_json(&value)? else { unreachable!() };
            (text.to_string(), Some(value))
        }
    };
    let Some(task) = cx.w.task.as_mut() else { return Ok(()) };
    task.effects.push(Effect::Request(Request::ClipboardWrite { text: text.clone() }));
    cx.w.requests.pending_copies.push(ClipboardEntry {
        owner: cx.w.program.owner.clone(),
        package: cx.w.program.name.clone(),
        text,
        value,
    });
    Ok(())
}

/// A paste receives private data only in its owning package and only while
/// the shell's current plain text still equals the committed JSON text.
pub(crate) fn clipboard_payload(w: &World, pasted: Option<&str>) -> Value {
    w.requests
        .clipboard
        .as_ref()
        .filter(|entry| {
            entry.owner == w.program.owner
                && entry.package == w.program.name
                && Some(entry.text.as_str()) == pasted
        })
        .and_then(|entry| entry.value.clone())
        .unwrap_or(Value::None)
}

pub(crate) fn supported(target: &NameOrHole) -> bool {
    matches!(target, NameOrHole::Name(name) if !name.starts_with("system.") || matches!(&**name,
        "system.file.open" | "system.file.save" | "system.directory.open"
        | "system.store.create" | "system.store.open" | "system.store.read"
        | "system.store.write" | "system.store.history" | "system.store.export"))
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
        record(&[("kind", Value::symbol(kind)), ("message", Value::text(message)), ("code", Value::None)]),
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

pub(crate) fn activation(w: &World) -> bool {
    matches!(
        w.task.as_ref().map(|t| t.kind),
        Some(TaskKind::Input { activation: true } | TaskKind::FollowUp { activation: true })
    )
}

fn follow_up(w: &mut World, handle: HandleRef, fields: Option<Value>) {
    let time = w.task.as_ref().map_or(w.last_time, |t| t.time);
    let kind = TaskKind::FollowUp { activation: activation(w) };
    w.requests.follow_ups.push_back(Delivery {
        handle,
        fields,
        kind,
        time,
        chunk: None,
        failure: None,
        stream_pump: false,
    });
}

fn text_argument(args: &Record, name: &str, required: bool) -> EvalResult<Option<String>> {
    match args.get(name) {
        None | Some(Value::None) if !required => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text.to_string())),
        _ => Err(EvalError::new("R7005", format!("`{name}` must be text."))),
    }
}

fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.chars().any(|c| c.is_control() || matches!(c, '\\' | ':'))
        && path.split('/').all(|part| !part.is_empty() && !part.starts_with('.'))
}

fn store_files(args: &Record) -> EvalResult<Vec<StoreFile>> {
    let Some(Value::Record(files)) = args.get("files") else {
        return Err(EvalError::new("R7005", "`files` must be a map of text or files."));
    };
    let mut size = 0usize;
    let mut result = Vec::with_capacity(files.len());
    for (path, value) in files.iter() {
        if !safe_path(path) {
            return Err(EvalError::new("R7005", "Store file paths must be safe, visible relative paths."));
        }
        let bytes = match value {
            Value::Text(text) => text.as_bytes(),
            Value::File(file) => file
                .bytes()
                .ok_or_else(|| EvalError::new("R7303", "The store file has no available bytes."))?,
            _ => return Err(EvalError::new("R7005", "`files` must contain only text or files.")),
        };
        size = size.saturating_add(path.len()).saturating_add(bytes.len());
        if size > RESPONSE_SIZE {
            return Err(EvalError::new("R7303", "The store snapshot exceeds RESPONSE_SIZE."));
        }
        result.push(StoreFile { path: path.to_string(), bytes: bytes.to_vec() });
    }
    result.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}

fn store_request(target: &str, args: &Record) -> EvalResult<(Request, bool)> {
    let operation = match target {
        "system.store.create" => StoreOperation::Create,
        "system.store.open" => StoreOperation::Open,
        "system.store.read" => StoreOperation::Read,
        "system.store.write" => StoreOperation::Write,
        "system.store.history" => StoreOperation::History,
        "system.store.export" => StoreOperation::Export,
        _ => return Err(EvalError::not_implemented("The store request")),
    };
    let create = operation == StoreOperation::Create;
    let write = operation == StoreOperation::Write;
    let store = text_argument(args, "store", !create && operation != StoreOperation::Open)?;
    let prefix = text_argument(args, "prefix", create)?;
    if let Some(prefix) = &prefix
        && (!safe_path(prefix) || prefix.contains('/'))
    {
        return Err(EvalError::new("R7005", "`prefix` must be one visible folder name."));
    }
    let revision = text_argument(args, "revision", write)?;
    let label = text_argument(args, "label", false)?;
    let files = if create || write { store_files(args)? } else { Vec::new() };
    let gesture = matches!(operation, StoreOperation::Create | StoreOperation::Open | StoreOperation::Export);
    Ok((Request::Store { id: 0, operation, store, prefix, revision, label, files }, gesture))
}

pub(crate) fn http_request(id: u64, request: crate::binding::HttpRequest) -> Request {
    Request::Http(HttpRequest {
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
        body: request.multipart.map(HttpBody::Multipart).or_else(|| request.body.map(HttpBody::Bytes)),
        credentials: request
            .credentials
            .into_iter()
            .map(|c| CredentialHeader { slot: c.slot, header: c.header, format: c.format })
            .collect(),
        cookies: request.cookies,
        stream: request.stream,
        timeout: request.timeout,
    })
}

fn failed_binding(cx: &mut Cx<'_>, id: u64, failure: Failure, site: Option<Site>) -> Value {
    let value = fields(id, "error", Value::None, failure.error_value());
    if let Some(diagnostic) = failure.diagnostic {
        let origin = site.map(|site| cx.w.site_origin(site));
        cx.w.report(diagnostic.code, diagnostic.message, origin);
    }
    value
}

/// The source backend records the actual prepared operation in its task journal.
pub(crate) fn observe(cx: &mut Cx<'_>, target: &str, arguments: &Record) -> bool {
    if cx.w.requests.system_allowed.is_none() {
        return false;
    }
    let activation = activation(cx.w);
    let Some(samples) = cx.w.requests.samples.as_mut() else { return false };
    samples.requested(super::SourceRequest {
        request: Value::path(target),
        arguments: arguments.clone(),
        activation,
    });
    true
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
    let mut failure = None;
    let mut http = None;
    let mut sample_member = None;
    let mut denial = None;
    let (result_type, request, gesture) = if !target.starts_with("system.") {
        let member =
            cx.w.requests.adapter.as_ref().and_then(|adapter| adapter.contract().member(target)).cloned();
        let result_type = member.as_ref().map_or(Type::Any, |member| member.result.clone());
        let request = if cx.w.requests.samples.is_some()
            && member.as_ref().is_some_and(|member| member.kind == MemberKind::Action)
        {
            sample_member = member;
            None
        } else {
            let built = match (cx.w.requests.adapter.as_ref(), member.as_ref()) {
                (Some(adapter), Some(member)) if member.kind == MemberKind::Action => {
                    adapter.request(target, args.entries())
                }
                _ => Err(Failure::engine("unbound", "R7302", format!("`{target}` has no action binding."))),
            };
            match built {
                Ok(request) => {
                    http = Some(Http {
                        authorization: cx
                            .w
                            .requests
                            .authorization
                            .capture(request.credentials.iter().map(|header| header.slot.as_str())),
                        member: target.clone(),
                        body: ResponseBody::new(),
                        stream: request.stream.map(crate::binding::stream::StreamBody::new),
                    });
                    Some(http_request(0, request))
                }
                Err(error) => {
                    failure = Some(error);
                    None
                }
            }
        };
        (result_type, request, false)
    } else if &**target == "system.file.open" {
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
        (Type::List(Box::new(Type::File)), Some(Request::FileOpen { id: 0, multiple, accept }), true)
    } else if &**target == "system.file.save" {
        let name = text_argument(&args, "name", true)?
            .ok_or_else(|| EvalError::new("R7005", "`name` must be text."))?;
        let content = match args.get("content") {
            None | Some(Value::None) => None,
            Some(Value::Text(text)) => Some(text.as_bytes()),
            Some(Value::File(file)) => Some(
                file.bytes()
                    .ok_or_else(|| EvalError::new("R7303", "The saved file has no available bytes."))?,
            ),
            _ => return Err(EvalError::new("R7005", "`content` must be text or a file.")),
        };
        let url = text_argument(&args, "url", false)?;
        if content.is_some() == url.is_some() {
            return Err(EvalError::new("R7005", "File save requires exactly one of `content` and `url`."));
        }
        if let Some(url) = &url
            && !cx.w.requests.adapter.as_ref().is_some_and(|adapter| adapter.allows_download(url))
        {
            denial = Some("File save requires HTTPS or loopback HTTP allowed by the media origins.");
        }
        let content = content.map(<[u8]>::to_vec);
        (Type::None, Some(Request::FileSave { id: 0, name, content, url }), true)
    } else if &**target == "system.directory.open" {
        (Type::Map(Box::new(Type::File)), Some(Request::DirectoryOpen { id: 0 }), true)
    } else {
        let (request, gesture) = store_request(target, &args)?;
        (Type::Any, Some(request), gesture)
    };
    if target.starts_with("system.") {
        observe(cx, target, &args);
    }
    if target.starts_with("system.") && cx.w.requests.system_allowed == Some(false) {
        denial = Some("The embedded package denies system requests.");
    }
    let open = cx.w.requests.active.len();
    let id = cx.w.requests.allocate_id();
    let reference = HandleRef::new(id, result_type, cx.w.requests.released.clone());
    let cell = g.cell(fields(id, "pending", Value::None, Value::None));
    let updates_progress = matches!(&request, Some(Request::FileSave { url: Some(_), .. }))
        || cx
            .w
            .requests
            .adapter
            .as_ref()
            .and_then(|adapter| adapter.contract().member(target))
            .is_some_and(|member| member.progress);
    cx.w.requests.handles.insert(
        id,
        Handle {
            reference: reference.clone(),
            cell,
            sent: false,
            references: 0,
            cells: 0,
            member: (!target.starts_with("system.")).then(|| target.clone()),
            http,
            updates_progress,
        },
    );
    cx.w.requests.active.insert(id);
    if !target.starts_with("system.") {
        cx.w.requests.invoked.push(id);
    }
    if open >= OPEN_HANDLES {
        cx.w.report(
            "R7208",
            "There are already 64 open request handles.".to_string(),
            Some(cx.w.site_origin(site)),
        );
        follow_up(cx.w, reference.clone(), Some(failed(id, "network", "The open handle limit was reached.")));
    } else if let Some(failure) = failure {
        let value = failed_binding(cx, id, failure, Some(site));
        follow_up(cx.w, reference.clone(), Some(value));
    } else if let Some(message) =
        denial.or_else(|| (gesture && !activation(cx.w)).then_some("The request requires a gesture chain."))
    {
        cx.w.report("R7102", message.to_string(), Some(cx.w.site_origin(site)));
        follow_up(cx.w, reference.clone(), Some(failed(id, "denied", message)));
    } else if let Some(member) = sample_member {
        match super::samples::prepare(cx, g, site, &member, &args, &crate::binding::PagePosition::Start) {
            Ok(plan) => {
                let progresses = plan.progresses();
                if progresses {
                    let Value::Record(mut_fields) = fields(id, "pending", Value::None, Value::None) else {
                        return Ok(Value::Handle(reference));
                    };
                    let mut initial = (*mut_fields).clone();
                    initial.insert("progress".into(), Value::Number(0.0));
                    g.write(cell, Value::record(initial));
                }
                if let Some(samples) = cx.w.requests.samples.as_mut() {
                    samples.insert(id, plan);
                }
            }
            Err(error) => {
                let failure = Failure::engine("shape", error.code, error.message);
                let value = failed_binding(cx, id, failure, Some(site));
                follow_up(cx.w, reference.clone(), Some(value));
            }
        }
    } else if let Some(task) = cx.w.task.as_mut() {
        let request =
            request.ok_or_else(|| EvalError::new("R7301", "The request has no prepared operation."))?;
        let request = match request {
            Request::FileOpen { multiple, accept, .. } => Request::FileOpen { id, multiple, accept },
            Request::FileSave { name, content, url, .. } => Request::FileSave { id, name, content, url },
            Request::DirectoryOpen { .. } => Request::DirectoryOpen { id },
            Request::Store { operation, store, prefix, revision, label, files, .. } => {
                Request::Store { id, operation, store, prefix, revision, label, files }
            }
            Request::Http(mut request) => {
                request.id = id;
                Request::Http(request)
            }
            _ => return Err(EvalError::new("R7301", "The prepared request operation is not supported.")),
        };
        task.effects.push(Effect::Request(request));
    }
    Ok(Value::Handle(reference))
}

/// Exact native handle fields and immutable file custody for one replacement.
/// Timers, transports, subscriptions and graph nodes are not carried over.
pub(crate) struct ReloadResources {
    handles: Vec<(HandleRef, Value)>,
    released: Rc<RefCell<BTreeSet<u64>>>,
    files: BTreeMap<u64, WeakFileRef>,
    released_files: Rc<RefCell<BTreeSet<u64>>>,
}

impl ReloadResources {
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let mut bytes = self.handles.capacity() * size_of::<(HandleRef, Value)>()
            + Count::Most.map(self.files.len(), size_of::<u64>(), size_of::<WeakFileRef>());
        for (reference, fields) in &self.handles {
            bytes += reference.retained_heap_bytes(seen, Count::Most) + fields.heap_bytes(seen);
        }
        for released in [&self.released, &self.released_files] {
            if seen.insert(Rc::as_ptr(released) as usize) {
                bytes += 2 * size_of::<usize>()
                    + size_of::<RefCell<BTreeSet<u64>>>()
                    + Count::Most.set(released.borrow().len(), size_of::<u64>());
            }
        }
        bytes
    }
}

impl Requests {
    pub(crate) fn reload_resources(
        &self,
        g: &G,
        program: &Rc<crate::compile::Program>,
    ) -> Result<ReloadResources, Vec<crate::diag::Diagnostic>> {
        let mut handles = Vec::with_capacity(self.handles.len());
        for handle in self.handles.values() {
            let Some(before) = g.stored_cell(handle.cell) else {
                return Err(vec![crate::diag::Diagnostic::new(
                    "R7011",
                    "An actual handle has no stored native state.",
                )]);
            };
            handle.reference.retain_types(program);
            before.retain_reference_types(program);
            let fields = if terminal(before) {
                before.clone()
            } else {
                cancelled_fields(&handle.reference, before, &program.types)
            };
            handles.push((handle.reference.clone(), fields));
        }
        Ok(ReloadResources {
            handles,
            released: self.released.clone(),
            files: self.files.clone(),
            released_files: self.released_files.clone(),
        })
    }

    pub(crate) fn install_reload_resources(&mut self, g: &mut G, resources: ReloadResources) {
        let ReloadResources { handles, released, files, released_files } = resources;
        self.released = released;
        self.files = files;
        self.released_files = released_files;
        for (reference, fields) in handles {
            self.handles.insert(
                reference.id(),
                Handle {
                    reference,
                    cell: g.cell(fields),
                    sent: false,
                    references: 0,
                    cells: 0,
                    http: None,
                    updates_progress: false,
                    member: None,
                },
            );
        }
    }
}

fn cancelled_fields(reference: &HandleRef, before: &Value, types: &crate::compile::ProgramTypes) -> Value {
    let mut cancelled = fields(reference.id(), "cancelled", Value::None, Value::None);
    if let (Value::Record(out), Value::Record(before)) = (&cancelled, before)
        && matches!(types.unfold(reference.result_type()), Type::Stream(_))
    {
        let mut out = (**out).clone();
        out.insert("last".into(), before.get("last").cloned().unwrap_or(Value::None));
        cancelled = Value::record(out);
    }
    cancelled
}

pub(crate) fn timer_handle(cx: &mut Cx<'_>, g: &mut G, repeating: bool) -> HandleRef {
    let id = cx.w.requests.allocate_id();
    let reference = HandleRef::new(id, Type::None, cx.w.requests.released.clone());
    let cell = g.cell(fields(id, if repeating { "streaming" } else { "pending" }, Value::None, Value::None));
    cx.w.requests.handles.insert(
        id,
        Handle {
            reference: reference.clone(),
            cell,
            sent: false,
            references: 0,
            cells: 0,
            http: None,
            updates_progress: false,
            member: None,
        },
    );
    reference
}

pub(crate) fn timer_status(cx: &mut Cx<'_>, g: &mut G, reference: &HandleRef, status: &str, kept: bool) {
    let Some(handle) =
        cx.w.requests.handles.get(&reference.id()).filter(|handle| handle.reference == *reference)
    else {
        return;
    };
    let cell = handle.cell;
    let value = fields(reference.id(), status, Value::None, Value::None);
    if kept {
        super::transaction::write_kept(cx.w, g, cell, value);
    } else {
        g.write(cell, value);
    }
    follow_up(cx.w, reference.clone(), None);
}

pub(crate) fn cancel(cx: &mut Cx<'_>, g: &mut G, value: Value) -> EvalResult<()> {
    let reference = match value {
        Value::None => return Ok(()),
        Value::Handle(reference) => reference,
        _ => return Err(EvalError::new("R7006", "`cancel` needs a handle.")),
    };
    if super::clocks::cancel(cx, g, &reference) {
        return Ok(());
    }
    let Some(handle) = cx.w.requests.handles.get(&reference.id()).filter(|h| h.reference == reference) else {
        return Ok(());
    };
    let cell = handle.cell;
    let http = handle.http.is_some();
    if terminal(&cx.read(g, cell)?) {
        return Ok(());
    }
    if let Some(samples) = cx.w.requests.samples.as_mut() {
        samples.cancel(reference.id());
    }
    let before = cx.read(g, cell)?;
    let cancelled = cancelled_fields(&reference, &before, &cx.w.program.types);
    g.write(cell, cancelled);
    cx.w.requests.active.remove(&reference.id());
    cx.w.requests.cancelled.push(reference.id());
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.push(Effect::Request(if http {
            Request::HttpCancel { id: reference.id() }
        } else {
            Request::RequestCancel { id: reference.id() }
        }));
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
        Effect::Request(
            Request::FileOpen { id, .. }
            | Request::FileSave { id, .. }
            | Request::DirectoryOpen { id }
            | Request::Store { id, .. },
        ) => {
            let Some(handle) = cx.w.requests.handles.get(id) else { return false };
            let cell = handle.cell;
            let send = !cx.read(g, cell).is_ok_and(|value| terminal(&value));
            if send && let Some(handle) = cx.w.requests.handles.get_mut(id) {
                handle.sent = true;
            }
            send
        }
        Effect::Request(Request::Http(request)) if cx.w.requests.sources.owns(request.id) => {
            cx.w.requests.sources.sent(request.id)
        }
        Effect::Request(Request::Http(request)) => {
            let Some(handle) = cx.w.requests.handles.get(&request.id) else { return false };
            let cell = handle.cell;
            let send = !cx.read(g, cell).is_ok_and(|value| terminal(&value));
            if send && let Some(handle) = cx.w.requests.handles.get_mut(&request.id) {
                handle.sent = true;
            }
            send
        }
        Effect::Request(Request::ImageFetch { id, .. }) => super::images::send(cx, *id),
        Effect::Request(Request::HttpCancel { id }) => {
            cx.w.requests.sources.cancelled(*id)
                || super::images::cancel(cx, *id)
                || cx.w.requests.handles.get(id).is_some_and(|h| h.sent)
        }
        Effect::Request(Request::RequestCancel { id }) => {
            cx.w.requests.sources.cancelled(*id) || cx.w.requests.handles.get(id).is_some_and(|h| h.sent)
        }
        _ => true,
    });
    task.effects.extend(committed);
    cx.w.task = Some(task);
    for entry in cx.w.requests.pending_copies.drain(..) {
        cx.w.requests.clipboard = Some(entry);
    }
    cx.w.requests.sources.commit();
    if let Some(samples) = cx.w.requests.samples.as_mut() {
        samples.commit();
    }
    for id in cx.w.requests.cancelled.drain(..) {
        if let Some(handle) = cx.w.requests.handles.get_mut(&id) {
            handle.http = None;
        }
    }
}

/// Uses the same immutable grant identity for input files and request results.
fn file_value(
    file: &desen_frame::File,
    files: &mut BTreeMap<u64, WeakFileRef>,
    released: &Rc<RefCell<BTreeSet<u64>>>,
) -> EvalResult<Value> {
    if file.bytes.as_ref().is_some_and(|bytes| bytes.len() as u64 != file.size) {
        return Err(EvalError::new("R7303", "The selected file size does not match its bytes."));
    }
    let reference = match files.get(&file.reference).and_then(WeakFileRef::upgrade) {
        Some(reference) => {
            let same_name = crate::unicode::nfc(&file.name);
            let same_type = crate::unicode::nfc(&file.mime_type);
            if reference.name() != same_name
                || reference.mime_type() != same_type
                || reference.size() != file.size
                || reference.bytes() != file.bytes.as_deref()
            {
                return Err(EvalError::new("R7303", "The shell changed an existing file reference."));
            }
            reference
        }
        None => match &file.bytes {
            Some(bytes) => FileRef::from_shell(
                &file.name,
                &file.mime_type,
                bytes.clone(),
                file.reference,
                released.clone(),
            ),
            None => FileRef::from_shell_metadata(
                &file.name,
                &file.mime_type,
                file.size,
                None,
                file.reference,
                released.clone(),
            ),
        },
    };
    files.insert(file.reference, reference.downgrade());
    Ok(Value::File(reference))
}

/// The files carried by the input itself (schema/03 M4), with the normal
/// collection/content bounds and the existing shell-grant ledger.
pub(crate) fn input_files(w: &mut World, files: &[desen_frame::File]) -> EvalResult<Value> {
    if files.len() > 1_000_000 {
        return Err(EvalError::new("R7007", "The input has too many files."));
    }
    let mut bytes = 0usize;
    let values = files
        .iter()
        .map(|file| {
            bytes = bytes.saturating_add(file.bytes.as_ref().map_or(0, Vec::len));
            if bytes > RESPONSE_SIZE {
                return Err(EvalError::new("R7303", "The input files exceed RESPONSE_SIZE."));
            }
            file_value(file, &mut w.requests.files, &w.requests.released_files)
        })
        .collect::<EvalResult<_>>()?;
    Ok(Value::list(values))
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
        ReplyValue::File(file) => file_value(file, files, released)?,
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

/// Applies a shell reply in the caller's data task. Download progress is
/// live; a terminal result delivers once and ignores subsequent replies.
pub(crate) fn data(cx: &mut Cx<'_>, g: &mut G, reply: &DataReply) {
    if super::media::response(cx, g, reply) {
        return;
    }
    let Some(handle) = cx.w.requests.handles.get(&reply.request) else { return };
    let (reference, cell, sent, updates_progress) =
        (handle.reference.clone(), handle.cell, handle.sent, handle.updates_progress);
    if handle.http.is_some() || !sent || cx.read(g, cell).is_ok_and(|value| terminal(&value)) {
        return;
    }
    let value = match &reply.part {
        DataPart::Update { value } => {
            if updates_progress
                && let ReplyValue::Record(update) = value
                && let Some((_, ReplyValue::Number(value))) = update.iter().find(|(key, _)| key == "progress")
                && value.is_finite()
                && (0.0..=1.0).contains(value)
                && let Ok(Value::Record(fields)) = cx.read(g, cell)
            {
                let mut fields = (*fields).clone();
                fields.insert("progress".into(), Value::Number(*value));
                g.write(cell, Value::record(fields));
            }
            return;
        }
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
                DataErrorKind::Conflict => "conflict",
            },
            message,
        ),
        DataPart::Cancelled => fields(reply.request, "cancelled", Value::None, Value::None),
    };
    terminal_delivery(cx, g, reply.request, cell, reference, value);
}

fn terminal_delivery(cx: &mut Cx<'_>, g: &mut G, id: u64, cell: NodeId, reference: HandleRef, value: Value) {
    let success =
        matches!(&value, Value::Record(fields) if fields.get("status") == Some(&Value::symbol("success")));
    if success {
        g.write(cell, value);
        if let Some(txn) = cx.w.txn.as_mut() {
            txn.data = Some(id);
        }
        if cx.w.requests.active.remove(&id) {
            cx.w.requests.cancelled.push(id);
        }
    } else {
        // Payload-free terminal facts survive a subscriber rollback.
        super::transaction::write_kept(cx.w, g, cell, value);
        cx.w.requests.active.remove(&id);
    }
    cx.w.requests.dirty_results.insert(id);
    deliver(cx, g, &reference);
}

/// Applies one HTTP response part; ids are the shared request handle ids.
pub(crate) fn response(cx: &mut Cx<'_>, g: &mut G, response: &Response) {
    if super::sources::response(cx, g, response) {
        return;
    }
    if super::images::response(cx, g, response) {
        return;
    }
    let id = response.request;
    let Some(handle) = cx.w.requests.handles.get(&id) else { return };
    let (reference, cell, sent) = (handle.reference.clone(), handle.cell, handle.sent);
    if handle.http.is_none() || !sent || cx.read(g, cell).is_ok_and(|value| terminal(&value)) {
        return;
    }
    let current =
        cx.w.requests
            .handles
            .get(&id)
            .and_then(|handle| handle.http.as_ref())
            .is_some_and(|http| cx.w.requests.authorization.current(&http.authorization));
    if !current {
        if let Some(handle) = cx.w.requests.handles.get_mut(&id) {
            handle.http.take();
        }
        if let Some(task) = cx.w.task.as_mut() {
            task.effects.push(Effect::Request(Request::HttpCancel { id }));
        }
        let mut failure = fields(id, "error", Value::None, Failure::network().error_value());
        if matches!(cx.w.program.types.unfold(reference.result_type()), Type::Stream(_))
            && let (Value::Record(out), Ok(Value::Record(before))) = (&failure, cx.read(g, cell))
        {
            let mut out = (**out).clone();
            out.insert("last".into(), before.get("last").cloned().unwrap_or(Value::None));
            failure = Value::record(out);
        }
        terminal_delivery(cx, g, id, cell, reference, failure);
        return;
    }
    let streaming =
        cx.w.requests
            .handles
            .get(&id)
            .and_then(|h| h.http.as_ref())
            .is_some_and(|http| http.stream.is_some());
    if streaming {
        stream_response(cx, g, id, response);
        return;
    }
    let result = match &response.part {
        ResponsePart::Head { status, .. } => {
            if let Some(http) = cx.w.requests.handles.get_mut(&id).and_then(|handle| handle.http.as_mut()) {
                http.body.head(*status);
            }
            return;
        }
        ResponsePart::Chunk { bytes } => {
            if let Some(http) = cx.w.requests.handles.get_mut(&id).and_then(|handle| handle.http.as_mut()) {
                http.body.chunk(bytes);
            }
            return;
        }
        ResponsePart::Progress { value } => {
            if value.is_finite()
                && (0.0..=1.0).contains(value)
                && let Ok(Value::Record(fields)) = cx.read(g, cell)
            {
                let mut fields = (*fields).clone();
                fields.insert("progress".into(), Value::Number(*value));
                g.write(cell, Value::record(fields));
            }
            return;
        }
        ResponsePart::End => {
            let Some(http) = cx.w.requests.handles.get_mut(&id).and_then(|handle| handle.http.take()) else {
                return;
            };
            let credentials =
                cx.w.requests
                    .adapter
                    .as_ref()
                    .map_or_else(Vec::new, |adapter| adapter.credential_requests(&http.member, &http.body));
            for request in credentials {
                super::transaction::keep_request(cx.w, request);
            }
            cx.w.requests
                .adapter
                .as_ref()
                .ok_or_else(Failure::network)
                .and_then(|adapter| adapter.finish(&http.member, &http.body))
        }
        ResponsePart::Error { .. } => {
            if let Some(handle) = cx.w.requests.handles.get_mut(&id) {
                handle.http.take();
            }
            Err(Failure::network())
        }
    };
    let value = match result {
        Ok(value) => fields(id, "success", value, Value::None),
        Err(failure) => failed_binding(cx, id, failure, None),
    };
    terminal_delivery(cx, g, id, cell, reference, value);
}

/// Parsing happens on transport receipt; each logical chunk is delivered
/// in its own native Data task before the next queued external message.
fn stream_response(cx: &mut Cx<'_>, g: &mut G, id: u64, response: &Response) {
    let Some(handle) = cx.w.requests.handles.get(&id) else { return };
    let reference = handle.reference.clone();
    let cell = handle.cell;
    let Some(http) = handle.http.as_ref() else { return };
    let member = http.member.clone();
    let success = http.body.status().is_some_and(|status| {
        cx.w.requests.adapter.as_ref().is_some_and(|adapter| adapter.stream_head(&member, status).is_ok())
    });
    let failure = match &response.part {
        ResponsePart::Head { status, .. } => {
            if let Some(http) = cx.w.requests.handles.get_mut(&id).and_then(|h| h.http.as_mut()) {
                http.body.head(*status);
            }
            if *status == 101
                && let Ok(Value::Record(fields)) = cx.read(g, cell)
            {
                let mut fields = (*fields).clone();
                fields.insert("status".into(), Value::symbol("streaming"));
                g.write(cell, Value::record(fields));
            }
            return;
        }
        ResponsePart::Chunk { bytes } => {
            let Some(http) = cx.w.requests.handles.get_mut(&id).and_then(|h| h.http.as_mut()) else { return };
            if success {
                if let Some(stream) = http.stream.as_mut() {
                    stream.push(bytes);
                }
                None
            } else {
                http.body.chunk(bytes);
                return;
            }
        }
        ResponsePart::Progress { .. } => return,
        ResponsePart::Error { .. } => Some(Failure::network()),
        ResponsePart::End if !success => Some(
            cx.w.requests
                .handles
                .get(&id)
                .and_then(|h| h.http.as_ref())
                .and_then(|http| {
                    cx.w.requests.adapter.as_ref().map(|adapter| adapter.finish(&member, &http.body))
                })
                .and_then(Result::err)
                .unwrap_or_else(Failure::network),
        ),
        ResponsePart::End => {
            if let Some(stream) =
                cx.w.requests
                    .handles
                    .get_mut(&id)
                    .and_then(|h| h.http.as_mut())
                    .and_then(|http| http.stream.as_mut())
            {
                stream.end();
            }
            None
        }
    };
    let time = cx.w.task.as_ref().map_or(cx.w.last_time, |task| task.time);
    let stream_pump = failure.is_none();
    cx.w.requests.follow_ups.push_back(Delivery {
        handle: reference,
        fields: None,
        kind: TaskKind::Data,
        time,
        chunk: None,
        failure,
        stream_pump,
    });
}

fn deliver_chunk(cx: &mut Cx<'_>, g: &mut G, reference: &HandleRef, value: Value) {
    let payload = Payload::record(value);
    for thing in cx.w.pre_order() {
        let Some(t) = cx.w.thing(thing) else { continue };
        let layers = [(LayerKind::Template, t.template), (LayerKind::Own, Some(t.def))];
        for (layer, def) in layers {
            let lines =
                def.and_then(|d| cx.w.program.def(d)).map_or_else(Vec::new, |d| d.layer.handlers.clone());
            for line in lines {
                let HandlerKind::Handle { path: "network.stream", ref name } = line.kind else { continue };
                let site = Site::Thing(thing, layer);
                let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
                if scope.var(name).is_ok_and(|value| value == Value::Handle(reference.clone())) {
                    dispatch::run_value(scope.cx, scope.g, site, &line.value, Some(&payload));
                }
            }
        }
    }
    dispatch::drain(cx, g);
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
                let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
                if scope.var(name).is_ok_and(|value| value == Value::Handle(reference.clone())) {
                    dispatch::run_value(scope.cx, scope.g, site, &line.value, Some(&payload));
                }
            }
        }
    }
    dispatch::drain(cx, g);
    let members = cx
        .w
        .requests
        .handles
        .get(&reference.id())
        .and_then(|h| h.member.as_ref())
        .and_then(|member| cx.w.requests.adapter.as_ref().map(|adapter| adapter.refreshes(member).to_vec()))
        .unwrap_or_default();
    super::sources::refresh(cx, g, &members);
}

pub(crate) fn next(w: &mut World) -> Option<Delivery> {
    use crate::binding::stream::Framed;
    loop {
        // Immediate handle follow-ups caused by the preceding chunk
        // settle before its next encoded stream chunk becomes a Data task.
        let at = w.requests.follow_ups.iter().position(|delivery| !delivery.stream_pump).unwrap_or(0);
        let mut delivery = w.requests.follow_ups.remove(at)?;
        if !delivery.stream_pump {
            return Some(delivery);
        }
        let id = delivery.handle.id();
        if !w.requests.active.contains(&id) {
            continue;
        }
        let Some(http) = w.requests.handles.get_mut(&id).and_then(|handle| handle.http.as_mut()) else {
            continue;
        };
        let Some(stream) = http.stream.as_mut() else { continue };
        let member = http.member.clone();
        let frame = stream.next();
        let complete = stream.complete();
        match frame {
            Some(frame) => {
                let result = match frame {
                    Ok(Framed::Chunk(bytes)) => w
                        .requests
                        .adapter
                        .as_ref()
                        .ok_or_else(Failure::network)
                        .and_then(|adapter| adapter.stream_chunk(&member, &bytes)),
                    Ok(Framed::Error(bytes)) => Err(Failure::stream_error(&bytes)),
                    Err(failure) => Err(failure),
                };
                delivery.stream_pump = false;
                match result {
                    Ok(value) => {
                        w.requests.follow_ups.push_front(Delivery {
                            handle: delivery.handle.clone(),
                            fields: None,
                            kind: TaskKind::Data,
                            time: delivery.time,
                            chunk: None,
                            failure: None,
                            stream_pump: true,
                        });
                        delivery.chunk = Some(value);
                    }
                    Err(failure) => delivery.failure = Some(failure),
                }
                return Some(delivery);
            }
            None if complete => {
                delivery.stream_pump = false;
                delivery.fields = Some(fields(id, "success", Value::None, Value::None));
                return Some(delivery);
            }
            None => {} // A fragmented event needs its next transport part.
        }
    }
}

pub(crate) fn begin_delivery(cx: &mut Cx<'_>, g: &mut G, delivery: Delivery) {
    super::task::begin(cx, g, delivery.kind, delivery.time);
    let Some(handle) = cx.w.requests.handles.get(&delivery.handle.id()) else { return };
    if let Some(chunk) = delivery.chunk {
        let cell = handle.cell;
        if terminal(&cx.read(g, cell).unwrap_or(Value::None)) {
            return;
        }
        if let Ok(Value::Record(fields)) = cx.read(g, cell) {
            let mut fields = (*fields).clone();
            fields.insert("status".into(), Value::symbol("streaming"));
            fields.insert("last".into(), chunk.clone());
            g.write(cell, Value::record(fields));
            cx.w.requests.dirty_results.insert(delivery.handle.id());
            if let Some(txn) = cx.w.txn.as_mut() {
                txn.data = Some(delivery.handle.id());
            }
            deliver_chunk(cx, g, &delivery.handle, chunk);
        }
        return;
    }
    let cell = handle.cell;
    if delivery.failure.is_some() && terminal(&cx.read(g, cell).unwrap_or(Value::None)) {
        return;
    }
    let fields = delivery
        .failure
        .map(|failure| failed_binding(cx, delivery.handle.id(), failure, None))
        .or(delivery.fields);
    if let Some(mut fields) = fields {
        if terminal(&cx.read(g, cell).unwrap_or(Value::None)) {
            return;
        }
        if matches!(cx.w.program.types.unfold(delivery.handle.result_type()), Type::Stream(_))
            && let (Value::Record(out), Ok(Value::Record(before))) = (&fields, cx.read(g, cell))
        {
            let mut out = (**out).clone();
            out.insert("last".into(), before.get("last").cloned().unwrap_or(Value::None));
            fields = Value::record(out);
        }
        if matches!(&fields, Value::Record(fields) if fields.get("status") == Some(&Value::symbol("error")))
            && cx
                .w
                .requests
                .handles
                .get(&delivery.handle.id())
                .and_then(|h| h.http.as_ref())
                .is_some_and(|http| http.stream.is_some())
            && let Some(task) = cx.w.task.as_mut()
        {
            task.effects.push(Effect::Request(Request::HttpCancel { id: delivery.handle.id() }));
        }
        // These follow-ups carry failures with no payload. Keep the
        // terminal fact even if a subscriber's writes roll back.
        super::transaction::write_kept(cx.w, g, cell, fields);
        cx.w.requests.dirty_results.insert(delivery.handle.id());
        cx.w.requests.active.remove(&delivery.handle.id());
        if let Some(handle) = cx.w.requests.handles.get_mut(&delivery.handle.id()) {
            handle.http = None;
        }
    }
    deliver(cx, g, &delivery.handle);
}

pub(crate) fn sample_event(cx: &mut Cx<'_>, g: &mut G, request: u64, event: super::samples::Event) {
    let Some(handle) = cx.w.requests.handles.get(&request) else { return };
    let reference = handle.reference.clone();
    let cell = handle.cell;
    let progress = handle.updates_progress;
    if terminal(&cx.read(g, cell).unwrap_or(Value::None)) {
        return;
    }
    match event {
        super::samples::Event::Chunk(value) => {
            if let Ok(Value::Record(fields)) = cx.read(g, cell) {
                let mut fields = (*fields).clone();
                fields.insert("status".into(), Value::symbol("streaming"));
                fields.insert("last".into(), value.clone());
                g.write(cell, Value::record(fields));
                cx.w.requests.dirty_results.insert(request);
                if let Some(txn) = cx.w.txn.as_mut() {
                    txn.data = Some(request);
                }
                deliver_chunk(cx, g, &reference, value);
            }
        }
        super::samples::Event::Streaming => {
            if let Ok(Value::Record(fields)) = cx.read(g, cell) {
                let mut fields = (*fields).clone();
                fields.insert("status".into(), Value::symbol("streaming"));
                g.write(cell, Value::record(fields));
            }
        }
        super::samples::Event::Progress(value) if progress => {
            if let Ok(Value::Record(fields)) = cx.read(g, cell) {
                let mut fields = (*fields).clone();
                fields.insert("progress".into(), Value::Number(value));
                super::transaction::write_kept(cx.w, g, cell, Value::record(fields));
            }
        }
        super::samples::Event::Complete { status, result, error } => {
            let Value::Record(out) = fields(request, status, result, error) else { return };
            let mut out = (*out).clone();
            if progress {
                out.insert("progress".into(), Value::Number(1.0));
            }
            if matches!(cx.w.program.types.unfold(reference.result_type()), Type::Stream(_))
                && let Ok(Value::Record(before)) = cx.read(g, cell)
            {
                out.insert("last".into(), before.get("last").cloned().unwrap_or(Value::None));
            }
            terminal_delivery(cx, g, request, cell, reference, Value::record(out));
        }
        _ => {}
    }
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
        let (cell, old, result_type) =
            (handle.cell, handle.cells, program.types.unfold(handle.reference.result_type()));
        let cells = if references == 0 {
            0
        } else if unchanged {
            old
        } else if let Ok(Value::Record(fields)) = cx.read(g, cell) {
            let result = fields.get("result").unwrap_or(&Value::None);
            let last = fields.get("last").unwrap_or(&Value::None);
            super::transaction::count_value(&program.types, result, &result_type).saturating_add(
                super::transaction::count_value(
                    &program.types,
                    last,
                    match &result_type {
                        Type::Stream(inner) => inner,
                        _ => &Type::None,
                    },
                ),
            )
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

    /// 08 §9.1: the requests a world holds, empty as a canvas leaves them,
    /// weigh at least the allocations their shared release sets take.
    #[test]
    fn requests_weigh_at_least_what_they_allocate() {
        let before = desen_counting_allocator::held();
        let requests = Requests::default();
        let bytes = usize::try_from(desen_counting_allocator::held() - before).unwrap_or(0);
        assert!(bytes > 0, "the requests allocated nothing");
        assert!(
            requests.heap_bytes() >= bytes,
            "the requests weigh {} and hold {bytes}",
            requests.heap_bytes()
        );
    }

    #[test]
    fn store_snapshot_rejects_unsafe_paths_and_size_before_sending() {
        for path in
            ["../escape", "/absolute", "a//b", "a/./b", ".hidden", "a/..", "C:drive", "a\\b", "nul\0file"]
        {
            let files = record(&[(path, Value::text("bytes"))]);
            let Value::Record(args) = record(&[("files", files)]) else { panic!() };
            assert!(store_files(&args).is_err(), "{path:?}");
        }
        let Value::Record(args) = record(&[(
            "files",
            record(&[("a", Value::File(FileRef::new("a", "", vec![0; RESPONSE_SIZE])))]),
        )]) else {
            panic!()
        };
        assert_eq!(store_files(&args).unwrap_err().code, "R7303");
        let Value::Record(args) = record(&[("prefix", Value::text("a/b")), ("files", record(&[]))]) else {
            panic!()
        };
        assert_eq!(store_request("system.store.create", &args).unwrap_err().code, "R7005");
    }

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

#[cfg(test)]
impl Requests {
    pub(super) fn oracle_local_handle(&self, h: &HandleRef) -> Option<bool> {
        h.oracle_belongs_to(&self.released)
            .then(|| self.handles.get(&h.id()).is_some_and(|r| r.reference == *h))
    }
    pub(super) fn oracle_cell_handle(&self, cell: NodeId) -> Option<u64> {
        self.handles.iter().find_map(|(&id, h)| (h.cell == cell).then_some(id))
    }
    pub(super) fn oracle_snapshot<'a>(&'a self, o: &super::oracle::Observer<'a>) -> super::OracleValue {
        use super::oracle::*;
        fn clipboard<'a>(c: &'a ClipboardEntry, o: &super::oracle::Observer<'a>) -> OracleValue {
            record([
                ("owner", text(&c.owner)),
                ("package", text(&c.package)),
                ("text", text(&c.text)),
                ("value", optional(c.value.as_ref(), |v| o.value(v))),
            ])
        }
        fn failure(f: &Failure) -> OracleValue {
            record([
                ("kind", text(&f.kind)),
                ("message", text(&f.message)),
                ("code", optional(f.code, |n| uint(u64::from(n)))),
                ("diagnostic", optional(f.diagnostic.as_ref(), |d| text(&format!("{d:?}")))),
            ])
        }
        record([
            ("next", uint(self.next_id)),
            ("frame_cursor", optional(self.frame_ids.as_ref(), |i| uint(i.oracle_cursor()))),
            (
                "handles",
                sequence(self.handles.iter().map(|(&id, h)| {
                    record([
                        ("id", uint(id)),
                        ("type", text(&h.reference.result_type().to_string())),
                        ("result", o.cell(h.cell)),
                        ("sent", boolean(h.sent)),
                        ("references", uint(h.references)),
                        ("cells", uint(h.cells)),
                        ("updates_progress", boolean(h.updates_progress)),
                        ("member", optional(h.member.as_deref(), text)),
                        (
                            "http",
                            optional(h.http.as_ref(), |http| {
                                record([
                                    ("authorization", http.authorization.oracle_snapshot()),
                                    ("member", text(&http.member)),
                                    ("body", http.body.oracle_snapshot()),
                                    ("stream", optional(http.stream.as_ref(), |s| s.oracle_snapshot())),
                                ])
                            }),
                        ),
                    ])
                })),
            ),
            (
                "files",
                sequence(
                    self.files
                        .iter()
                        .map(|(&id, file)| record([("id", uint(id)), ("reference", o.weak_file(file))])),
                ),
            ),
            ("active", sequence(self.active.iter().map(|&id| uint(id)))),
            ("cancelled", sequence(self.cancelled.iter().map(|&id| uint(id)))),
            ("dirty_results", sequence(self.dirty_results.iter().map(|&id| uint(id)))),
            ("released", sequence(self.released.borrow().iter().map(|&id| uint(id)))),
            ("released_files", sequence(self.released_files.borrow().iter().map(|&id| uint(id)))),
            (
                "follow_ups",
                sequence(self.follow_ups.iter().map(|d| {
                    record([
                        ("handle", o.handle(&d.handle)),
                        ("fields", optional(d.fields.as_ref(), |v| o.value(v))),
                        (
                            "kind",
                            text(match d.kind {
                                TaskKind::Launch => "launch",
                                TaskKind::Input { activation: true } => "input-active",
                                TaskKind::Input { activation: false } => "input-inactive",
                                TaskKind::FollowUp { activation: true } => "follow-up-active",
                                TaskKind::FollowUp { activation: false } => "follow-up-inactive",
                                TaskKind::Environment => "environment",
                                TaskKind::Data => "data",
                                TaskKind::Layout => "layout",
                                TaskKind::Clock => "clock",
                            }),
                        ),
                        ("time", real(d.time)),
                        ("chunk", optional(d.chunk.as_ref(), |v| o.value(v))),
                        ("failure", optional(d.failure.as_ref(), failure)),
                        ("stream_pump", boolean(d.stream_pump)),
                    ])
                })),
            ),
            ("adapter", optional(self.adapter.as_ref(), |a| a.oracle_snapshot())),
            ("system_allowed", optional(self.system_allowed, boolean)),
            ("clipboard", optional(self.clipboard.as_ref(), |c| clipboard(c, o))),
            ("pending_copies", sequence(self.pending_copies.iter().map(|c| clipboard(c, o)))),
            ("invoked", sequence(self.invoked.iter().map(|&id| uint(id)))),
            ("authorization", self.authorization.oracle_snapshot()),
            ("forwarded", self.forwarded.oracle_snapshot(o)),
            ("forwarded_media", optional(self.forwarded_media.as_ref(), |media| media.oracle_snapshot(o))),
            ("sources", self.sources.oracle_snapshot(o)),
            ("samples", optional(self.samples.as_ref(), |s| s.oracle_snapshot(o))),
        ])
    }
}
