//! The binding adapter (spec 04 §12): which members `bindings.json` binds,
//! the `http` request of a contract call (09 §5.4), and the value or the
//! error of its response.

use std::rc::Rc;

use super::codec::{Codec, Renames, Unwritable};
use super::contract::{Contract, ContractMember};
use super::file::{Bindings, Endpoint, Method, Placement, UrlPart};
use super::response::{Failure, NETWORK, RESPONSE_SIZE, ResponseBody, SHAPE, UNBOUND, UNKNOWN};
use super::tree;
use super::url;
use crate::base::json::{Json, MAX_DEPTH};
use crate::base::number::format_number;
use crate::syntax::document::Package;
use crate::types::Type;
use crate::value::Value;

/// Why a member has no binding at runtime (R7302).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unbound {
    /// The app gave no `bindings.json`.
    NoFile,
    /// The file breaks a rule of its format, of `package` or of its
    /// top-level values: every member is unbound (09 §7.3 item 6).
    InvalidFile,
    /// The file has no entry for the member in its section.
    NoEntry,
    /// The member's entry breaks a rule of 04 §11–§13.
    InvalidEntry,
    /// The entry uses a key, or the member a type, this engine build does
    /// not run (docs/mvp-subset.md).
    Unsupported(&'static str),
}

impl Unbound {
    fn reason(&self) -> String {
        match self {
            Unbound::NoFile => "the app has no `bindings.json`".to_string(),
            Unbound::InvalidFile => {
                "`bindings.json` breaks its rules; the deploy check names them".to_string()
            }
            Unbound::NoEntry => "`bindings.json` has no entry for it".to_string(),
            Unbound::InvalidEntry => {
                "its entry in `bindings.json` breaks its rules; the deploy check names them".to_string()
            }
            Unbound::Unsupported(what) => format!("this engine build does not run `{what}`"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Binding {
    Bound(Endpoint),
    Unbound(Unbound),
}

/// A header the shell fills from a credential slot (09 §5.4 item 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialHeader {
    pub slot: String,
    pub header: String,
    pub format: String,
}

/// An `http` request (09 §5.4) without its id, which the runtime gives.
/// This adapter builds no streams and no multipart bodies.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// A JSON body.
    pub body: Option<Vec<u8>>,
    pub credentials: Vec<CredentialHeader>,
    pub cookies: bool,
    /// Milliseconds until the response headers.
    pub timeout: u32,
}

/// A package's contract bound through one `bindings.json`.
#[derive(Debug, Clone)]
pub struct Adapter {
    contract: Contract,
    file: Bindings,
    /// By the contract member's index.
    bindings: Vec<Binding>,
}

impl Adapter {
    /// Binds `package`'s contract through `bindings`, the text of the app's
    /// `bindings.json`. A missing or invalid file binds nothing; it never
    /// stops the load (09 §7.3 item 6).
    pub fn new(package: &Package, bindings: Option<&[u8]>) -> Adapter {
        let contract = Contract::of(package);
        let Some(text) = bindings else {
            let bindings = vec![Binding::Unbound(Unbound::NoFile); contract.members().len()];
            return Adapter { contract, file: Bindings::default(), bindings };
        };
        let file = Bindings::read(text, &contract);
        let bindings = contract
            .members()
            .iter()
            .map(|member| {
                if !file.findings.is_empty() {
                    return Binding::Unbound(Unbound::InvalidFile);
                }
                match file.entry(&contract, member) {
                    (findings, _) if findings.iter().any(|f| f.code == "D4503" && f.span.is_none()) => {
                        Binding::Unbound(Unbound::NoEntry)
                    }
                    (_, None) => Binding::Unbound(Unbound::InvalidEntry),
                    (_, Some(endpoint)) => match endpoint.unsupported {
                        Some(what) => Binding::Unbound(Unbound::Unsupported(what)),
                        None => Binding::Bound(endpoint),
                    },
                }
            })
            .collect();
        Adapter { contract, file, bindings }
    }

    /// The app's remote-media origin policy (09 section 12.4).
    pub(crate) fn allows_media(&self, target: &str) -> bool {
        let Some(target) = url::origin(target) else { return false };
        self.file
            .media
            .as_ref()
            .is_none_or(|origins| origins.iter().any(|origin| url::origin(origin).as_ref() == Some(&target)))
    }

    pub fn contract(&self) -> &Contract {
        &self.contract
    }

    fn find(&self, member: &str) -> Option<(&ContractMember, &Binding)> {
        let index = self.contract.members().iter().position(|m| &*m.name == member)?;
        Some((self.contract.members().get(index)?, self.bindings.get(index)?))
    }

    /// Why `member` has no binding; `None` when it has one. A name that is
    /// not a member has no entry.
    pub fn unbound(&self, member: &str) -> Option<Unbound> {
        match self.find(member) {
            Some((_, Binding::Bound(_))) => None,
            Some((_, Binding::Unbound(why))) => Some(why.clone()),
            None => Some(Unbound::NoEntry),
        }
    }

    /// The data members a bound action's handle reloads when it is terminal
    /// (04 §5.3 item 6).
    pub fn refreshes(&self, action: &str) -> &[Rc<str>] {
        match self.find(action) {
            Some((_, Binding::Bound(endpoint))) => &endpoint.refreshes,
            _ => &[],
        }
    }

    fn endpoint(&self, member: &str) -> Result<(&ContractMember, &Endpoint), Failure> {
        match self.find(member) {
            Some((m, Binding::Bound(endpoint))) => Ok((m, endpoint)),
            Some((_, Binding::Unbound(why))) => Err(unbound(member, why)),
            None => Err(unbound(member, &Unbound::NoEntry)),
        }
    }

    fn codec<'a>(&'a self, endpoint: &'a Endpoint) -> Codec<'a> {
        Codec {
            types: self.contract.types(),
            renames: Renames { entry: &endpoint.fields, global: &self.file.fields },
        }
    }

    /// The request of a call of `member` with its named `arguments` (04
    /// §12.1). A parameter with no argument is `none`. It fails with
    /// `unbound` (R7302), with `shape` (R7301) when an argument does not
    /// match its type or would change the URL's path, and with `network`
    /// (R7303) when it needs a `file`'s bytes.
    pub fn request(&self, member: &str, arguments: &[(Rc<str>, Value)]) -> Result<HttpRequest, Failure> {
        let (contract_member, endpoint) = self.endpoint(member)?;
        let codec = self.codec(endpoint);
        let argument =
            |name: &str| arguments.iter().find(|(n, _)| &**n == name).map_or(&Value::None, |(_, v)| v);
        let mut path_values: Vec<Option<String>> = vec![None; contract_member.params.len()];
        let mut query = Vec::new();
        let mut body: Option<Vec<(String, Json)>> = None;
        let mut root: Option<Json> = None;
        let mut header_params = Vec::new();
        for (index, (param, placement)) in contract_member.params.iter().zip(&endpoint.placements).enumerate()
        {
            let value = argument(&param.name);
            let write = |value: &Value| {
                codec
                    .encode(value, &param.ty, Some(&*param.name))
                    .map_err(|e| unwritable(member, &param.name, e))
            };
            match placement {
                Placement::Path => {
                    let text = scalar_text(&write(value)?).ok_or_else(|| {
                        shape(format!(
                            "The path argument `{}` of `{member}` is not a single value.",
                            param.name
                        ))
                    })?;
                    let mut encoded = String::new();
                    url::encode_component(&text, &mut encoded);
                    if let Some(slot) = path_values.get_mut(index) {
                        *slot = Some(encoded);
                    }
                }
                Placement::Query => {
                    if value.is_none() {
                        continue;
                    }
                    let json = write(value)?;
                    let items = match json {
                        Json::Array(items) => items,
                        other => vec![other],
                    };
                    for item in items {
                        if item == Json::Null {
                            continue;
                        }
                        let text = scalar_text(&item).ok_or_else(|| {
                            shape(format!(
                                "The query argument `{}` of `{member}` holds a list or record.",
                                param.name
                            ))
                        })?;
                        query.push((param.name.to_string(), text));
                    }
                }
                Placement::Body => {
                    let fields = body.get_or_insert_with(Vec::new);
                    if !value.is_none() {
                        fields.push((param.name.to_string(), write(value)?));
                    }
                }
                Placement::Root => {
                    if !value.is_none() {
                        root = Some(write(value)?);
                    }
                }
                Placement::Header(name) => {
                    if value.is_none() {
                        continue;
                    }
                    let text = scalar_text(&write(value)?)
                        .filter(|t| !t.contains(['\r', '\n', '\0']))
                        .ok_or_else(|| {
                            shape(format!(
                                "The header argument `{}` of `{member}` is not a single line.",
                                param.name
                            ))
                        })?;
                    header_params.push((name.clone(), text));
                }
            }
        }
        let url = build_url(member, endpoint, &path_values, &query)?;
        let body = root.or(body.map(Json::Object)).map(|json| json.to_text().into_bytes());
        let mut headers = self.file.headers.clone();
        headers.extend(header_params);
        headers.push(("Accept".to_string(), "application/json".to_string()));
        if body.is_some() {
            headers.push(("Content-Type".to_string(), "application/json".to_string()));
        }
        let credentials = self
            .file
            .credentials
            .iter()
            .map(|c| CredentialHeader {
                slot: c.slot.clone(),
                header: c.header.clone(),
                format: c.format.clone(),
            })
            .collect();
        Ok(HttpRequest {
            method: endpoint.method,
            url,
            headers,
            body,
            credentials,
            cookies: self.file.cookies,
            timeout: self.file.timeout,
        })
    }

    /// The value of `member`'s call from its complete response: `status`
    /// and the body's bytes (04 §12.2). An error response fails with the
    /// kind the `errors` map names for its status, or with `unknown`; a
    /// 2xx body that does not match the result fails with `shape` (R7301).
    pub fn respond(&self, member: &str, status: u16, body: &[u8]) -> Result<Value, Failure> {
        let (contract_member, endpoint) = self.endpoint(member)?;
        if body.len() > RESPONSE_SIZE {
            return Err(too_large(member));
        }
        if let Some((_, kind)) = endpoint.errors.iter().find(|(code, _)| *code == status) {
            return Err(Failure::http(kind, status, body));
        }
        if !(200..300).contains(&status) {
            return Err(Failure::http(UNKNOWN, status, body));
        }
        let ty = &contract_member.result;
        if *ty == Type::None {
            return Ok(Value::None);
        }
        let result_shape =
            |what: String| shape(format!("The result of `{member}` does not match `{ty}`: {what}."));
        let text =
            std::str::from_utf8(body).map_err(|_| result_shape("the body is not UTF-8".to_string()))?;
        let json = tree::parse(text, MAX_DEPTH).map_err(|e| {
            let described = e.to_string();
            result_shape(format!(
                "the body is not JSON ({})",
                described.split(" at byte").next().unwrap_or_default()
            ))
        })?;
        let Some(value) = endpoint.result.resolve(&json) else {
            return Err(result_shape(format!("the body has no value at `{}`", endpoint.result.text())));
        };
        self.codec(endpoint).decode(text, value, ty, Some("result")).map_err(|mismatch| {
            let at = format!("{}{}", endpoint.result.text(), mismatch.pointer());
            match at.is_empty() {
                true => result_shape(format!("the body is not {}", mismatch.expected)),
                false => result_shape(format!("`{at}` is not {}", mismatch.expected)),
            }
        })
    }

    /// The value of `member`'s call from the parts of its response, at its
    /// `end` part. A response over RESPONSE_SIZE or without a `head` fails
    /// with `network`.
    pub fn finish(&self, member: &str, response: &ResponseBody) -> Result<Value, Failure> {
        self.endpoint(member)?;
        if response.too_large() {
            return Err(too_large(member));
        }
        match response.status() {
            Some(status) => self.respond(member, status, response.bytes()),
            None => Err(Failure::network()),
        }
    }
}

fn unbound(member: &str, why: &Unbound) -> Failure {
    Failure::engine(UNBOUND, "R7302", format!("`{member}` has no binding: {}.", why.reason()))
}

fn shape(message: String) -> Failure {
    Failure::engine(SHAPE, "R7301", message)
}

fn too_large(member: &str) -> Failure {
    Failure::engine(
        NETWORK,
        "R7303",
        format!("The response of `{member}` is larger than {RESPONSE_SIZE} bytes."),
    )
}

fn unwritable(member: &str, param: &str, error: Unwritable) -> Failure {
    match error {
        Unwritable::Shape(mismatch) => {
            let at = mismatch.pointer();
            let place = if at.is_empty() { String::new() } else { format!(" at `{at}`") };
            shape(format!("The argument `{param}` of `{member}` is not {}{place}.", mismatch.expected))
        }
        Unwritable::File => Failure::engine(
            NETWORK,
            "R7303",
            format!(
                "The argument `{param}` of `{member}` needs the bytes of a `file`, which the core does not hold."
            ),
        ),
    }
}

/// The text form of a JSON scalar (04 §12.1 item 1): a text as it is, a
/// number in its shortest form, `true` or `false`. `None` for `null`, a
/// list and an object.
fn scalar_text(json: &Json) -> Option<String> {
    match json {
        Json::String(text) => Some(text.clone()),
        Json::Number(x) => Some(format_number(*x)),
        Json::Bool(b) => Some(b.to_string()),
        Json::Null | Json::Array(_) | Json::Object(_) => None,
    }
}

/// The URL with its path parameters and query. A path parameter can never
/// change the path: its value is percent-encoded, and a path segment it
/// stands in that comes out empty, `.` or `..` fails with `shape`.
fn build_url(
    member: &str,
    endpoint: &Endpoint,
    path_values: &[Option<String>],
    query: &[(String, String)],
) -> Result<String, Failure> {
    let mut out = String::new();
    let mut in_query = false;
    // The byte ranges of the parameters in the path.
    let mut filled: Vec<(usize, usize)> = Vec::new();
    for part in &endpoint.url {
        match part {
            UrlPart::Text(text) => {
                in_query = in_query || text.contains('?');
                out.push_str(text);
            }
            UrlPart::Param(index) => {
                let value = path_values.get(*index).cloned().flatten().unwrap_or_default();
                let start = out.len();
                out.push_str(&value);
                if !in_query {
                    filled.push((start, out.len()));
                }
            }
        }
    }
    let path_end = out.find('?').unwrap_or(out.len());
    let path_start = url::absolute(&out).map_or(0, |a| a.authority_end);
    let mut segment_start = path_start;
    for (offset, c) in
        out.get(path_start..path_end).unwrap_or_default().char_indices().chain([(path_end - path_start, '/')])
    {
        if c != '/' {
            continue;
        }
        let segment_end = path_start + offset;
        let segment = out.get(segment_start..segment_end).unwrap_or_default();
        let holds_param = filled.iter().any(|&(start, end)| start >= segment_start && end <= segment_end);
        if holds_param && matches!(segment, "" | "." | "..") {
            return Err(shape(format!(
                "A path argument of `{member}` makes the path segment `{segment}`, which would change the path."
            )));
        }
        segment_start = segment_end + 1;
    }
    for (index, (name, value)) in query.iter().enumerate() {
        out.push(if index == 0 && !out.contains('?') { '?' } else { '&' });
        url::encode_component(name, &mut out);
        out.push('=');
        url::encode_component(value, &mut out);
    }
    Ok(out)
}
