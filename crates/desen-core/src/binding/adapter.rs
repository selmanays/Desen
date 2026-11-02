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
    Bound(Box<Endpoint>),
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
/// Multipart parts retain their order; the shell chooses the boundary.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// A JSON body.
    pub body: Option<Vec<u8>>,
    /// Present for a multipart body, including an empty body. No JSON body
    /// or Content-Type header accompanies it; the shell adds its boundary.
    pub multipart: Option<Vec<desen_frame::BodyPart>>,
    pub credentials: Vec<CredentialHeader>,
    pub cookies: bool,
    pub stream: Option<desen_frame::HttpStream>,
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
                        None => Binding::Bound(Box::new(endpoint)),
                    },
                }
            })
            .collect();
        Adapter { contract, file, bindings }
    }

    pub fn contract(&self) -> &Contract {
        &self.contract
    }

    pub(crate) fn allows_image(&self, source: &str) -> bool {
        super::image_url(source) && self.file.allows_download(source)
    }

    pub(crate) fn allows_download(&self, source: &str) -> bool {
        self.file.allows_download(source)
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
        self.request_at(member, arguments, &super::PagePosition::Start)
    }

    pub fn page_request(
        &self,
        member: &str,
        arguments: &[(Rc<str>, Value)],
        position: &super::PagePosition,
    ) -> Result<HttpRequest, Failure> {
        self.request_at(member, arguments, position)
    }

    fn request_at(
        &self,
        member: &str,
        arguments: &[(Rc<str>, Value)],
        position: &super::PagePosition,
    ) -> Result<HttpRequest, Failure> {
        let (contract_member, endpoint) = self.endpoint(member)?;
        let codec = self.codec(endpoint);
        let argument =
            |name: &str| arguments.iter().find(|(n, _)| &**n == name).map_or(&Value::None, |(_, v)| v);
        let mut path_values: Vec<Option<String>> = vec![None; contract_member.params.len()];
        let mut query = Vec::new();
        let mut body: Option<Vec<(String, Json)>> = None;
        let mut root: Option<Json> = None;
        let mut header_params = Vec::new();
        let mut multipart = endpoint.multipart.then(Vec::new);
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
                Placement::Body if endpoint.multipart => {
                    if !value.is_none() {
                        multipart_parts(
                            member,
                            &param.name,
                            value,
                            &param.ty,
                            &codec,
                            multipart.get_or_insert_with(Vec::new),
                        )?;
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
        if endpoint.stream == Some(desen_frame::HttpStream::WebSocket) {
            headers.clear();
        }
        let credentials = self
            .file
            .credentials
            .iter()
            .filter(|_| endpoint.stream != Some(desen_frame::HttpStream::WebSocket))
            .map(|c| CredentialHeader {
                slot: c.slot.clone(),
                header: c.header.clone(),
                format: c.format.clone(),
            })
            .collect();
        let mut request = HttpRequest {
            method: endpoint.method,
            url,
            headers,
            body,
            multipart,
            credentials,
            cookies: self.file.cookies,
            stream: endpoint.stream,
            timeout: self.file.timeout,
        };
        if let Some(page) = &endpoint.page {
            self.page_parameters(member, endpoint, page, position, &mut request)?;
        }
        Ok(request)
    }

    /// The value of `member`'s call from its complete response: `status`
    /// and the body's bytes (04 §12.2). An error response fails with the
    /// kind the `errors` map names for its status, or with `unknown`; a
    /// 2xx body that does not match the result fails with `shape` (R7301).
    pub fn respond(&self, member: &str, status: u16, body: &[u8]) -> Result<Value, Failure> {
        self.respond_at(member, status, body, &super::PagePosition::Start).map(|reply| reply.value)
    }

    fn respond_at(
        &self,
        member: &str,
        status: u16,
        body: &[u8],
        position: &super::PagePosition,
    ) -> Result<super::PageReply, Failure> {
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
            return Ok(super::PageReply { value: Value::None, more: false, next: None });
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
        let pointer = endpoint.page.as_ref().map_or(&endpoint.result, |page| &page.items);
        let Some(value) = pointer.resolve(&json) else {
            return Err(result_shape(format!("the body has no value at `{}`", pointer.text())));
        };
        let value = self.codec(endpoint).decode(text, value, ty, Some("result")).map_err(|mismatch| {
            let at = format!("{}{}", pointer.text(), mismatch.pointer());
            match at.is_empty() {
                true => result_shape(format!("the body is not {}", mismatch.expected)),
                false => result_shape(format!("`{at}` is not {}", mismatch.expected)),
            }
        })?;
        let (more, next) = match &endpoint.page {
            None => (false, None),
            Some(page) => {
                let Value::List(items) = &value else {
                    return Err(result_shape("page items are not a list".into()));
                };
                let count = items.len() as u64;
                use super::page::{PageKind, PagePosition};
                match page.kind {
                    PageKind::Cursor => {
                        let next = page.next.as_ref().and_then(|pointer| pointer.resolve(&json));
                        let next = next
                            .map(|next| self.codec(endpoint).decode(text, next, &Type::Any, None))
                            .transpose()
                            .map_err(|_| result_shape("the next cursor is invalid".into()))?;
                        let next = next.filter(|value| !value.is_none()).map(PagePosition::Cursor);
                        (next.is_some(), next)
                    }
                    PageKind::Offset => {
                        let offset = match position {
                            PagePosition::Offset(offset) => *offset,
                            _ => 0,
                        };
                        (page.size == Some(count), Some(PagePosition::Offset(offset.saturating_add(count))))
                    }
                    PageKind::Number => {
                        let number = match position {
                            PagePosition::Number(number) => *number,
                            _ => 1,
                        };
                        (page.size == Some(count), Some(PagePosition::Number(number.saturating_add(1))))
                    }
                }
            }
        };
        Ok(super::PageReply { value, more, next })
    }

    fn page_parameters(
        &self,
        member: &str,
        endpoint: &Endpoint,
        page: &super::page::Page,
        position: &super::PagePosition,
        request: &mut HttpRequest,
    ) -> Result<(), Failure> {
        use super::page::{PageKind, PagePosition};
        let cursor = match (page.kind, position) {
            (PageKind::Cursor, PagePosition::Cursor(value)) => Some(
                self.codec(endpoint)
                    .encode(value, &Type::Any, None)
                    .map_err(|error| unwritable(member, &page.param, error))?,
            ),
            (PageKind::Cursor, _) => None,
            (PageKind::Offset, PagePosition::Offset(value))
            | (PageKind::Number, PagePosition::Number(value)) => Some(Json::Number(*value as f64)),
            (PageKind::Offset, _) => Some(Json::Number(0.0)),
            (PageKind::Number, _) => Some(Json::Number(1.0)),
        };
        let mut parameters = Vec::new();
        if let Some(value) = cursor {
            parameters.push((page.param.clone(), value));
        }
        if let (Some(name), Some(size)) = (&page.size_param, page.size) {
            parameters.push((name.clone(), Json::Number(size as f64)));
        }
        if parameters.is_empty() {
            return Ok(());
        }
        if matches!(request.method, Method::Get | Method::Delete) {
            for (name, value) in parameters {
                let value = scalar_text(&value).ok_or_else(|| {
                    shape(format!("The page argument `{name}` of `{member}` is not a scalar."))
                })?;
                request.url.push(if request.url.contains('?') { '&' } else { '?' });
                url::encode_component(&name, &mut request.url);
                request.url.push('=');
                url::encode_component(&value, &mut request.url);
            }
        } else if let Some(parts) = request.multipart.as_mut() {
            for (name, value) in parameters {
                parts.push(desen_frame::BodyPart {
                    name,
                    filename: None,
                    mime_type: "application/json".to_string(),
                    content: desen_frame::PartContent::Bytes(value.to_text().into_bytes()),
                });
            }
        } else {
            if endpoint.placements.contains(&Placement::Root) {
                return Err(shape(format!(
                    "The paginated member `{member}` cannot add body page parameters beside a root argument."
                )));
            }
            let mut fields = match request.body.as_ref() {
                Some(bytes) => match crate::base::json::parse(
                    std::str::from_utf8(bytes).map_err(|_| Failure::network())?,
                )
                .map_err(|_| Failure::network())?
                {
                    Json::Object(fields) => fields,
                    _ => return Err(Failure::network()),
                },
                None => Vec::new(),
            };
            fields.extend(parameters);
            request.body = Some(Json::Object(fields).to_text().into_bytes());
            if !request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
                request.headers.push(("Content-Type".into(), "application/json".into()));
            }
        }
        Ok(())
    }

    /// Secret values leave in host requests, never as runtime Values.
    /// The response body is transient; missing/non-text pointers do not
    /// alter the slot or the typed action result (04 §12.2 items 6–7).
    pub(crate) fn credential_requests(
        &self,
        member: &str,
        response: &ResponseBody,
    ) -> Vec<desen_frame::Request> {
        let Ok((_, endpoint)) = self.endpoint(member) else {
            return Vec::new();
        };
        if response.too_large() || !response.status().is_some_and(|status| (200..300).contains(&status)) {
            return Vec::new();
        }
        let mut out = Vec::new();
        if !endpoint.store.is_empty()
            && let Ok(text) = std::str::from_utf8(response.bytes())
            && let Ok(json) = tree::parse(text, MAX_DEPTH)
        {
            for (slot, pointer) in &endpoint.store {
                let Some(value) = pointer.resolve(&json).and_then(|value| value.as_str()) else {
                    continue;
                };
                let Some(credential) =
                    self.file.credentials.iter().find(|credential| &credential.slot == slot)
                else {
                    continue;
                };
                out.push(desen_frame::Request::CredentialStore {
                    slot: slot.clone(),
                    value: desen_frame::CredentialValue::new(value),
                    persist: credential.persist,
                });
            }
        }
        if !endpoint.clear.is_empty() {
            out.push(desen_frame::Request::CredentialClear { slots: endpoint.clear.clone() });
        }
        out
    }

    pub fn finish_page(
        &self,
        member: &str,
        response: &ResponseBody,
        position: &super::PagePosition,
    ) -> Result<super::PageReply, Failure> {
        self.endpoint(member)?;
        if response.too_large() {
            return Err(too_large(member));
        }
        self.respond_at(member, response.status().ok_or_else(Failure::network)?, response.bytes(), position)
    }

    /// Decodes one complete stream chunk through the ordinary contract
    /// codec; stream framing has no second JSON/type implementation.
    pub(crate) fn stream_chunk(&self, member: &str, body: &[u8]) -> Result<Value, Failure> {
        let (contract_member, endpoint) = self.endpoint(member)?;
        let Type::Stream(inner) = super::expand(&contract_member.result, self.contract.types()) else {
            return Err(shape(format!("`{member}` does not stream its result.")));
        };
        if body.len() > RESPONSE_SIZE {
            return Err(too_large(member));
        }
        let text =
            std::str::from_utf8(body).map_err(|_| shape(format!("The chunk of `{member}` is not UTF-8.")))?;
        let json = tree::parse(text, MAX_DEPTH)
            .map_err(|_| shape(format!("The chunk of `{member}` is not JSON.")))?;
        let value = endpoint
            .result
            .resolve(&json)
            .ok_or_else(|| shape(format!("The chunk of `{member}` has no result.")))?;
        self.codec(endpoint)
            .decode(text, value, &inner, Some("result"))
            .map_err(|_| shape(format!("The chunk of `{member}` does not match its contract.")))
    }

    pub(crate) fn stream_head(&self, member: &str, status: u16) -> Result<(), Failure> {
        let (_, endpoint) = self.endpoint(member)?;
        if endpoint.errors.iter().any(|(code, _)| *code == status)
            || !((200..300).contains(&status)
                || endpoint.stream == Some(desen_frame::HttpStream::WebSocket) && status == 101)
        {
            return Err(Failure::network());
        }
        Ok(())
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

/// Only a declared file or list of files makes binary parts. Other body
/// parameters use the ordinary typed codec, including entry field renames.
fn multipart_parts(
    member: &str,
    name: &str,
    value: &Value,
    ty: &Type,
    codec: &Codec<'_>,
    parts: &mut Vec<desen_frame::BodyPart>,
) -> Result<(), Failure> {
    use desen_frame::{BodyPart, PartContent};
    let mut ty = super::expand(ty, codec.types);
    let mut seen = Vec::new();
    while let Type::Optional(inner) = ty {
        if seen.contains(&inner) {
            return Err(shape(format!("The argument `{name}` of `{member}` has no concrete file type.")));
        }
        seen.push(inner.clone());
        ty = super::expand(&inner, codec.types);
    }
    let files = match (&ty, value) {
        (Type::File, Value::File(file)) => Some(vec![file]),
        (Type::List(inner), Value::List(files)) if super::expand(inner, codec.types) == Type::File => Some(
            files
                .iter()
                .map(|file| match file {
                    Value::File(file) => Ok(file),
                    _ => Err(shape(format!("The argument `{name}` of `{member}` is not a list of files."))),
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        _ => None,
    };
    if let Some(files) = files {
        for file in files {
            if file.mime_type().contains(['\r', '\n', '\0']) {
                return Err(shape(format!("The file argument `{name}` of `{member}` is not a usable file.")));
            }
            let content = match file.shell_reference() {
                Some(reference) => PartContent::File(desen_frame::File {
                    reference,
                    name: file.name().to_string(),
                    mime_type: file.mime_type().to_string(),
                    size: file.size(),
                    bytes: None,
                }),
                None => PartContent::Bytes(
                    file.bytes()
                        .ok_or_else(|| {
                            Failure::engine(
                                "network",
                                "R7303",
                                format!("The file argument `{name}` of `{member}` has no available bytes."),
                            )
                        })?
                        .to_vec(),
                ),
            };
            parts.push(BodyPart {
                name: name.to_string(),
                filename: Some(file.name().to_string()),
                mime_type: file.mime_type().to_string(),
                content,
            });
        }
    } else {
        let json = codec.encode(value, &ty, Some(name)).map_err(|e| unwritable(member, name, e))?;
        parts.push(BodyPart {
            name: name.to_string(),
            filename: None,
            mime_type: "application/json".to_string(),
            content: PartContent::Bytes(json.to_text().into_bytes()),
        });
    }
    Ok(())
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

#[cfg(test)]
impl Adapter {
    pub(crate) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::*;
        // Endpoint/Binding contain only immutable strings, numeric positions,
        // pointers and type/schema data; no native runtime references.
        record([
            ("input", self.file.oracle_input()),
            ("bindings", text(&format!("{:?}", self.bindings))),
            (
                "contract",
                sequence(self.contract.members().iter().map(|m| {
                    record([
                        ("identity", text(&m.identity())),
                        (
                            "params",
                            sequence(m.params.iter().map(|p| {
                                record([("name", text(&p.name)), ("type", text(&p.ty.to_string()))])
                            })),
                        ),
                        ("result", text(&m.result.to_string())),
                        ("errors", sequence(m.errors.iter().map(|e| text(e)))),
                        ("paginated", boolean(m.paginated)),
                        ("progress", boolean(m.progress)),
                    ])
                })),
            ),
        ])
    }
}
