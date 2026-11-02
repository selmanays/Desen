//! Reading `bindings.json` (spec 04 §11, §12.1, §13).
//!
//! `Bindings::read` parses the file and checks what every entry depends on:
//! the format of the whole file (D4501, including entries of members that
//! are not used or not in the contract), `package` (D4502), and the
//! top-level `api`, `media`, `headers` and `credentials` (D4505, D4511,
//! D4512). `Bindings::entry` checks one member's entry (D4503–D4513) and,
//! when it breaks no rule, compiles it into the `Endpoint` requests are
//! built from.
//!
//! Where the spec leaves the format open, this reader is strict, so a file
//! the adapter would read differently from its author never passes: a
//! name written twice in one object, an `api` with a query, user
//! information or a fragment, an entry path that neither starts with `/`
//! nor is a URL, a URL or path with a `#`, a space or a control character,
//! a `fields` key of one segment and a `timeout` that is not a positive
//! whole number are D4501.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::contract::{Contract, ContractMember, MemberKind};
use super::pointer::Pointer;
use super::tree::{self, JsonKind, JsonMember, JsonNode};
use super::url::{self, Piece};
use super::{expand, is_header_name};
use crate::base::json::{MAX_DEPTH, Span};
use crate::types::{Type, TypeEnv};

/// A rule the file breaks: a D45xx code, a message, where in the text,
/// and for a missing entry (D4503) the member's identity (10 §2.2 item 4).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Finding {
    pub code: &'static str,
    pub message: String,
    pub span: Option<Span>,
    pub identity: Option<String>,
}

fn finding(code: &'static str, message: impl Into<String>, span: Span) -> Finding {
    Finding { code, message: message.into(), span: Some(span), identity: None }
}

/// The HTTP method of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    fn of(key: &str) -> Option<Method> {
        Some(match key {
            "get" => Method::Get,
            "post" => Method::Post,
            "put" => Method::Put,
            "patch" => Method::Patch,
            "delete" => Method::Delete,
            _ => return None,
        })
    }

    /// The method's key in `bindings.json`, which is also its wire name
    /// (09 §5.4).
    pub fn name(self) -> &'static str {
        match self {
            Method::Get => "get",
            Method::Post => "post",
            Method::Put => "put",
            Method::Patch => "patch",
            Method::Delete => "delete",
        }
    }
}

/// Where a parameter goes in a request (04 §12.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placement {
    Path,
    Query,
    Body,
    Root,
    Header(String),
}

/// A named secret slot: the shell fills its header from its own store
/// (04 §12.5, 09 §5.4 item 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub slot: String,
    pub header: String,
    pub format: String,
    pub persist: bool,
}

/// A piece of an endpoint's URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UrlPart {
    Text(String),
    /// The member's parameter at this index.
    Param(usize),
}

/// An entry compiled for requests: everything the adapter needs to build
/// a request and read its response.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Endpoint {
    pub method: Method,
    pub multipart: bool,
    pub stream: Option<desen_frame::HttpStream>,
    pub page: Option<super::page::Page>,
    pub store: Vec<(String, Pointer)>,
    pub clear: Vec<String>,
    pub url: Vec<UrlPart>,
    /// By the member's parameter index.
    pub placements: Vec<Placement>,
    /// The entry's own `fields`.
    pub fields: Vec<(String, String)>,
    pub result: Pointer,
    /// Status to declared error kind.
    pub errors: Vec<(u16, Rc<str>)>,
    pub refreshes: Vec<Rc<str>>,
    /// A key of the entry that this engine build does not run: the member
    /// stays unbound.
    pub unsupported: Option<&'static str>,
}

/// A read `bindings.json`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bindings {
    root: Option<JsonNode>,
    /// What breaks the file as a whole; the adapter binds nothing then.
    pub findings: Vec<Finding>,
    pub api: Option<String>,
    pub headers: Vec<(String, String)>,
    pub credentials: Vec<Credential>,
    pub cookies: bool,
    /// Milliseconds until the response headers (04 §11.1).
    pub timeout: u32,
    /// The global `fields`.
    pub fields: Vec<(String, String)>,
}

/// The default `timeout` (04 §11.1).
const TIMEOUT: u32 = 30_000;

impl Bindings {
    /// File saves also accept the transport's loopback HTTP development origins.
    pub fn allows_download(&self, source: &str) -> bool {
        let Some((scheme, host, port)) = download_origin(source) else { return false };
        if !self.findings.is_empty() {
            return false;
        }
        let Some(media) = self.root.as_ref().and_then(|root| root.get("media")) else { return true };
        media.items().is_some_and(|items| {
            items.iter().filter_map(JsonNode::as_str).filter_map(download_origin).any(
                |(allowed_scheme, allowed, allowed_port)| {
                    scheme.eq_ignore_ascii_case(allowed_scheme)
                        && host.eq_ignore_ascii_case(allowed)
                        && port == allowed_port
                },
            )
        })
    }

    /// Reads `text` and checks the file's format and top-level values.
    pub fn read(text: &[u8], contract: &Contract) -> Bindings {
        let mut bindings = Bindings { timeout: TIMEOUT, ..Bindings::default() };
        let text = match std::str::from_utf8(text) {
            Ok(text) => text,
            Err(error) => {
                let at = error.valid_up_to();
                bindings.findings.push(finding("D4501", "`bindings.json` is not UTF-8.", (at, at)));
                return bindings;
            }
        };
        let root = match tree::parse(text, MAX_DEPTH) {
            Ok(root) => root,
            Err(error) => {
                let at = error.offset;
                let end =
                    text.get(at..).and_then(|rest| rest.chars().next()).map_or(at, |c| at + c.len_utf8());
                let described = error.to_string();
                let what = described.split(" at byte").next().unwrap_or_default();
                bindings.findings.push(finding(
                    "D4501",
                    format!("`bindings.json` is not JSON: {what}."),
                    (at, end),
                ));
                return bindings;
            }
        };
        let mut out = Vec::new();
        repeated_names(&root, &mut out);
        bindings.top_level(&root, contract, &mut out);
        bindings.findings = out;
        bindings.root = Some(root);
        bindings
    }

    fn top_level(&mut self, root: &JsonNode, contract: &Contract, out: &mut Vec<Finding>) {
        let Some(members) = root.members() else {
            out.push(finding("D4501", "`bindings.json` holds one JSON object.", root.span));
            return;
        };
        for required in ["desen", "package"] {
            if root.get(required).is_none() {
                out.push(finding("D4501", format!("`bindings.json` needs `{required}`."), root.span));
            }
        }
        let has_api = root.get("api").is_some();
        for member in members {
            let value = &member.value;
            match member.name.as_str() {
                "desen" => {
                    if value.kind != JsonKind::Number(1.0) {
                        out.push(finding("D4501", "`desen` is `1`.", value.span));
                    }
                }
                "package" => match value.as_str() {
                    None => out.push(text_expected("package", value)),
                    Some(id) if id != contract.package() => out.push(finding(
                        "D4502",
                        format!("`package` is `{id}`, but the package is `{}`.", contract.package()),
                        value.span,
                    )),
                    Some(_) => {}
                },
                "api" => self.api = api(value, out),
                "headers" => self.headers = headers(value, out),
                "credentials" => self.credentials = credentials(value, out),
                "cookies" => match value.kind {
                    JsonKind::Bool(cookies) => self.cookies = cookies,
                    _ => out.push(finding("D4501", "`cookies` is `true` or `false`.", value.span)),
                },
                "timeout" => match whole_number(value).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)
                {
                    Some(timeout) => self.timeout = timeout,
                    None => out.push(finding(
                        "D4501",
                        "`timeout` is a whole number of milliseconds above 0.",
                        value.span,
                    )),
                },
                "fields" => self.fields = fields(value, out),
                "media" => media(value, out),
                "data" | "actions" => {
                    let section = member.name.as_str();
                    let Some(entries) = value.members() else {
                        out.push(finding(
                            "D4501",
                            format!("`{section}` is an object of entries."),
                            value.span,
                        ));
                        continue;
                    };
                    for entry in entries {
                        entry_format(section, entry, has_api, out);
                    }
                }
                other => {
                    out.push(finding(
                        "D4501",
                        format!("`{other}` is not a key of `bindings.json`."),
                        member.name_span,
                    ));
                }
            }
        }
    }

    /// Whether the file is a JSON object, so it has entries to look at.
    pub fn has_entries(&self) -> bool {
        self.root.as_ref().is_some_and(|root| root.members().is_some())
    }

    fn section(&self, section: &str) -> &[JsonMember] {
        self.root.as_ref().and_then(|r| r.get(section)).and_then(JsonNode::members).unwrap_or(&[])
    }

    /// The names of the credential slots the file declares, also those that
    /// break a rule: that is reported once, at the slot.
    fn slots(&self) -> Vec<&str> {
        let slots = self.root.as_ref().and_then(|r| r.get("credentials")).and_then(JsonNode::members);
        slots.unwrap_or_default().iter().map(|slot| slot.name.as_str()).collect()
    }

    /// Checks `member`'s entry (04 §13 item 2): one in the right section
    /// (D4504), that exists and has no gap (D4503) and breaks none of
    /// D4505–D4513. Compiles it when it breaks nothing.
    pub fn entry(&self, contract: &Contract, member: &ContractMember) -> (Vec<Finding>, Option<Endpoint>) {
        let mut out = Vec::new();
        let other = match member.kind {
            MemberKind::Data => MemberKind::Action,
            MemberKind::Action => MemberKind::Data,
        };
        let named = |section: &str| self.section(section).iter().find(|e| *e.name == *member.name);
        if let Some(wrong) = named(other.section()) {
            out.push(finding(
                "D4504",
                format!(
                    "`{}` is {} member, so its entry is in `{}`, not `{}`.",
                    member.name,
                    match member.kind {
                        MemberKind::Data => "a `data`",
                        MemberKind::Action => "an `action`",
                    },
                    member.kind.section(),
                    other.section()
                ),
                wrong.name_span,
            ));
        }
        let Some(entry) = named(member.kind.section()) else {
            if out.is_empty() {
                out.push(Finding {
                    code: "D4503",
                    message: format!("`{}` has no entry in `{}`.", member.name, member.kind.section()),
                    span: None,
                    identity: Some(member.identity()),
                });
            }
            return (out, None);
        };
        let endpoint = EntryCheck { bindings: self, contract, member, entry, out: &mut out }.run();
        let endpoint = if out.is_empty() { endpoint } else { None };
        (out, endpoint)
    }
}

fn download_origin(source: &str) -> Option<(&str, &str, u16)> {
    let source = source.split_once('#').map_or(source, |(url, _)| url);
    let absolute = url::absolute(source)?;
    if !url::secure(&absolute) {
        return None;
    }
    let authority_start = absolute.scheme.len() + 3;
    let port = source.get(authority_start + absolute.host.len()..absolute.authority_end)?;
    let port = if port.is_empty() {
        if absolute.scheme.eq_ignore_ascii_case("https") { 443 } else { 80 }
    } else {
        port.strip_prefix(':')?.parse().ok()?
    };
    Some((absolute.scheme, absolute.host, port))
}

// ---- The file's format (D4501) -----------------------------------------------------------

/// D4501 for a name written twice in any object of the file: which one
/// the adapter would read is unknown.
fn repeated_names(node: &JsonNode, out: &mut Vec<Finding>) {
    match &node.kind {
        JsonKind::Object(members) => {
            let mut seen = BTreeSet::new();
            for member in members {
                if !seen.insert(member.name.as_str()) {
                    out.push(finding(
                        "D4501",
                        format!("`{}` is written twice in this object.", member.name),
                        member.name_span,
                    ));
                }
                repeated_names(&member.value, out);
            }
        }
        JsonKind::Array(items) => items.iter().for_each(|item| repeated_names(item, out)),
        _ => {}
    }
}

fn text_expected(key: &str, value: &JsonNode) -> Finding {
    finding("D4501", format!("`{key}` is a text."), value.span)
}

/// A JSON number that is a whole number from 0 to 2^53.
fn whole_number(value: &JsonNode) -> Option<u64> {
    match value.kind {
        JsonKind::Number(n) if n >= 0.0 && n.fract() == 0.0 && n <= 9_007_199_254_740_992.0 => Some(n as u64),
        _ => None,
    }
}

/// A member of an object of texts.
struct TextMember<'n> {
    name: &'n str,
    name_span: Span,
    text: &'n str,
    span: Span,
}

/// The members of an object whose values are all texts; D4501 for a
/// value that is not a text, and for a value that is not an object.
fn texts<'n>(key: &str, value: &'n JsonNode, out: &mut Vec<Finding>) -> Vec<TextMember<'n>> {
    let Some(members) = value.members() else {
        out.push(finding("D4501", format!("`{key}` is an object of texts."), value.span));
        return Vec::new();
    };
    let mut found = Vec::new();
    for member in members {
        match member.value.as_str() {
            Some(text) => found.push(TextMember {
                name: &member.name,
                name_span: member.name_span,
                text,
                span: member.value.span,
            }),
            None => out.push(finding(
                "D4501",
                format!("`{}` in `{key}` is a text.", member.name),
                member.value.span,
            )),
        }
    }
    found
}

/// An array whose items are all texts.
fn text_list<'n>(key: &str, value: &'n JsonNode, out: &mut Vec<Finding>) -> Vec<(&'n str, Span)> {
    let Some(items) = value.items() else {
        out.push(finding("D4501", format!("`{key}` is a list of texts."), value.span));
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in items {
        match item.as_str() {
            Some(text) => found.push((text, item.span)),
            None => out.push(finding("D4501", format!("An item of `{key}` is a text."), item.span)),
        }
    }
    found
}

fn api(value: &JsonNode, out: &mut Vec<Finding>) -> Option<String> {
    let Some(text) = value.as_str() else {
        out.push(text_expected("api", value));
        return None;
    };
    let Some(absolute) = url::absolute(text).filter(|_| !text.contains(['?', '{', '}'])) else {
        out.push(finding(
            "D4501",
            format!("`{text}` is not a base URL: write `https://host/path`, with no query."),
            value.span,
        ));
        return None;
    };
    if !url::secure(&absolute) {
        out.push(insecure(text, value.span));
        return None;
    }
    Some(text.to_string())
}

fn insecure(url: &str, span: Span) -> Finding {
    finding(
        "D4512",
        format!("`{url}` is not `https`; `http` is only for `localhost`, `127.0.0.1` and `[::1]`."),
        span,
    )
}

/// Whether a header name is one the adapter sets itself (04 §12.1 item 7).
fn adapter_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("content-type") || name.eq_ignore_ascii_case("accept")
}

fn headers(value: &JsonNode, out: &mut Vec<Finding>) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for header in texts("headers", value, out) {
        let name = header.name;
        if !is_header_name(name) {
            out.push(finding("D4501", format!("`{name}` is not a header name."), header.name_span));
        } else if adapter_header(name) {
            out.push(finding("D4505", format!("The adapter sets `{name}` itself."), header.name_span));
        } else if header.text.contains(['\r', '\n', '\0']) {
            out.push(finding("D4501", format!("The value of `{name}` holds a line break."), header.span));
        } else {
            found.push((name.to_string(), header.text.to_string()));
        }
    }
    found
}

fn credentials(value: &JsonNode, out: &mut Vec<Finding>) -> Vec<Credential> {
    let Some(slots) = value.members() else {
        out.push(finding("D4501", "`credentials` is an object of slots.", value.span));
        return Vec::new();
    };
    let mut found = Vec::new();
    for slot in slots {
        let Some(parts) = slot.value.members() else {
            out.push(finding(
                "D4501",
                format!("The slot `{}` is `{{ \"header\", \"format\", \"persist\" }}`.", slot.name),
                slot.value.span,
            ));
            continue;
        };
        let mut header = None;
        let mut format = None;
        let mut persist = true;
        let mut broken = false;
        for part in parts {
            match (part.name.as_str(), &part.value.kind) {
                ("header", JsonKind::String(text)) => header = Some((text.as_str(), part.value.span)),
                ("format", JsonKind::String(text)) => format = Some((text.as_str(), part.value.span)),
                ("persist", JsonKind::Bool(b)) => persist = *b,
                ("header" | "format", _) => {
                    broken = true;
                    out.push(text_expected(&part.name, &part.value));
                }
                ("persist", _) => {
                    broken = true;
                    out.push(finding("D4501", "`persist` is `true` or `false`.", part.value.span));
                }
                (other, _) => {
                    broken = true;
                    out.push(finding(
                        "D4501",
                        format!("`{other}` is not a key of a credential slot."),
                        part.name_span,
                    ));
                }
            }
        }
        let (Some((header, header_span)), Some((format, format_span))) = (header, format) else {
            out.push(finding(
                "D4501",
                format!("The slot `{}` needs `header` and `format`.", slot.name),
                slot.value.span,
            ));
            continue;
        };
        if !is_header_name(header) || adapter_header(header) {
            out.push(finding("D4511", format!("`{header}` cannot be a credential's header."), header_span));
            broken = true;
        }
        if !format.contains("{value}") {
            out.push(finding("D4511", "A credential's `format` holds `{value}`.", format_span));
            broken = true;
        }
        if !broken {
            found.push(Credential {
                slot: slot.name.clone(),
                header: header.to_string(),
                format: format.to_string(),
                persist,
            });
        }
    }
    found
}

/// A `fields` key: `Type.field`, or a dotted path from a parameter or
/// `result` (04 §11.3 item 1): two or more NAMEs.
fn field_key(key: &str) -> bool {
    let mut segments = key.split('.');
    segments.clone().count() >= 2 && segments.all(crate::syntax::lexer::is_name)
}

/// A `fields` object (04 §11.3): its renames whose keys are field paths.
fn fields(value: &JsonNode, out: &mut Vec<Finding>) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for field in texts("fields", value, out) {
        if field_key(field.name) {
            found.push((field.name.to_string(), field.text.to_string()));
        } else {
            out.push(finding(
                "D4501",
                format!("`{}` is not a field path: write `Type.field` or `parameter.field`.", field.name),
                field.name_span,
            ));
        }
    }
    found
}

/// `media`: a list of origins, `scheme://host[:port]` (09 §12.4 item 3).
fn media(value: &JsonNode, out: &mut Vec<Finding>) {
    for (origin, span) in text_list("media", value, out) {
        let absolute =
            url::absolute(origin).filter(|a| matches!(origin.get(a.authority_end..), Some("" | "/")));
        match absolute {
            None => out.push(finding(
                "D4501",
                format!("`{origin}` is not an origin: write `https://host`."),
                span,
            )),
            Some(absolute) if !url::secure(&absolute) => out.push(insecure(origin, span)),
            Some(_) => {}
        }
    }
}

/// The format of an entry of `section` (04 §11.2), for every entry.
fn entry_format(section: &str, entry: &JsonMember, has_api: bool, out: &mut Vec<Finding>) {
    let Some(keys) = entry.value.members() else {
        out.push(finding("D4501", format!("The entry `{}` is an object.", entry.name), entry.value.span));
        return;
    };
    let methods = keys.iter().filter(|k| Method::of(&k.name).is_some()).count();
    if methods != 1 {
        out.push(finding(
            "D4501",
            format!(
                "The entry `{}` has exactly one of `get`, `post`, `put`, `patch` and `delete`.",
                entry.name
            ),
            entry.name_span,
        ));
    }
    for key in keys {
        let value = &key.value;
        let name = key.name.as_str();
        match name {
            _ if Method::of(name).is_some() => {
                let Some(text) = value.as_str() else {
                    out.push(text_expected(name, value));
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                if text.starts_with('/') {
                    if !url::plain(text) {
                        out.push(finding(
                            "D4501",
                            format!(
                                "`{text}` is not a URL path: it holds a `#`, a space or a control character."
                            ),
                            value.span,
                        ));
                        continue;
                    }
                    if !has_api {
                        out.push(finding(
                            "D4501",
                            format!("`{text}` is a path under `api`, but the file has no `api`."),
                            value.span,
                        ));
                    }
                } else if url::absolute(text).is_none() {
                    out.push(finding(
                        "D4501",
                        format!("`{text}` is neither a path under `api`, starting with `/`, nor a URL."),
                        value.span,
                    ));
                    continue;
                }
                if url::pieces(text).is_err() {
                    out.push(finding(
                        "D4501",
                        format!("`{text}` has a brace that opens no `{{parameter}}`."),
                        value.span,
                    ));
                }
            }
            "fields" => {
                fields(value, out);
            }
            "params" => {
                texts(name, value, out);
            }
            "store" if section == "actions" => {
                texts(name, value, out);
            }
            "body" => enumerated(name, value, &["json", "multipart"], out),
            "stream" => enumerated(name, value, &["sse", "ndjson", "websocket"], out),
            "result" => {
                if value.as_str().is_none() {
                    out.push(text_expected(name, value));
                }
            }
            "page" => page_format(value, out),
            "errors" => match value.members() {
                None => out.push(finding(
                    "D4501",
                    "`errors` maps each error kind to a list of statuses.",
                    value.span,
                )),
                Some(kinds) => {
                    for kind in kinds {
                        let statuses = kind.value.items();
                        let numbers =
                            statuses.is_some_and(|s| s.iter().all(|n| matches!(n.kind, JsonKind::Number(_))));
                        if !numbers {
                            out.push(finding(
                                "D4501",
                                format!("`{}` in `errors` is a list of statuses.", kind.name),
                                kind.value.span,
                            ));
                        }
                    }
                }
            },
            "refreshes" | "clear" if section == "actions" => {
                text_list(name, value, out);
            }
            _ => {
                let kind = if section == "data" { "a `data` entry" } else { "an `actions` entry" };
                out.push(finding("D4501", format!("`{name}` is not a key of {kind}."), key.name_span));
            }
        }
    }
}

/// A text that is empty (a gap, D4503) or one of `allowed`.
fn enumerated(key: &str, value: &JsonNode, allowed: &[&str], out: &mut Vec<Finding>) {
    match value.as_str() {
        None => out.push(text_expected(key, value)),
        Some(text) if !text.is_empty() && !allowed.contains(&text) => {
            let list: Vec<String> = allowed.iter().map(|a| format!("`{a}`")).collect();
            out.push(finding("D4501", format!("`{key}` is one of {}.", list.join(", ")), value.span));
        }
        Some(_) => {}
    }
}

fn page_format(value: &JsonNode, out: &mut Vec<Finding>) {
    let Some(parts) = value.members() else {
        out.push(finding("D4501", "`page` is an object.", value.span));
        return;
    };
    for part in parts {
        match part.name.as_str() {
            "kind" => enumerated("kind", &part.value, &["cursor", "offset", "page"], out),
            "param" | "sizeParam" | "items" | "next" => {
                if part.value.as_str().is_none() {
                    out.push(text_expected(&part.name, &part.value));
                }
            }
            "size" => {
                if whole_number(&part.value).is_none_or(|n| n == 0) {
                    out.push(finding("D4501", "`size` is a whole number above 0.", part.value.span));
                }
            }
            other => out.push(finding("D4501", format!("`{other}` is not a key of `page`."), part.name_span)),
        }
    }
}

// ---- One entry (D4503–D4513) -------------------------------------------------------------

struct EntryCheck<'a> {
    bindings: &'a Bindings,
    contract: &'a Contract,
    member: &'a ContractMember,
    entry: &'a JsonMember,
    out: &'a mut Vec<Finding>,
}

impl<'a> EntryCheck<'a> {
    fn report(&mut self, code: &'static str, message: String, span: Span) {
        self.out.push(finding(code, message, span));
    }

    /// A key of the entry: a part of the file, not of the check.
    fn get(&self, key: &str) -> Option<&'a JsonNode> {
        self.entry.value.get(key)
    }

    fn run(mut self) -> Option<Endpoint> {
        self.gaps();
        let (method, url) = self.url();
        let placements = method.and_then(|m| self.placements(m, url.as_deref()));
        self.body(method, placements.as_deref());
        self.handshake(placements.as_deref());
        let result = self.result();
        self.stream(method);
        self.page();
        let errors = self.errors();
        let refreshes = self.refreshes();
        self.store();
        let fields = self.get("fields").and_then(JsonNode::members).unwrap_or_default();
        let fields =
            fields.iter().filter_map(|f| Some((f.name.clone(), f.value.as_str()?.to_string()))).collect();
        Some(Endpoint {
            method: method?,
            multipart: self.get("body").and_then(JsonNode::as_str) == Some("multipart"),
            stream: match self.get("stream").and_then(JsonNode::as_str) {
                Some("sse") => Some(desen_frame::HttpStream::Sse),
                Some("ndjson") => Some(desen_frame::HttpStream::Ndjson),
                Some("websocket") => Some(desen_frame::HttpStream::WebSocket),
                _ => None,
            },
            url: url?,
            placements: placements?,
            fields,
            result: result?,
            errors,
            refreshes,
            page: self.get("page").and_then(super::page::Page::read),
            store: self
                .get("store")
                .and_then(JsonNode::members)
                .unwrap_or_default()
                .iter()
                .filter_map(|part| Some((part.name.clone(), Pointer::parse(part.value.as_str()?)?)))
                .collect(),
            clear: self
                .get("clear")
                .and_then(JsonNode::items)
                .unwrap_or_default()
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect(),
            unsupported: self.unsupported(),
        })
    }

    /// D4503 for each gap (04 §13 item 3): an empty text that is not a
    /// pointer (an empty pointer shows the whole body) and an empty
    /// `errors` list.
    fn gaps(&mut self) {
        let Some(keys) = self.entry.value.members() else { return };
        let name = self.member.name.clone();
        let mut gaps = Vec::new();
        for key in keys {
            match (key.name.as_str(), &key.value.kind) {
                ("result" | "store", _) => {}
                (_, JsonKind::String(text)) if text.is_empty() => {
                    gaps.push((key.name.clone(), key.value.span))
                }
                ("params" | "fields" | "page", JsonKind::Object(parts)) => {
                    for part in parts {
                        let pointer = key.name == "page" && matches!(part.name.as_str(), "items" | "next");
                        if !pointer && part.value.as_str() == Some("") {
                            gaps.push((format!("{}.{}", key.name, part.name), part.value.span));
                        }
                    }
                }
                ("errors", JsonKind::Object(kinds)) => {
                    for kind in kinds {
                        if kind.value.items().is_some_and(<[JsonNode]>::is_empty) {
                            gaps.push((format!("errors.{}", kind.name), kind.value.span));
                        }
                    }
                }
                ("refreshes" | "clear", JsonKind::Array(items)) => {
                    for item in items.iter().filter(|i| i.as_str() == Some("")) {
                        gaps.push((key.name.clone(), item.span));
                    }
                }
                _ => {}
            }
        }
        for (key, span) in gaps {
            self.report("D4503", format!("`{key}` of the `{name}` entry is not filled in yet."), span);
        }
    }

    /// The method and the URL's pieces; D4505 and D4512 on the URL.
    fn url(&mut self) -> (Option<Method>, Option<Vec<UrlPart>>) {
        let Some(keys) = self.entry.value.members() else { return (None, None) };
        let mut methods = keys.iter().filter_map(|k| Some((Method::of(&k.name)?, &k.value)));
        let (Some((method, value)), None) = (methods.next(), methods.next()) else { return (None, None) };
        let Some(text) = value.as_str().filter(|t| !t.is_empty()) else { return (Some(method), None) };
        let Ok(pieces) = url::pieces(text) else { return (Some(method), None) };
        let mut parts = Vec::new();
        let mut authority_end = 0;
        if text.starts_with('/') {
            // Without a valid `api` the file has a finding already.
            let Some(api) = self.bindings.api.as_deref() else { return (Some(method), None) };
            parts.push(UrlPart::Text(url::join(api, "")));
        } else {
            let Some(absolute) = url::absolute(text) else { return (Some(method), None) };
            if !url::secure(&absolute) {
                self.out.push(insecure(text, value.span));
            }
            authority_end = absolute.authority_end;
        }
        let mut broken = false;
        for piece in pieces {
            match piece {
                Piece::Text(t) => parts.push(UrlPart::Text(t.to_string())),
                Piece::Param(name, at) => {
                    let index = self.member.params.iter().position(|p| &*p.name == name);
                    match index {
                        None => {
                            broken = true;
                            self.report(
                                "D4505",
                                format!("`{{{name}}}` names no parameter of `{}`.", self.member.name),
                                value.span,
                            );
                        }
                        Some(_) if at < authority_end => {
                            broken = true;
                            self.report(
                                "D4505",
                                format!("`{{{name}}}` stands in the host of `{text}`; a parameter never picks the server."),
                                value.span,
                            );
                        }
                        Some(index) => parts.push(UrlPart::Param(index)),
                    }
                }
            }
        }
        (Some(method), (!broken).then_some(parts))
    }

    /// Where each parameter goes (04 §12.1); D4505 on `params` and on the
    /// parameters' types in their places.
    fn placements(&mut self, method: Method, url: Option<&[UrlPart]>) -> Option<Vec<Placement>> {
        let url = url?;
        let method_span =
            self.entry.value.members()?.iter().find(|k| Method::of(&k.name).is_some())?.value.span;
        let mut explicit: Vec<Option<(Placement, Span)>> = vec![None; self.member.params.len()];
        let mut broken = false;
        for part in self.get("params").and_then(JsonNode::members).unwrap_or_default() {
            let Some(text) = part.value.as_str().filter(|t| !t.is_empty()) else {
                broken = true;
                continue;
            };
            let Some(index) = self.member.params.iter().position(|p| *p.name == *part.name) else {
                broken = true;
                self.report(
                    "D4505",
                    format!("`{}` is not a parameter of `{}`.", part.name, self.member.name),
                    part.name_span,
                );
                continue;
            };
            let placement = match text {
                "path" => Placement::Path,
                "query" => Placement::Query,
                "body" => Placement::Body,
                "root" => Placement::Root,
                _ => match text.strip_prefix("header:") {
                    Some(header) if is_header_name(header) && !adapter_header(header) => {
                        Placement::Header(header.to_string())
                    }
                    Some(header) if adapter_header(header) => {
                        broken = true;
                        self.report("D4505", format!("The adapter sets `{header}` itself."), part.value.span);
                        continue;
                    }
                    _ => {
                        broken = true;
                        self.report(
                            "D4505",
                            format!("`{text}` is not a place: write `path`, `query`, `body`, `root` or `header:Name`."),
                            part.value.span,
                        );
                        continue;
                    }
                },
            };
            if let Some(slot) = explicit.get_mut(index) {
                *slot = Some((placement, part.value.span));
            }
        }
        let in_path: BTreeSet<usize> = url
            .iter()
            .filter_map(|p| match p {
                UrlPart::Param(i) => Some(*i),
                UrlPart::Text(_) => None,
            })
            .collect();
        let env = self.contract.types();
        let mut placements = Vec::with_capacity(self.member.params.len());
        let mut roots = 0;
        let mut others_in_body = false;
        for (index, param) in self.member.params.iter().enumerate() {
            let written = explicit.get(index).cloned().flatten();
            let span = written.as_ref().map_or(method_span, |(_, span)| *span);
            let placement = match written {
                Some((placement, _)) => placement,
                None if in_path.contains(&index) => Placement::Path,
                None if matches!(method, Method::Get | Method::Delete) => Placement::Query,
                None => Placement::Body,
            };
            let name = &param.name;
            if in_path.contains(&index) && placement != Placement::Path {
                broken = true;
                self.report(
                    "D4505",
                    format!("`{{{name}}}` stands in the path, but `params` places `{name}` elsewhere."),
                    span,
                );
            }
            if placement == Placement::Path && !in_path.contains(&index) {
                broken = true;
                self.report(
                    "D4505",
                    format!("`params` places `{name}` in the path, which has no `{{{name}}}`."),
                    span,
                );
            }
            let ty = &param.ty;
            let problem = match &placement {
                Placement::Path if !path_type(ty, env) => Some(format!(
                    "`{name}` is a `{ty}`; a path parameter is a text, number, symbol, boolean or time that is never `none`."
                )),
                Placement::Query if !query_type(ty, env) => {
                    Some(format!("`{name}` is a `{ty}`; the query takes a scalar or a list of scalars."))
                }
                Placement::Header(_) if !header_type(ty, env) => {
                    Some(format!("`{name}` is a `{ty}`; a header takes no list, record or map."))
                }
                _ => None,
            };
            if let Some(problem) = problem {
                broken = true;
                self.report("D4505", problem, span);
            }
            match placement {
                Placement::Root => roots += 1,
                Placement::Body => others_in_body = true,
                _ => {}
            }
            placements.push(placement);
        }
        if roots > 1 || (roots == 1 && others_in_body) {
            broken = true;
            let span = self.get("params").map_or(self.entry.name_span, |p| p.span);
            self.report(
                "D4505",
                "A `root` parameter is the whole body: no other parameter goes in the body.".to_string(),
                span,
            );
        }
        (!broken).then_some(placements)
    }

    /// D4508: `multipart` only with `post`, `put` or `patch`, and never
    /// with a `root` parameter.
    fn body(&mut self, method: Option<Method>, placements: Option<&[Placement]>) {
        let Some(body) = self.get("body") else { return };
        if body.as_str() != Some("multipart") {
            return;
        }
        let span = body.span;
        if matches!(method, Some(Method::Get | Method::Delete)) {
            self.report(
                "D4508",
                "A `multipart` body goes only with `post`, `put` or `patch`.".to_string(),
                span,
            );
        }
        if placements.is_some_and(|p| p.contains(&Placement::Root)) {
            self.report("D4508", "A `multipart` body has no `root` parameter.".to_string(), span);
        }
    }

    /// D4505: a WebSocket handshake carries no custom header (04 §12.3
    /// item 3).
    fn handshake(&mut self, placements: Option<&[Placement]>) {
        let websocket = self.get("stream").and_then(JsonNode::as_str) == Some("websocket");
        if websocket && placements.is_some_and(|p| p.iter().any(|p| matches!(p, Placement::Header(_)))) {
            let span = self.get("params").map_or(self.entry.name_span, |p| p.span);
            self.report("D4505", "A `websocket` handshake carries no `header:` parameter.".to_string(), span);
        }
    }

    /// The `result` pointer (D4513); none on a paginated entry (D4507).
    fn result(&mut self) -> Option<Pointer> {
        let Some(value) = self.get("result") else { return Some(Pointer::default()) };
        let span = value.span;
        let text = value.as_str()?;
        if self.member.paginated {
            self.report(
                "D4507",
                "A paginated entry reads its items with `page.items`, not `result`.".to_string(),
                span,
            );
        }
        let pointer = Pointer::parse(text);
        if pointer.is_none() {
            self.report("D4513", format!("`{text}` is not a JSON Pointer: write `\"\"` or `/name/0`."), span);
        }
        pointer
    }

    /// D4506: `stream` exactly when the result is `stream<T>`; `websocket`
    /// only with `get`.
    fn stream(&mut self, method: Option<Method>) {
        let is_stream = matches!(super::expand(&self.member.result, self.contract.types()), Type::Stream(_));
        match (self.get("stream"), is_stream) {
            (None, true) => {
                let span = self.entry.name_span;
                self.report(
                    "D4506",
                    format!("`{}` streams its result, so its entry needs `stream`.", self.member.name),
                    span,
                );
            }
            (Some(value), false) => {
                let span = value.span;
                self.report(
                    "D4506",
                    format!(
                        "`{}` does not stream its result, so its entry has no `stream`.",
                        self.member.name
                    ),
                    span,
                );
            }
            (Some(value), true) => {
                if value.as_str() == Some("websocket") && method.is_some_and(|m| m != Method::Get) {
                    let span = value.span;
                    self.report("D4506", "A `websocket` entry uses `get`.".to_string(), span);
                }
            }
            (None, false) => {}
        }
    }

    /// D4507: `page` exactly when the member is paginated, and complete;
    /// D4513 on its pointers.
    fn page(&mut self) {
        let name = self.member.name.clone();
        let Some(page) = self.get("page") else {
            if self.member.paginated {
                let span = self.entry.name_span;
                self.report("D4507", format!("`{name}` is paginated, so its entry needs `page`."), span);
            }
            return;
        };
        let span = page.span;
        if !self.member.paginated {
            self.report("D4507", format!("`{name}` is not paginated, so its entry has no `page`."), span);
            return;
        }
        let part = |key: &str| page.get(key);
        let mut missing = Vec::new();
        for key in ["kind", "param"] {
            if part(key).is_none() {
                missing.push(key);
            }
        }
        match part("kind").and_then(JsonNode::as_str) {
            Some("cursor") if part("next").is_none() => missing.push("next"),
            Some("offset" | "page") if part("size").is_none() => missing.push("size"),
            _ => {}
        }
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
            self.report("D4507", format!("`page` needs {}.", list.join(" and ")), span);
        }
        for key in ["items", "next"] {
            if let Some(value) = part(key)
                && let Some(text) = value.as_str()
                && Pointer::parse(text).is_none()
            {
                self.out.push(finding("D4513", format!("`{text}` is not a JSON Pointer."), value.span));
            }
        }
    }

    /// D4509: the map covers every declared kind, names only declared
    /// kinds, and each status (100–599) appears once.
    fn errors(&mut self) -> Vec<(u16, Rc<str>)> {
        let declared = &self.member.errors;
        let mut map = Vec::new();
        let kinds = self.get("errors").and_then(JsonNode::members).unwrap_or_default();
        let mut problems = Vec::new();
        for kind in kinds {
            let Some(declared_kind) = declared.iter().find(|d| ***d == *kind.name) else {
                problems.push((
                    format!("`{}` is not an error kind `{}` declares.", kind.name, self.member.name),
                    kind.name_span,
                ));
                continue;
            };
            for status in kind.value.items().unwrap_or_default() {
                let JsonKind::Number(n) = status.kind else { continue };
                if n.fract() != 0.0 || !(100.0..=599.0).contains(&n) {
                    problems.push((format!("`{n}` is not a status from 100 to 599."), status.span));
                    continue;
                }
                let code = n as u16;
                if map.iter().any(|(c, _)| *c == code) {
                    problems.push((format!("The status `{code}` is listed twice."), status.span));
                    continue;
                }
                map.push((code, declared_kind.clone()));
            }
        }
        let at = self.get("errors").map_or(self.entry.name_span, |e| e.span);
        for kind in declared {
            if !kinds.iter().any(|k| *k.name == **kind) {
                problems.push((format!("`errors` has no statuses for `{kind}`."), at));
            }
        }
        for (message, span) in problems {
            self.report("D4509", message, span);
        }
        map
    }

    /// D4510: `refreshes` names data members only.
    /// A member named twice reloads once.
    fn refreshes(&mut self) -> Vec<Rc<str>> {
        let mut found: Vec<Rc<str>> = Vec::new();
        for item in self.get("refreshes").and_then(JsonNode::items).unwrap_or_default() {
            let Some(name) = item.as_str().filter(|n| !n.is_empty()) else { continue };
            match self.contract.member(name) {
                Some(m) if m.kind == MemberKind::Data => {
                    if !found.contains(&m.name) {
                        found.push(m.name.clone());
                    }
                }
                _ => self.out.push(finding(
                    "D4510",
                    format!("`{name}` is not a data member of the contract."),
                    item.span,
                )),
            }
        }
        found
    }

    /// D4511 and D4513 on `store`, D4511 on `clear`: slots are declared in
    /// `credentials`.
    fn store(&mut self) {
        let slots = self.bindings.slots();
        let mut problems = Vec::new();
        for part in self.get("store").and_then(JsonNode::members).unwrap_or_default() {
            if !slots.contains(&part.name.as_str()) {
                problems.push(finding(
                    "D4511",
                    format!("`{}` is not a slot of `credentials`.", part.name),
                    part.name_span,
                ));
            }
            if let Some(text) = part.value.as_str()
                && Pointer::parse(text).is_none()
            {
                problems.push(finding("D4513", format!("`{text}` is not a JSON Pointer."), part.value.span));
            }
        }
        for item in self.get("clear").and_then(JsonNode::items).unwrap_or_default() {
            if let Some(slot) = item.as_str().filter(|s| !s.is_empty() && !slots.contains(s)) {
                problems.push(finding(
                    "D4511",
                    format!("`{slot}` is not a slot of `credentials`."),
                    item.span,
                ));
            }
        }
        self.out.extend(problems);
    }

    /// The first key of the entry, or `file` in the member's types, that
    /// this engine build does not run.
    fn unsupported(&self) -> Option<&'static str> {
        if self.get("stream").is_some() && (self.get("store").is_some() || self.get("clear").is_some()) {
            return Some("stream credential lifecycle");
        }
        if super::expand(&self.member.result, self.contract.types()) != Type::None {
            let result =
                self.get("result").and_then(JsonNode::as_str).and_then(Pointer::parse).unwrap_or_default();
            if self
                .get("store")
                .and_then(JsonNode::members)
                .unwrap_or_default()
                .iter()
                .filter_map(|part| part.value.as_str().and_then(Pointer::parse))
                .any(|pointer| pointer.overlaps(&result))
            {
                // This engine subset never exposes a stored slot through
                // an overlapping result envelope, including `any`.
                return Some("overlapping credential and result pointers");
            }
        }
        None
    }
}

/// The types a path parameter takes (04 §12.1 item 1): never optional.
fn path_type(ty: &Type, env: &dyn TypeEnv) -> bool {
    !ty.is_optional()
        && matches!(
            expand(ty, env),
            Type::Text | Type::Number | Type::Symbol | Type::Symbols(_) | Type::Boolean | Type::Time
        )
}

/// Whether a type is a list, record or map, or a union or optional with
/// one, through names (05 §3.3 item 4).
fn structured(ty: &Type, env: &dyn TypeEnv) -> bool {
    let mut seen: Vec<Type> = Vec::new();
    let mut stack = vec![ty.clone()];
    while let Some(ty) = stack.pop() {
        match ty {
            Type::List(_) | Type::Map(_) | Type::Record(_) => return true,
            Type::Optional(inner) => stack.push(*inner),
            Type::Union(members) => stack.extend(members.iter().cloned()),
            Type::Named(_) if !seen.contains(&ty) => {
                stack.push(expand(&ty, env));
                seen.push(ty);
            }
            _ => {}
        }
    }
    false
}

/// A type without its names and its outer `?`, which may come through a
/// name (`type Tags = list<text>?`); `any` for names that never end.
fn required(ty: &Type, env: &dyn TypeEnv) -> Type {
    let mut ty = expand(ty, env);
    for _ in 0..64 {
        match ty {
            Type::Optional(inner) => ty = expand(&inner, env),
            other => return other,
        }
    }
    Type::Any
}

/// The query takes scalars and lists of scalars (04 §12.1 item 3).
fn query_type(ty: &Type, env: &dyn TypeEnv) -> bool {
    match required(ty, env) {
        Type::List(element) => !structured(&element, env),
        other => !structured(&other, env),
    }
}

/// A header takes a scalar (04 §12.1 item 7).
fn header_type(ty: &Type, env: &dyn TypeEnv) -> bool {
    !structured(ty, env)
}

#[cfg(test)]
impl Bindings {
    pub(crate) fn oracle_input(&self) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::*;
        fn json(n: &JsonNode) -> OracleValue {
            match &n.kind {
                JsonKind::Null => OracleValue::None,
                JsonKind::Bool(b) => boolean(*b),
                JsonKind::Number(n) => real(*n),
                JsonKind::String(s) => text(s),
                JsonKind::Array(v) => sequence(v.iter().map(json)),
                JsonKind::Object(v) => {
                    OracleValue::Record(v.iter().map(|m| (m.name.clone(), json(&m.value))).collect())
                }
            }
        }
        optional(self.root.as_ref(), json)
    }
}
