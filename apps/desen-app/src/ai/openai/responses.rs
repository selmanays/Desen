use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use super::network::{self, Request};
use super::{ChatGpt, Failure, FailureKind, Json, Provider, Transport, fail, object, parse, text, text_at};
use crate::ai::{EditorLease, Generation, ProviderEvent};

const NAMESPACE: &str = "desen";
const TOOL: &str = desen_agent::tool::NAME;
/// How this transport frames the shared tool's input.
const RAW_INPUT: &str =
    "The tool input is one complete raw API v1 JSON request object, without a wrapper or code fence.";

struct Cancellation {
    job: Arc<AtomicBool>,
    auth: Arc<AtomicBool>,
    auth_deadline: Instant,
    editor: EditorLease,
}

const SHAPE_EVENTS: [&str; 20] = [
    "response.created",
    "response.in_progress",
    "response.queued",
    "response.output_item.added",
    "response.output_item.done",
    "response.function_call_arguments.delta",
    "response.function_call_arguments.done",
    "response.custom_tool_call_input.delta",
    "response.custom_tool_call_input.done",
    "response.content_part.added",
    "response.content_part.done",
    "response.output_text.delta",
    "response.output_text.done",
    "response.refusal.delta",
    "response.refusal.done",
    "response.completed",
    "response.failed",
    "response.incomplete",
    "error",
    "other",
];
const SHAPE_ITEMS: [&str; 5] = ["function_call", "custom_tool_call", "message", "reasoning", "other"];
const SHAPE_CONTENT: [&str; 4] = ["output_text", "refusal", "reasoning_text", "other"];

struct ResponseShape {
    events: [usize; SHAPE_EVENTS.len()],
    done_items: [usize; SHAPE_ITEMS.len()],
    done_refusal: bool,
    output_shape: &'static str,
    terminal_items: [usize; SHAPE_ITEMS.len()],
    terminal_content: [usize; SHAPE_CONTENT.len()],
    terminal_refusal: bool,
    terminal_choice: &'static str,
    resource_limit: Option<Json>,
    logged: bool,
}

impl Default for ResponseShape {
    fn default() -> Self {
        Self {
            events: [0; SHAPE_EVENTS.len()],
            done_items: [0; SHAPE_ITEMS.len()],
            done_refusal: false,
            output_shape: "unseen",
            terminal_items: [0; SHAPE_ITEMS.len()],
            terminal_content: [0; SHAPE_CONTENT.len()],
            terminal_refusal: false,
            terminal_choice: "missing",
            resource_limit: None,
            logged: false,
        }
    }
}

impl ResponseShape {
    fn observe(&mut self, event: &Json) {
        let kind = shape_text(event.get("type"));
        shape_count(&SHAPE_EVENTS, &mut self.events, kind);
        match kind {
            "response.output_item.done" => {
                let item = event.get("item");
                shape_count(
                    &SHAPE_ITEMS,
                    &mut self.done_items,
                    shape_text(item.and_then(|item| item.get("type"))),
                );
                self.done_refusal |= item.is_some_and(shape_refusal);
            }
            "response.refusal.delta" | "response.refusal.done" => self.done_refusal = true,
            "response.completed" | "response.failed" | "response.incomplete" | "error" => {
                self.terminal(event.get("response"));
            }
            _ => {}
        }
    }

    fn terminal(&mut self, response: Option<&Json>) {
        let Some(response) = response else {
            self.output_shape = "missing";
            return;
        };
        self.terminal_choice = match response.get("tool_choice") {
            None => "missing",
            Some(Json::String(value)) => match value.as_str() {
                "auto" => "auto",
                "required" => "required",
                "none" => "none",
                _ => "other",
            },
            Some(value) if shape_text(value.get("type")) == "function" => "function",
            _ => "other",
        };
        self.output_shape = match response.get("output") {
            None => "missing",
            Some(Json::Null) => "null",
            Some(Json::Array(items)) => {
                for item in items {
                    shape_count(&SHAPE_ITEMS, &mut self.terminal_items, shape_text(item.get("type")));
                    if let Some(Json::Array(content)) = item.get("content") {
                        for part in content {
                            let kind = shape_text(part.get("type"));
                            shape_count(&SHAPE_CONTENT, &mut self.terminal_content, kind);
                            self.terminal_refusal |= kind == "refusal";
                        }
                    }
                }
                "array"
            }
            _ => "other",
        };
    }

    fn report(&mut self, reason: &'static str) {
        if self.logged {
            return;
        }
        self.logged = true;
        let mut fields = vec![
            ("reason", text(reason)),
            ("events", shape_counts(&SHAPE_EVENTS, &self.events)),
            ("done_items", shape_counts(&SHAPE_ITEMS, &self.done_items)),
            ("done_refusal", Json::Bool(self.done_refusal)),
            ("output_shape", text(self.output_shape)),
            ("terminal_items", shape_counts(&SHAPE_ITEMS, &self.terminal_items)),
            ("terminal_content", shape_counts(&SHAPE_CONTENT, &self.terminal_content)),
            ("terminal_refusal", Json::Bool(self.terminal_refusal)),
            ("terminal_choice", text(self.terminal_choice)),
        ];
        if let Some(limit) = &self.resource_limit {
            fields.push(("resource_limit", limit.clone()));
        }
        let summary = object(fields);
        let _ = writeln!(std::io::stderr().lock(), "chatgpt-inference shape={}", summary.to_text());
    }
}

fn shape_text(value: Option<&Json>) -> &str {
    match value {
        Some(Json::String(value)) => value,
        _ => "",
    }
}

fn shape_count<const N: usize>(classes: &[&'static str; N], counts: &mut [usize; N], value: &str) {
    let index = classes.iter().position(|class| *class == value).unwrap_or(N - 1);
    counts[index] = counts[index].saturating_add(1);
}

fn shape_counts<const N: usize>(classes: &[&'static str; N], counts: &[usize; N]) -> Json {
    Json::Object(
        classes
            .iter()
            .zip(counts)
            .filter(|(_, count)| **count != 0)
            .map(|(class, count)| ((*class).into(), Json::Number(*count as f64)))
            .collect(),
    )
}

fn shape_refusal(item: &Json) -> bool {
    matches!(item.get("content"), Some(Json::Array(content)) if content.iter().any(|part| shape_text(part.get("type")) == "refusal"))
}

#[derive(Default)]
struct StreamedItem {
    identity: Option<Json>,
    done: Option<Json>,
}

fn same_item(left: &Json, right: &Json) -> bool {
    match (left, right) {
        (Json::Object(left), Json::Object(right)) => {
            if left.len() != right.len() {
                return false;
            }
            let right: BTreeMap<_, _> = right.iter().map(|(key, value)| (key.as_str(), value)).collect();
            left.iter()
                .all(|(key, value)| right.get(key.as_str()).is_some_and(|other| same_item(value, other)))
        }
        (Json::Array(left), Json::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same_item(left, right))
        }
        _ => left == right,
    }
}

pub(super) struct Stream {
    owner: ChatGpt,
    connection: String,
    connection_cancelled: Arc<AtomicBool>,
    model: Option<String>,
    prepared_until: Option<Instant>,
    cancellation: Option<Cancellation>,
    input: Vec<Json>,
    instructions: String,
    events: VecDeque<ProviderEvent>,
    outstanding: BTreeSet<String>,
    seen: BTreeSet<String>,
    reader: Option<Sse>,
    response_head: Option<(u16, Option<String>)>,
    total_bytes: usize,
    total_events: usize,
    total_output_items: usize,
    shape: ResponseShape,
    usage: crate::ai::usage::Snapshot,
    usage_coverage: bool,
    streamed: BTreeMap<usize, StreamedItem>,
    streamed_bytes: usize,
    finished: bool,
}

impl Stream {
    pub fn new(owner: ChatGpt, connection: String, connection_cancelled: Arc<AtomicBool>) -> Self {
        Self {
            owner,
            connection,
            connection_cancelled,
            model: None,
            prepared_until: None,
            cancellation: None,
            input: Vec::new(),
            instructions: String::new(),
            events: VecDeque::new(),
            outstanding: BTreeSet::new(),
            seen: BTreeSet::new(),
            reader: None,
            response_head: None,
            total_bytes: 0,
            total_events: 0,
            total_output_items: 0,
            shape: ResponseShape::default(),
            usage: crate::ai::usage::Snapshot::default(),
            usage_coverage: true,
            streamed: BTreeMap::new(),
            streamed_bytes: 0,
            finished: false,
        }
    }
    fn active(&self) -> Result<(), Failure> {
        if self.finished
            || self.connection_cancelled.load(Ordering::Acquire)
            || self.cancellation.as_ref().is_some_and(|cancel| {
                cancel.job.load(Ordering::Acquire)
                    || cancel.auth.load(Ordering::Acquire)
                    || Instant::now() >= cancel.auth_deadline
                    || cancel.editor.is_cancelled()
            })
        {
            Err(fail(FailureKind::InvalidState))
        } else {
            Ok(())
        }
    }
    fn send(&mut self) -> Result<(), Failure> {
        self.active()?;
        self.shape = ResponseShape::default();
        self.usage.complete = false;
        self.streamed.clear();
        self.streamed_bytes = 0;
        self.response_head = None;
        let record = self.owner.access(&self.connection)?;
        self.active()?;
        let token = record.tokens.as_ref().ok_or_else(|| fail(FailureKind::Reauthentication))?;
        let body = object(vec![
            ("model", text(self.model.as_deref().ok_or_else(|| fail(FailureKind::InvalidState))?)),
            ("store", Json::Bool(false)),
            ("stream", Json::Bool(true)),
            ("tool_choice", text(if self.seen.is_empty() { "required" } else { "auto" })),
            ("instructions", text(&self.instructions)),
            ("input", Json::Array(self.input.clone())),
            ("include", Json::Array(vec![text("reasoning.encrypted_content")])),
            (
                "tools",
                Json::Array(vec![object(vec![
                    ("type", text("namespace")),
                    ("name", text(NAMESPACE)),
                    ("description", text("Inspect and edit the current Desen document.")),
                    (
                        "tools",
                        Json::Array(vec![object(vec![
                            ("type", text("custom")),
                            ("name", text(TOOL)),
                            ("description", text(&crate::ai::guidance::tool_description(RAW_INPUT))),
                            ("format", object(vec![("type", text("text"))])),
                        ])]),
                    ),
                ])]),
            ),
        ]);
        if body.to_text().len() > self.owner.0.config.limits.body_bytes {
            return Err(fail(FailureKind::ResourceLimit));
        }
        let mut request = Request::get(network::RESPONSES);
        request.bearer = Some(token.access.clone());
        request.json = Some(body);
        let mut response = self.owner.0.network.send(request)?;
        self.response_head = Some((response.status, response.request_id.clone()));
        self.active().map_err(|failure| self.with_response_head(failure))?;
        if response.status != 200 {
            let bytes = network::bytes(&mut response, self.owner.0.config.limits.body_bytes)
                .map_err(|failure| self.with_response_head(failure))?;
            return Err(network::provider_error(
                response.status,
                response.request_id,
                parse(&bytes).ok().as_ref(),
            ));
        }
        if !response.content_type.eq_ignore_ascii_case("text/event-stream") {
            let absent = matches!(&response.content_type_state, network::ContentTypeState::Absent);
            let mut limit = self.owner.0.config.limits.body_bytes;
            if absent {
                let remaining = self
                    .owner
                    .0
                    .config
                    .limits
                    .stream_bytes
                    .checked_sub(self.total_bytes)
                    .filter(|left| *left != 0)
                    .ok_or_else(|| self.with_response_head(fail(FailureKind::ResourceLimit)))?;
                limit = limit.min(remaining);
            }
            let prefix = unexpected_body(&mut response, limit, || self.active())
                .map_err(|failure| self.with_response_head(failure))?;
            self.active().map_err(|failure| self.with_response_head(failure))?;
            if absent && matches!(sse_prefix(&prefix.bytes), PrefixKind::Sse) {
                // Replay every sniffed byte through the same parser and budgets.
                self.reader = Some(Sse::new(Box::new(Cursor::new(prefix.bytes).chain(response.body))));
                return Ok(());
            }
            report_unexpected_media(&response.content_type, &response.content_type_state, prefix.class);
            let mut failure = fail(FailureKind::UnexpectedContentType);
            failure.provider_code = prefix.code;
            return Err(self.with_response_head(failure));
        }
        self.reader = Some(Sse::new(response.body));
        Ok(())
    }
    fn output_item(&mut self, event: &Json, done: bool) -> Result<(), Failure> {
        let index = match event.get("output_index") {
            Some(Json::Number(index))
                if index.is_finite()
                    && *index >= 0.
                    && index.fract() == 0.
                    && *index < self.owner.0.config.limits.output_items as f64 =>
            {
                *index as usize
            }
            _ => return Err(fail(FailureKind::InvalidProposal)),
        };
        let item = event.get("item").ok_or_else(|| fail(FailureKind::InvalidProposal))?;
        let Json::Object(_) = item else { return Err(fail(FailureKind::InvalidProposal)) };
        if shape_text(item.get("type")).is_empty() {
            return Err(fail(FailureKind::InvalidProposal));
        }
        let mut identity = Vec::new();
        for key in ["type", "id", "call_id", "name", "namespace"] {
            match item.get(key) {
                Some(Json::String(value)) if !value.is_empty() => identity.push((key.into(), text(value))),
                None | Some(Json::Null) if key == "id" || item.get(key).is_none() => {}
                _ => return Err(fail(FailureKind::InvalidProposal)),
            }
        }
        if let Some(Json::String(id)) = item.get("id")
            && self.streamed.iter().any(|(other, value)| {
                *other != index
                    && value.done.as_ref().or(value.identity.as_ref()).and_then(|value| value.get("id"))
                        == Some(&text(id))
            })
        {
            return Err(fail(FailureKind::InvalidProposal));
        }
        if !self.streamed.contains_key(&index) {
            self.reserve_output_items(1)?;
        }
        let retained = self.streamed.entry(index).or_default();
        if retained.done.is_some() || (!done && retained.identity.is_some()) {
            return Err(fail(FailureKind::InvalidProposal));
        }
        if let Some(Json::Object(fields)) = &retained.identity
            && fields.iter().any(|(key, value)| item.get(key) != Some(value))
        {
            return Err(fail(FailureKind::InvalidProposal));
        }
        let value = if done { item.clone() } else { Json::Object(identity) };
        self.streamed_bytes = self.streamed_bytes.saturating_add(value.to_text().len());
        if done {
            retained.done = Some(value);
        } else {
            retained.identity = Some(value);
        }
        self.budget()
    }
    fn reserve_output_items(&mut self, count: usize) -> Result<(), Failure> {
        self.total_output_items = self.total_output_items.saturating_add(count);
        if self.total_output_items > self.owner.0.config.limits.output_items {
            self.resource_limit("output-items", self.total_bytes, None);
            return Err(fail(FailureKind::ResourceLimit));
        }
        Ok(())
    }
    fn completed_output(&mut self, output: &[Json]) -> Result<Vec<Json>, Failure> {
        if self.streamed.is_empty() {
            self.reserve_output_items(output.len())?;
            return Ok(output.to_vec());
        }
        for (expected, (index, item)) in self.streamed.iter().enumerate() {
            if *index != expected || item.done.is_none() {
                return Err(fail(FailureKind::InvalidProposal));
            }
        }
        if !output.is_empty()
            && (output.len() != self.streamed.len()
                || output.iter().zip(self.streamed.values()).any(|(item, streamed)| {
                    !streamed.done.as_ref().is_some_and(|done| same_item(item, done))
                }))
        {
            return Err(fail(FailureKind::InvalidProposal));
        }
        self.streamed_bytes = 0;
        std::mem::take(&mut self.streamed)
            .into_values()
            .map(|item| item.done.ok_or_else(|| fail(FailureKind::InvalidProposal)))
            .collect()
    }
    fn completed(&mut self, event: &Json) -> Result<(), Failure> {
        let response = event.get("response").ok_or_else(|| fail(FailureKind::MalformedResponse))?;
        if response.get("status") != Some(&text("completed")) {
            return Err(fail(FailureKind::MalformedResponse));
        }
        let Some(Json::Array(output)) = response.get("output") else {
            return Err(fail(FailureKind::MalformedResponse));
        };
        self.usage.openai(Some(response), true, self.usage_coverage);
        self.usage_coverage = self.usage.complete;
        let output = self.completed_output(output)?;
        let mut queued = VecDeque::new();
        let mut has_tool = false;
        for item in &output {
            if item.get("type") == Some(&text("message")) && item.get("role") == Some(&text("assistant")) {
                if item.get("status").is_some_and(|status| status != &text("completed")) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let Some(Json::Array(content)) = item.get("content") else {
                    return Err(fail(FailureKind::MalformedResponse));
                };
                let message = content
                    .iter()
                    .filter(|part| part.get("type") == Some(&text("output_text")))
                    .map(|part| text_at(part, "text").map_err(|_| fail(FailureKind::MalformedResponse)))
                    .collect::<Result<Vec<_>, _>>()?
                    .join("\n");
                if !message.is_empty() {
                    queued.push_back(ProviderEvent::Progress(message));
                }
            }
            if item.get("type") == Some(&text("function_call")) {
                return Err(fail(FailureKind::InvalidProposal));
            }
            if item.get("type") == Some(&text("custom_tool_call")) {
                if item.get("namespace") != Some(&text(NAMESPACE)) || item.get("name") != Some(&text(TOOL)) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                if item.get("status").is_some_and(|status| status != &text("completed")) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let id = text_at(item, "call_id")?.to_owned();
                if !self.seen.insert(id.clone()) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let request = desen_core::authoring::parse_request(text_at(item, "input")?.as_bytes())
                    .map_err(|_| fail(FailureKind::InvalidProposal))?;
                if !matches!(request, Json::Object(_)) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                self.outstanding.insert(id.clone());
                has_tool = true;
                queued.push_back(ProviderEvent::ToolCall { id, request });
            }
        }
        self.input.extend(output);
        self.budget()?;
        if !has_tool {
            self.shape.report("completed-no-tool");
            queued.push_back(ProviderEvent::Completed);
        }
        self.events = queued;
        self.reader = None;
        Ok(())
    }
    fn with_response_head(&self, mut failure: Failure) -> Failure {
        if let Some((status, request_id)) = &self.response_head {
            failure.http_status.get_or_insert(*status);
            if failure.request_id.is_none() {
                failure.request_id = request_id.clone();
            }
        }
        failure
    }
    fn resource_limit(&mut self, stage: &'static str, wire_bytes: usize, event_bytes: Option<usize>) {
        self.shape.resource_limit = Some(object(vec![
            ("stage", text(stage)),
            ("total_events", Json::Number(self.total_events as f64)),
            ("wire_bytes", Json::Number(wire_bytes as f64)),
            (
                "event_data_budget_bytes",
                event_bytes.map(|bytes| Json::Number(bytes as f64)).unwrap_or(Json::Null),
            ),
            ("wire_limit", Json::Number(self.owner.0.config.limits.stream_bytes as f64)),
            ("event_limit", Json::Number(self.owner.0.config.limits.body_bytes as f64)),
            ("output_items", Json::Number(self.total_output_items as f64)),
            ("output_items_limit", Json::Number(self.owner.0.config.limits.output_items as f64)),
        ]));
    }
    fn budget(&self) -> Result<(), Failure> {
        if Json::Array(self.input.clone()).to_text().len().saturating_add(self.streamed_bytes)
            > self.owner.0.config.limits.body_bytes
        {
            Err(fail(FailureKind::ResourceLimit))
        } else {
            Ok(())
        }
    }
}

struct BodyPrefix {
    bytes: Vec<u8>,
    class: &'static str,
    code: Option<String>,
}

enum PrefixKind {
    Sse,
    Pending,
    Other,
}

fn sse_prefix(bytes: &[u8]) -> PrefixKind {
    const BOM: &[u8] = b"\xef\xbb\xbf";
    if !bytes.is_empty() && bytes.len() < BOM.len() && BOM.starts_with(bytes) {
        return PrefixKind::Pending;
    }
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes).trim_ascii_start();
    if bytes.is_empty() {
        return PrefixKind::Pending;
    }
    for field in [b":".as_slice(), b"data:", b"event:", b"id:", b"retry:"] {
        if bytes.starts_with(field) {
            return PrefixKind::Sse;
        }
        if field.starts_with(bytes) {
            return PrefixKind::Pending;
        }
    }
    PrefixKind::Other
}

fn unexpected_body(
    response: &mut network::Response,
    limit: usize,
    mut active: impl FnMut() -> Result<(), Failure>,
) -> Result<BodyPrefix, Failure> {
    let mut prefix = [0; 4096];
    let limit = limit.min(prefix.len());
    let mut count = 0;
    loop {
        active()?;
        let read = match response.body.read(&mut prefix[count..limit]) {
            Ok(read) => read,
            Err(_) => {
                return Ok(BodyPrefix { bytes: Vec::new(), class: "read-error", code: None });
            }
        };
        count += read;
        if read == 0
            || count == limit
            || !matches!(&response.content_type_state, network::ContentTypeState::Absent)
            || !matches!(sse_prefix(&prefix[..count]), PrefixKind::Pending)
        {
            break;
        }
    }
    let bytes = prefix[..count].to_vec();
    let (class, code) = classify_prefix(&bytes, response.status);
    Ok(BodyPrefix { bytes, class, code })
}

fn classify_prefix(prefix: &[u8], status: u16) -> (&'static str, Option<String>) {
    let count = prefix.len();
    if count == 0 {
        return ("empty", None);
    }
    let bytes = prefix.trim_ascii_start();
    if let Ok(value) = parse(bytes) {
        // Only a complete JSON value in this one prefix can supply a code.
        // Keep the protocol failure even when its code has a known meaning.
        return ("json", network::provider_error(status, None, Some(&value)).provider_code);
    }
    let class = if matches!(bytes.first(), Some(b'{' | b'[' | b'"' | b't' | b'f' | b'n' | b'-' | b'0'..=b'9'))
    {
        "json-prefix"
    } else if matches!(sse_prefix(prefix), PrefixKind::Sse) {
        "sse-like"
    } else if bytes.get(..5).is_some_and(|value| value.eq_ignore_ascii_case(b"<html"))
        || bytes.get(..14).is_some_and(|value| value.eq_ignore_ascii_case(b"<!doctype html"))
    {
        "html"
    } else {
        "other"
    };
    (class, None)
}

fn report_unexpected_media(content_type: &str, state: &network::ContentTypeState, body_class: &'static str) {
    // Log only a fixed media class, never a header value or response body.
    let class = if content_type.eq_ignore_ascii_case("application/json") {
        "json"
    } else if content_type.eq_ignore_ascii_case("text/html") {
        "html"
    } else if content_type.eq_ignore_ascii_case("text/plain") {
        "plain"
    } else if content_type.is_empty() {
        "missing"
    } else {
        "other"
    };
    let _ = writeln!(
        std::io::stderr().lock(),
        "chatgpt-inference unexpected-content-type media={class} content-type-state={} body={body_class}",
        state.label()
    );
}

impl Transport for Stream {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        self.active()?;
        self.owner.owner(account)?;
        if connection != self.connection {
            return Err(fail(FailureKind::Missing));
        }
        if self.cancellation.is_some() {
            return Err(fail(FailureKind::InvalidState));
        }
        if let Some(previous) = &self.model {
            if previous != model {
                return Err(fail(FailureKind::Permission));
            }
            if self.prepared_until.is_none_or(|deadline| Instant::now() >= deadline) {
                return Err(fail(FailureKind::Timeout));
            }
            return Ok(Provider::ChatGpt);
        }
        let prepared_until = Instant::now()
            .checked_add(self.owner.0.config.limits.request_timeout)
            .ok_or_else(|| fail(FailureKind::InvalidRequest))?;
        let (_, models) = self.owner.catalog(connection)?;
        self.active()?;
        if !models.iter().any(|candidate| candidate.id == model) {
            return Err(fail(FailureKind::ModelUnavailable));
        }
        if Instant::now() >= prepared_until {
            return Err(fail(FailureKind::Timeout));
        }
        self.model = Some(model.into());
        self.prepared_until = Some(prepared_until);
        Ok(Provider::ChatGpt)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.owner.owner(generation.account)?;
        self.active()?;
        if self.prepared_until.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(fail(FailureKind::Timeout));
        }
        if self.cancellation.is_some()
            || generation.connection != self.connection
            || self.model.as_deref() != Some(generation.model)
            || generation.is_cancelled()
        {
            return Err(fail(FailureKind::InvalidState));
        }
        let context = generation.context();
        self.cancellation = Some(Cancellation {
            job: generation.cancelled,
            auth: generation.auth_cancelled,
            auth_deadline: generation.auth_deadline,
            editor: generation.editor_lease,
        });
        self.instructions = format!(
            "{}\nUse the desen namespace's desen_authoring tool. The starting authoring revision is {}.",
            crate::ai::guidance::instructions()?,
            generation.authoring_revision
        );
        self.input.push(object(vec![("role", text("user")), ("content", text(&context.to_text()))]));
        let result = self.send();
        if result.as_ref().is_err_and(|failure| failure.kind == FailureKind::ResourceLimit) {
            self.resource_limit("other", self.total_bytes, None);
        }
        if result.is_err() {
            self.shape.report("failure");
        }
        result
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        let result = (|| {
            loop {
                self.active()?;
                if let Some(event) = self.events.pop_front() {
                    if matches!(event, ProviderEvent::Completed) {
                        self.finished = true;
                    }
                    return Ok(Some(event));
                }
                if self.reader.is_none() {
                    if self.cancellation.is_none() || !self.outstanding.is_empty() {
                        return Err(fail(FailureKind::InvalidState));
                    }
                    self.send()?;
                }
                let remaining = self
                    .owner
                    .0
                    .config
                    .limits
                    .stream_bytes
                    .checked_sub(self.total_bytes)
                    .ok_or_else(|| fail(FailureKind::ResourceLimit))?;
                let reader = self.reader.as_mut().ok_or_else(|| fail(FailureKind::InterruptedStream))?;
                let before = reader.bytes;
                let event = reader.next(remaining, self.owner.0.config.limits.body_bytes);
                let after = reader.bytes;
                let limit_stage = reader.limit_stage;
                let limit_event_bytes = reader.limit_event_bytes;
                if event.as_ref().is_err_and(|failure| failure.kind == FailureKind::ResourceLimit) {
                    self.resource_limit(
                        limit_stage,
                        self.total_bytes.saturating_add(after.saturating_sub(before)),
                        limit_event_bytes,
                    );
                }
                let event = event?;
                self.shape.observe(&event);
                self.total_bytes = self.total_bytes.saturating_add(after.saturating_sub(before));
                self.total_events = self.total_events.saturating_add(1);
                self.active()?;
                match text_at(&event, "type")? {
                    "response.output_item.added" => self.output_item(&event, false)?,
                    "response.output_item.done" => self.output_item(&event, true)?,
                    "response.completed" => self.completed(&event)?,
                    "response.failed" | "error" => {
                        let error = event.get("response").unwrap_or(&event);
                        self.usage.openai(Some(error), false, self.usage_coverage);
                        return Err(network::provider_error(200, None, Some(error)));
                    }
                    "response.incomplete" => {
                        self.usage.openai(event.get("response"), false, self.usage_coverage);
                        return Err(fail(FailureKind::IncompleteResponse));
                    }
                    _ => {}
                }
            }
        })();
        result.map_err(|failure| {
            self.usage.complete = false;
            if failure.kind == FailureKind::ResourceLimit && self.shape.resource_limit.is_none() {
                self.resource_limit("other", self.total_bytes, None);
            }
            self.shape.report("failure");
            self.with_response_head(failure)
        })
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.active()?;
        if !self.outstanding.remove(id) {
            return Err(fail(FailureKind::InvalidState));
        }
        self.input.push(object(vec![
            ("type", text("custom_tool_call_output")),
            ("call_id", text(id)),
            ("output", text(&response.to_text())),
        ]));
        self.budget()
    }
    fn usage(&self) -> crate::ai::usage::Snapshot {
        self.usage.clone()
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.finished = true;
        self.reader = None;
        self.events.clear();
        self.input.clear();
        self.streamed.clear();
        self.streamed_bytes = 0;
        Ok(())
    }
}

pub(super) struct Sse {
    reader: BufReader<Box<dyn Read + Send>>,
    pub bytes: usize,
    limit_stage: &'static str,
    limit_event_bytes: Option<usize>,
}

impl Sse {
    pub fn new(reader: Box<dyn Read + Send>) -> Self {
        Self { reader: BufReader::new(reader), bytes: 0, limit_stage: "other", limit_event_bytes: None }
    }
    pub fn next(&mut self, remaining: usize, event_limit: usize) -> Result<Json, Failure> {
        self.limit_stage = "other";
        self.limit_event_bytes = None;
        let start = self.bytes;
        let mut data = Vec::new();
        loop {
            let first = self.bytes == 0;
            let left = remaining.checked_sub(self.bytes.saturating_sub(start)).ok_or_else(|| {
                self.limit_stage = "stream-bytes";
                fail(FailureKind::ResourceLimit)
            })?;
            let mut line = Vec::new();
            let read = self
                .reader
                .by_ref()
                .take(left as u64 + 1)
                .read_until(b'\n', &mut line)
                .map_err(|_| fail(FailureKind::Network))?;
            self.bytes = self.bytes.saturating_add(read);
            if read > left {
                self.limit_stage = "stream-bytes";
                return Err(fail(FailureKind::ResourceLimit));
            }
            if read == 0 {
                return Err(fail(FailureKind::InterruptedStream));
            }
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if first && line.starts_with(b"\xef\xbb\xbf") {
                line.drain(..3);
            }
            if line.is_empty() {
                if data.is_empty() {
                    continue;
                }
                return parse(&data);
            }
            if let Some(mut value) = line.strip_prefix(b"data:") {
                if value.first() == Some(&b' ') {
                    value = &value[1..];
                }
                let next = data.len().saturating_add(value.len()).saturating_add(1);
                if next > event_limit {
                    self.limit_stage = "sse-event-bytes";
                    self.limit_event_bytes = Some(next);
                    return Err(fail(FailureKind::ResourceLimit));
                }
                if !data.is_empty() {
                    data.push(b'\n');
                }
                data.extend_from_slice(value);
            }
        }
    }
}
