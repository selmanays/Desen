use std::collections::{BTreeSet, VecDeque};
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
const TOOL: &str = "desen_authoring";

struct Cancellation {
    job: Arc<AtomicBool>,
    auth: Arc<AtomicBool>,
    auth_deadline: Instant,
    editor: EditorLease,
}

pub(super) struct Stream {
    owner: ChatGpt,
    connection: String,
    connection_cancelled: Arc<AtomicBool>,
    model: Option<String>,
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
    finished: bool,
}

impl Stream {
    pub fn new(owner: ChatGpt, connection: String, connection_cancelled: Arc<AtomicBool>) -> Self {
        Self {
            owner,
            connection,
            connection_cancelled,
            model: None,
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
                            ("type", text("function")),
                            ("name", text(TOOL)),
                            (
                                "description",
                                text(
                                    "Call the already-open Desen authoring Session with one API v1 JSON request. Read capabilities and inspect; edit through existing commands or typed builders and apply the resulting proposal.",
                                ),
                            ),
                            ("strict", Json::Bool(true)),
                            (
                                "parameters",
                                object(vec![
                                    ("type", text("object")),
                                    (
                                        "properties",
                                        object(vec![(
                                            "request",
                                            object(vec![
                                                ("type", text("string")),
                                                (
                                                    "description",
                                                    text(
                                                        "A complete JSON request object for Desen authoring API version 1.",
                                                    ),
                                                ),
                                            ]),
                                        )]),
                                    ),
                                    ("required", Json::Array(vec![text("request")])),
                                    ("additionalProperties", Json::Bool(false)),
                                ]),
                            ),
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
    fn completed(&mut self, event: &Json) -> Result<(), Failure> {
        let response = event.get("response").ok_or_else(|| fail(FailureKind::MalformedResponse))?;
        if response.get("status") != Some(&text("completed")) {
            return Err(fail(FailureKind::MalformedResponse));
        }
        let Some(Json::Array(output)) = response.get("output") else {
            return Err(fail(FailureKind::MalformedResponse));
        };
        let mut queued = VecDeque::new();
        for item in output {
            if item.get("type") == Some(&text("function_call")) {
                if item.get("namespace") != Some(&text(NAMESPACE)) || item.get("name") != Some(&text(TOOL)) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let id = text_at(item, "call_id")?.to_owned();
                if !self.seen.insert(id.clone()) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let args = parse(text_at(item, "arguments")?.as_bytes())?;
                let Json::Object(fields) = &args else {
                    return Err(fail(FailureKind::InvalidProposal));
                };
                if fields.len() != 1 {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                let request = desen_core::authoring::parse_request(text_at(&args, "request")?.as_bytes())
                    .map_err(|_| fail(FailureKind::InvalidProposal))?;
                if !matches!(request, Json::Object(_)) {
                    return Err(fail(FailureKind::InvalidProposal));
                }
                self.outstanding.insert(id.clone());
                queued.push_back(ProviderEvent::ToolCall { id, request });
            }
        }
        self.input.extend(output.iter().cloned());
        self.budget()?;
        if queued.is_empty() {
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
    fn budget(&self) -> Result<(), Failure> {
        if Json::Array(self.input.clone()).to_text().len() > self.owner.0.config.limits.body_bytes
            || self.seen.len() > self.owner.0.config.limits.events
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
        let (_, models) = self.owner.catalog(connection)?;
        self.active()?;
        if !models.iter().any(|candidate| candidate.id == model) {
            return Err(fail(FailureKind::ModelUnavailable));
        }
        if self.model.as_ref().is_some_and(|previous| previous != model) {
            return Err(fail(FailureKind::Permission));
        }
        self.model = Some(model.into());
        Ok(Provider::ChatGpt)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.owner.owner(generation.account)?;
        if self.cancellation.is_some()
            || generation.connection != self.connection
            || self.model.as_deref() != Some(generation.model)
            || generation.is_cancelled()
        {
            return Err(fail(FailureKind::InvalidState));
        }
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
        let context =
            object(vec![("prompt", text(generation.prompt)), ("snapshot", generation.snapshot.clone())]);
        self.input.push(object(vec![("role", text("user")), ("content", text(&context.to_text()))]));
        self.send()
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
                let event = reader.next(remaining, self.owner.0.config.limits.body_bytes)?;
                self.total_bytes = self.total_bytes.saturating_add(reader.bytes.saturating_sub(before));
                self.total_events = self.total_events.saturating_add(1);
                self.active()?;
                if self.total_events > self.owner.0.config.limits.events {
                    return Err(fail(FailureKind::ResourceLimit));
                }
                match text_at(&event, "type")? {
                    "response.completed" => self.completed(&event)?,
                    "response.failed" | "error" => {
                        let error = event.get("response").unwrap_or(&event);
                        return Err(network::provider_error(200, None, Some(error)));
                    }
                    "response.incomplete" => return Err(fail(FailureKind::IncompleteResponse)),
                    _ => {}
                }
            }
        })();
        result.map_err(|failure| self.with_response_head(failure))
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.active()?;
        if !self.outstanding.remove(id) {
            return Err(fail(FailureKind::InvalidState));
        }
        self.input.push(object(vec![
            ("type", text("function_call_output")),
            ("name", text(TOOL)),
            ("namespace", text(NAMESPACE)),
            ("call_id", text(id)),
            ("output", text(&response.to_text())),
        ]));
        self.budget()
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.finished = true;
        self.reader = None;
        self.events.clear();
        self.input.clear();
        Ok(())
    }
}

pub(super) struct Sse {
    reader: BufReader<Box<dyn Read + Send>>,
    pub bytes: usize,
}

impl Sse {
    pub fn new(reader: Box<dyn Read + Send>) -> Self {
        Self { reader: BufReader::new(reader), bytes: 0 }
    }
    pub fn next(&mut self, remaining: usize, event_limit: usize) -> Result<Json, Failure> {
        let start = self.bytes;
        let mut data = Vec::new();
        loop {
            let first = self.bytes == 0;
            let left = remaining
                .checked_sub(self.bytes.saturating_sub(start))
                .ok_or_else(|| fail(FailureKind::ResourceLimit))?;
            let mut line = Vec::new();
            let read = self
                .reader
                .by_ref()
                .take(left as u64 + 1)
                .read_until(b'\n', &mut line)
                .map_err(|_| fail(FailureKind::Network))?;
            self.bytes = self.bytes.saturating_add(read);
            if read > left {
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
                if data.len().saturating_add(value.len()).saturating_add(1) > event_limit {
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
