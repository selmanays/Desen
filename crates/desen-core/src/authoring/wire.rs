//! Protocol 1 requests are `{ api: 1, id?: scalar, method, ... }`.
//! Numeric IDs are safe signed decimal integers, without a fraction,
//! exponent or negative zero. Other JSON numbers keep engine semantics.
//! Responses always carry `{ api, id, revision, ok, result? , error? }`.
//! `capabilities.methods` lists the methods the session offers; a request
//! for another method of the protocol is `method-not-offered`, before it
//! runs and without a change.
//! `open.files` maps relative paths to UTF-8 source or `{base64, mime?}`.
//! An optional `open.scope` is `{mode, roots?, additions?}`; a session opened
//! with one refuses another `open` and every out-of-scope candidate with
//! `{code,identity,change,reason}` findings as the error's diagnostics.
//! Snapshots report the session's `scope`, or null.
//! `inspect` and `format` return canonical files and the existing identity line
//! map, without mutating the document. `check` distinguishes language diagnostics
//! from the compiler's current unsupported-use diagnostics. `review` returns
//! `{findings:[{code,identity,related,message,blocking}],blocking}` for the
//! change from the opened document to the accepted one; `identity` is null
//! when a finding names no node.
//! `changes {after?}` returns `{sequence,acknowledged,checkpoints,pending}`:
//! the verified checkpoints with a sequence above `after` (default the
//! acknowledged one, 0 until a host acknowledges a save), each
//! `{sequence,transactions,commands,page,selection,files,added,removed,changed,review}`
//! with `files` as `[{path,before,after}]` and each side `{sha256,bytes}` or
//! null; and `pending` as `{transactions,blocking,errors,unsupported,refusal}`.
//! An `after` above the last sequence is `unknown-checkpoint`, one below
//! the acknowledged sequence `acknowledged-checkpoint`. `change-set` returns
//! one such record composing every checkpoint after the acknowledged one
//! from its end, or from the opened document. An `apply` the journal could
//! not hold is refused with `journal-full` before it is accepted: its
//! commands, encoded as here, do not read back, or the record its pending
//! transactions close into would not fit the budget.
//! `outline` returns a bounded structural summary of the authored lines:
//! `{manifest,pages,templates,collections,types,members,assets,diagnostics,truncated}`.
//! `subtree {target}` returns `{identity,text,lines,truncated}` for one node
//! of the line map or one `.dsn` file; an unknown target is `unknown-identity`.
//! With a work scope, `options` offers only the choices whose candidates the
//! scope admits.
//!
//! `apply` and `preview` require `expected_revision` text and `commands` array;
//! `atomic` defaults to true. With false, exactly one command uses `run-command`.
//! Optional `page`/`selection` override that request's command context; null
//! clears it. Commands use JSON primitives/containers; symbol-typed command
//! fields are strings. Any Desen value may instead use `{"$desen":"source"}`;
//! this explicit low-level input uses the existing parser, not a value builder.
//! Type nodes in command values use `{"$type":"source"}`; they call the existing
//! type parser even when their target is a declaration field rather than a line.
//! `preview` returns one retained `proposal` token plus a snapshot. `apply` can
//! commit that exact candidate by token and revision, without command fields.
//! Successful state changes invalidate the token; the next preview replaces it.
//! `complete` takes the same `query` as `options`, an offered free `input` label,
//! literal `text` and `expected_revision`. Existing `Editor::complete` validates
//! it globally and returns a preview token; applying that token commits it.
//! `builder-start {expected_revision,target}` starts the shared typed builder.
//! `builder-references {expected_revision,builder,path}` browses offered entry
//! IDs without answering a value hole. `builder-use-reference` uses that same
//! path only if its terminal passes the whole draft's checker and judge.
//! `builder-answer {expected_revision,builder,choice,text?}` answers one question;
//! every answer rotates the sole retained builder token. Responses contain
//! `{builder,target,draft:{$desen:source},question:{expected,choices:[{id,label,input}]}|question:null}`.
//! Choice IDs are opaque text; literal choices require raw `text`, other choices
//! reject it. `builder-finish {expected_revision,builder}` returns a proposal
//! token only after all parts are complete. Accepted edits invalidate builders.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::base::{
    base64,
    json::{self, Json},
};
use crate::diag::Diagnostic;
use crate::editor::Rejection;
use crate::eval::{EvalError, diagnostic_value, limits, package_map::Unfit};
use crate::syntax::{self, document::Content};
use crate::types::{Type, TypeEnv, TypeName};
use crate::value::{FileRef, Record, Value};

pub(super) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub(super) struct Error {
    pub code: &'static str,
    pub message: String,
    pub diagnostics: Json,
    pub draft: Option<Json>,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), diagnostics: Json::Array(Vec::new()), draft: None }
    }

    pub fn diagnostics(code: &'static str, message: impl Into<String>, diagnostics: Vec<Diagnostic>) -> Self {
        Self { code, message: message.into(), diagnostics: diagnostics_json(&diagnostics), draft: None }
    }

    pub fn eval(error: EvalError) -> Self {
        Self::diagnostics(
            "evaluation-failed",
            error.message.clone(),
            vec![Diagnostic::new(error.code, error.message)],
        )
    }

    pub fn rejection(error: Rejection) -> Self {
        Self::diagnostics("command-refused", error.message, error.diagnostics)
    }

    pub fn unfit(error: Unfit) -> Self {
        let message = match error {
            Unfit::Type(message) => message,
            Unfit::Unprintable => "The document has no canonical form.".to_string(),
        };
        Self::new("unprintable-document", message)
    }

    pub fn json(self) -> Json {
        let mut fields = vec![
            ("code", text(self.code)),
            ("message", text(&self.message)),
            ("diagnostics", self.diagnostics),
        ];
        if let Some(draft) = self.draft {
            fields.push(("draft", draft));
        }
        object(fields)
    }
}

pub(super) fn text(value: &str) -> Json {
    Json::String(value.to_string())
}

pub(super) fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
}

pub(super) fn required<'a>(value: &'a Json, field: &str) -> Result<&'a Json> {
    value.get(field).ok_or_else(|| Error::new("invalid-request", format!("The request needs `{field}`.")))
}

pub(super) fn required_text<'a>(value: &'a Json, field: &str) -> Result<&'a str> {
    match required(value, field)? {
        Json::String(text) => Ok(text),
        _ => Err(Error::new("invalid-request", format!("`{field}` must be a text."))),
    }
}

pub(super) fn optional_text<'a>(value: &'a Json, field: &str) -> Result<Option<&'a str>> {
    match value.get(field) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text)),
        _ => Err(Error::new("invalid-request", format!("`{field}` must be a text or null."))),
    }
}

pub(super) fn optional_bool(value: &Json, field: &str) -> Result<Option<bool>> {
    match value.get(field) {
        None => Ok(None),
        Some(Json::Bool(value)) => Ok(Some(*value)),
        _ => Err(Error::new("invalid-request", format!("`{field}` must be a boolean."))),
    }
}

pub(super) fn optional_context(value: &Json, field: &str, current: Option<&str>) -> Result<Option<Value>> {
    if value.get(field).is_none() {
        Ok(current.map(Value::text))
    } else {
        Ok(optional_text(value, field)?.map(Value::text))
    }
}

pub(super) fn fields<'a>(value: &'a Json, allowed: &[&str]) -> Result<&'a [(String, Json)]> {
    let Json::Object(members) = value else {
        return Err(Error::new("invalid-request", "A JSON object is required."));
    };
    let mut names = BTreeSet::new();
    for (name, _) in members {
        if !names.insert(name) {
            return Err(Error::new("invalid-request", format!("`{name}` is repeated.")));
        }
        if !allowed.contains(&name.as_str()) {
            return Err(Error::new("invalid-request", format!("`{name}` is not a field of this request.")));
        }
    }
    Ok(members)
}

pub(super) fn request_id(request: &Json) -> Result<Json> {
    let id = request.get("id").cloned().unwrap_or(Json::Null);
    let valid = match &id {
        Json::Null | Json::Bool(_) | Json::String(_) => true,
        Json::Number(value) => {
            value.is_finite()
                && value.fract() == 0.0
                && value.abs() <= 9_007_199_254_740_991.0
                && !(*value == 0.0 && value.is_sign_negative())
        }
        _ => false,
    };
    if valid { Ok(id) } else { Err(invalid_id()) }
}

fn invalid_id() -> Error {
    Error::new("invalid-request", "The request id must be null, boolean, text, or a safe decimal integer.")
}

pub(super) fn read_request(input: &[u8]) -> Result<Json> {
    let source = std::str::from_utf8(input).map_err(|error| {
        Error::new(
            "invalid-json",
            json::JsonError { kind: json::JsonErrorKind::InvalidUtf8, offset: error.valid_up_to() }
                .to_string(),
        )
    })?;
    let (request, spans) = json::parse_with_spans(source, json::MAX_DEPTH)
        .map_err(|error| Error::new("invalid-json", error.to_string()))?;
    request_id(&request)?;
    if let Json::Object(fields) = &request {
        let mut at = 1;
        for (name, value) in fields {
            at += 1; // The member name precedes its value in the parser's spans.
            if name == "id" && matches!(value, Json::Number(_)) {
                let token =
                    spans.get(at).and_then(|&(start, end)| source.get(start..end)).unwrap_or_default();
                let digits = token.strip_prefix('-').unwrap_or(token);
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) || token == "-0" {
                    return Err(invalid_id());
                }
            }
            skip_spans(value, &mut at);
        }
    }
    Ok(request)
}

fn skip_spans(value: &Json, at: &mut usize) {
    *at += 1;
    match value {
        Json::Array(items) => items.iter().for_each(|value| skip_spans(value, at)),
        Json::Object(fields) => {
            for (_, value) in fields {
                *at += 1;
                skip_spans(value, at);
            }
        }
        _ => {}
    }
}

pub(super) fn validate_request(request: &Json) -> Result<()> {
    let method = required_text(request, "method")?;
    let mut allowed = vec!["api", "id", "method"];
    allowed.extend_from_slice(match method {
        "capabilities" | "inspect" | "check" | "format" | "review" | "change-set" | "outline" => &[][..],
        "changes" => &["after"],
        "subtree" => &["target"],
        "open" => &["files", "expected_revision", "scope"],
        "options" => &["query"],
        "complete" => &["query", "input", "text", "expected_revision"],
        "builder-start" => &["target", "part", "expected_revision"],
        "builder-answer" => &["builder", "choice", "text", "expected_revision"],
        "builder-finish" => &["builder", "expected_revision"],
        "builder-references" | "builder-use-reference" => &["builder", "path", "expected_revision"],
        "builder-reference-operation" => &["builder", "path", "operation", "expected_revision"],
        "builder-reference-back" => &["builder", "path", "expected_revision"],
        "builder-reference-cancel" => &["builder", "expected_revision"],
        "value-controls" => &["target"],
        "tokens-import" => &["files", "tokens", "resolver", "expected_revision"],
        "tokens-export" => &["collections"],
        "preview" | "apply" => &["commands", "expected_revision", "atomic", "page", "selection", "proposal"],
        _ => return Err(Error::new("unsupported-method", "This authoring method is not implemented.")),
    });
    fields(request, &allowed)?;
    if request.get("api") != Some(&Json::Number(f64::from(super::API_VERSION))) {
        return Err(Error::new("unsupported-api", "This engine accepts authoring API version 1."));
    }
    request_id(request)?;
    Ok(())
}

fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\0', '\\'])
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The DTCG texts of `tokens-import`: an object from a safe relative path
/// to a UTF-8 text, as `open` names its files.
pub(super) fn read_texts(value: &Json) -> Result<Vec<(String, String)>> {
    let Json::Object(entries) = value else {
        return Err(Error::new("invalid-request", "`files` is an object from path to text."));
    };
    limits::check_entries(entries.len()).map_err(Error::eval)?;
    let mut paths = BTreeSet::new();
    entries
        .iter()
        .map(|(path, text)| {
            if !safe_path(path) || !paths.insert(path) {
                return Err(Error::new(
                    "invalid-request",
                    "File paths must be unique, relative and traversal-free.",
                ));
            }
            match text {
                Json::String(text) => {
                    limits::check_text(text).map_err(Error::eval)?;
                    Ok((path.clone(), text.clone()))
                }
                _ => Err(Error::new("invalid-request", format!("`{path}` must be a UTF-8 text."))),
            }
        })
        .collect()
}

pub(super) fn read_files(value: &Json) -> Result<Vec<(String, Content)>> {
    let Json::Object(entries) = value else {
        return Err(Error::new("invalid-request", "Files must be an object keyed by relative path."));
    };
    limits::check_entries(entries.len()).map_err(Error::eval)?;
    let mut paths = BTreeSet::new();
    entries
        .iter()
        .map(|(path, content)| {
            if !safe_path(path) || !paths.insert(path) {
                return Err(Error::new(
                    "invalid-request",
                    "File paths must be unique, relative and traversal-free.",
                ));
            }
            let content = match content {
                Json::String(source) => {
                    limits::check_text(source).map_err(Error::eval)?;
                    Content::Text(source.as_str().into())
                }
                Json::Object(_) => {
                    fields(content, &["base64", "mime"])?;
                    let source = required_text(content, "base64")?;
                    let bytes = base64::decode(source).ok_or_else(|| {
                        Error::new("invalid-request", "File bytes must use canonical padded base64.")
                    })?;
                    let mime = optional_text(content, "mime")?.unwrap_or("application/octet-stream");
                    let name = path.rsplit('/').next().unwrap_or(path);
                    Content::File(FileRef::new(name, mime, bytes))
                }
                _ => return Err(Error::new("invalid-request", "A file needs source text or base64 bytes.")),
            };
            Ok((path.clone(), content))
        })
        .collect()
}

pub(super) fn files_json(files: &BTreeMap<String, Content>) -> Result<Json> {
    let files = files
        .iter()
        .map(|(path, content)| {
            let content = match content {
                Content::Text(source) => text(source),
                Content::File(file) => object(vec![
                    (
                        "base64",
                        text(&base64::encode(file.bytes().ok_or_else(|| {
                            Error::new("unreadable-file", "A package file has no available bytes.")
                        })?)),
                    ),
                    ("mime", text(file.mime_type())),
                ]),
            };
            Ok((path.clone(), content))
        })
        .collect::<Result<_>>()?;
    Ok(Json::Object(files))
}

pub(super) fn diagnostics_json(diagnostics: &[Diagnostic]) -> Json {
    Json::Array(
        diagnostics
            .iter()
            .map(|diagnostic| {
                // Diagnostic records contain only the JSON-compatible leaf types.
                value_json(&diagnostic_value(diagnostic)).unwrap_or(Json::Null)
            })
            .collect(),
    )
}

pub(super) fn value_json(value: &Value) -> Result<Json> {
    Ok(match value {
        Value::None => Json::Null,
        Value::Boolean(value) => Json::Bool(*value),
        Value::Number(value) | Value::Time(value) => Json::Number(*value),
        Value::Text(value) | Value::Symbol(value) | Value::Path(value) => text(value),
        Value::List(items) => Json::Array(items.iter().map(value_json).collect::<Result<_>>()?),
        Value::Record(record) => Json::Object(
            record
                .iter()
                .map(|(key, value)| Ok((key.to_string(), value_json(value)?)))
                .collect::<Result<_>>()?,
        ),
        Value::File(file) => object(vec![
            ("name", text(file.name())),
            (
                "base64",
                text(&base64::encode(
                    file.bytes()
                        .ok_or_else(|| Error::new("unreadable-file", "The file has no available bytes."))?,
                )),
            ),
            ("mime", text(file.mime_type())),
        ]),
        value => {
            let source = syntax::format_value("", value, true)
                .ok_or_else(|| Error::new("unprintable-value", "The value has no source form."))?;
            object(vec![("$desen", text(&source))])
        }
    })
}

pub(super) fn read_commands(value: &Json) -> Result<Value> {
    let Json::Array(commands) = value else {
        return Err(Error::new("invalid-request", "Commands must be a JSON array."));
    };
    read_command_list(&commands.iter().collect::<Vec<_>>())
}

/// The commands of a JSON array's `commands` items, as [`read_commands`]
/// reads them.
pub(super) fn read_command_list(commands: &[&Json]) -> Result<Value> {
    limits::check_entries(commands.len()).map_err(Error::eval)?;
    let types = crate::check::engine_types();
    let command_type = Type::Named(TypeName::engine("Command"));
    let commands = commands
        .iter()
        .map(|command| {
            let key = command
                .get("target")
                .and_then(|target| match target {
                    Json::String(target) => {
                        crate::editor::LineRef::from_identity(target).map(|line| line.key)
                    }
                    _ => None,
                })
                .unwrap_or_default();
            read_value(command, &command_type, &types, &key, false, true)
        })
        .collect::<Result<Vec<_>>>()?;
    limits::list(commands).map_err(Error::eval)
}

pub(super) fn commands_json(value: &Value) -> Result<Json> {
    let Value::List(commands) = value else {
        return Err(Error::new("invalid-transaction", "A command transaction needs a list."));
    };
    let commands = commands
        .iter()
        .map(|command| {
            let Value::Record(fields) = command else {
                return Err(Error::new("invalid-transaction", "An editor command must be a record."));
            };
            let key = fields
                .get("target")
                .and_then(|target| match target {
                    Value::Text(target) => crate::editor::LineRef::from_identity(target).map(|line| line.key),
                    _ => None,
                })
                .unwrap_or_default();
            let fields = fields
                .iter()
                .map(|(name, value)| {
                    let value = if name.as_ref() == "type"
                        && !value.as_node().is_some_and(|node| {
                            node.is_type() || matches!(node, crate::syntax::node::Node::Hole)
                        }) {
                        // Unused command fields still accept plain data. A
                        // source tag here would select the type parser on replay.
                        match value {
                            Value::None
                            | Value::Boolean(_)
                            | Value::Number(_)
                            | Value::Text(_)
                            | Value::List(_)
                            | Value::Record(_) => data_json(value)?,
                            _ => {
                                return Err(Error::new(
                                    "invalid-transaction",
                                    "This plain type field has no lossless JSON representation.",
                                ));
                            }
                        }
                    } else if matches!(name.as_ref(), "value" | "type") {
                        if value.is_none() {
                            return Ok((name.to_string(), Json::Null));
                        }
                        let key = if name.as_ref() == "value" { key.as_str() } else { "" };
                        let source = syntax::format_value(key, value, true).ok_or_else(|| {
                            Error::new("unprintable-value", "The command value has no source form.")
                        })?;
                        let tag = if value.as_node().is_some_and(|node| {
                            node.is_type()
                                || (name.as_ref() == "type"
                                    && matches!(node, crate::syntax::node::Node::Hole))
                        }) {
                            "$type"
                        } else {
                            "$desen"
                        };
                        object(vec![(tag, text(&source))])
                    } else {
                        value_json(value)?
                    };
                    Ok((name.to_string(), value))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Json::Object(fields))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Json::Array(commands))
}

fn data_json(value: &Value) -> Result<Json> {
    Ok(match value {
        Value::List(items) => Json::Array(items.iter().map(data_json).collect::<Result<_>>()?),
        Value::Record(fields) => Json::Object(
            fields
                .iter()
                .map(|(name, value)| Ok((name.to_string(), data_json(value)?)))
                .collect::<Result<_>>()?,
        ),
        Value::Symbol(_) | Value::Path(_) | Value::Expr(_) => {
            let source = syntax::format_value("", value, true)
                .ok_or_else(|| Error::new("unprintable-value", "The command data has no source form."))?;
            let tag = if value.as_node().is_some_and(|node| node.is_type()) { "$type" } else { "$desen" };
            object(vec![(tag, text(&source))])
        }
        _ => value_json(value)?,
    })
}

fn read_value(
    value: &Json,
    ty: &Type,
    types: &dyn TypeEnv,
    key: &str,
    type_node: bool,
    command_root: bool,
) -> Result<Value> {
    if let Json::Object(fields) = value
        && fields.iter().any(|(name, _)| matches!(name.as_str(), "$desen" | "$type"))
    {
        let tag = if value.get("$type").is_some() { "$type" } else { "$desen" };
        self::fields(value, &[tag])?;
        let source = required_text(value, tag)?;
        limits::check_text(source).map_err(Error::eval)?;
        return (if type_node || tag == "$type" {
            syntax::parse_type(source)
        } else {
            syntax::parse_value(key, source)
        })
        .map_err(|diagnostics| {
            Error::diagnostics(
                "value-parse-failed",
                "The Desen value source could not be parsed.",
                diagnostics,
            )
        });
    }
    match ty {
        Type::Named(name) => {
            if let Some(named) = types.named(name) {
                return read_value(value, &named.definition, types, key, type_node, command_root);
            }
        }
        Type::Optional(inner) if value != &Json::Null => {
            return read_value(value, inner, types, key, type_node, command_root);
        }
        _ => {}
    }
    if matches!(ty, Type::File) {
        self::fields(value, &["name", "mime", "base64"])?;
        let name = required_text(value, "name")?;
        let mime = required_text(value, "mime")?;
        let source = required_text(value, "base64")?;
        let maximum = crate::syntax::folder::MAX_ASSET_BYTES.div_ceil(3) * 4;
        if source.len() > maximum {
            return Err(Error::new("invalid-request", "A command file is at most 16 MiB."));
        }
        let bytes = base64::decode(source)
            .filter(|bytes| bytes.len() <= crate::syntax::folder::MAX_ASSET_BYTES)
            .ok_or_else(|| {
                Error::new("invalid-request", "File bytes must use canonical padded base64 within 16 MiB.")
            })?;
        limits::check_text(name).map_err(Error::eval)?;
        limits::check_text(mime).map_err(Error::eval)?;
        return Ok(Value::File(FileRef::new(name, mime, bytes)));
    }
    Ok(match value {
        Json::Null => Value::None,
        Json::Bool(value) => Value::Boolean(*value),
        Json::Number(value) => {
            Value::number(*value).ok_or_else(|| Error::new("invalid-request", "A number must be finite."))?
        }
        Json::String(value) => {
            limits::check_text(value).map_err(Error::eval)?;
            if matches!(ty, Type::Symbols(_) | Type::Symbol) {
                Value::symbol(value)
            } else {
                Value::text(value)
            }
        }
        Json::Array(items) => {
            let item_type = match ty {
                Type::List(item) => item.as_ref(),
                _ => &Type::Any,
            };
            let items = items
                .iter()
                .map(|item| read_value(item, item_type, types, "", false, false))
                .collect::<Result<Vec<_>>>()?;
            limits::list(items).map_err(Error::eval)?
        }
        Json::Object(members) => {
            limits::check_entries(members.len()).map_err(Error::eval)?;
            let mut seen = BTreeSet::new();
            let mut record = Record::with_capacity(members.len());
            for (name, value) in members {
                limits::check_text(name).map_err(Error::eval)?;
                let name = crate::unicode::nfc(name);
                if !seen.insert(name.clone()) {
                    return Err(Error::new("invalid-request", format!("`{name}` is repeated.")));
                }
                let field_type = match ty {
                    Type::Record(fields) => {
                        &fields
                            .iter()
                            .find(|field| field.name.as_ref() == name.as_str())
                            .ok_or_else(|| {
                                Error::new("invalid-request", format!("`{name}` is not a command field."))
                            })?
                            .ty
                    }
                    Type::Map(item) => item.as_ref(),
                    _ => &Type::Any,
                };
                let source_key = if command_root && name == "value" { key } else { "" };
                record.insert(
                    Rc::from(name.as_str()),
                    read_value(value, field_type, types, source_key, command_root && name == "type", false)?,
                );
            }
            let value = Value::record(record);
            limits::check_nesting(&value).map_err(Error::eval)?;
            value
        }
    })
}
