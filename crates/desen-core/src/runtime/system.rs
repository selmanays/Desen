//! System requests use the same handles, transactions and shell identity space.
use super::scope::Cx;
use super::world::TaskKind;
use crate::binding::Failure;
use crate::value::{FileRef, Value};
use desen_frame::{ReplyValue, Request};
use std::rc::Rc;

pub(crate) fn result(path: &str) -> Option<crate::types::Type> {
    crate::check::request_signature(path).map(|signature| signature.result)
}

pub(crate) fn request(
    cx: &Cx<'_>,
    id: u64,
    path: &str,
    arguments: &[(Rc<str>, Value)],
) -> Result<Request, Failure> {
    let Some(signature) = crate::check::request_signature(path) else {
        return Err(Failure::engine("unsupported", "R7005", "The system request is missing.".into()));
    };
    let mut supplied = arguments.to_vec();
    for param in signature.params {
        if supplied.iter().any(|(name, _)| name == &param.name) {
            continue;
        }
        let value = match param.default {
            Some(default) => crate::syntax::parse_value("argument", &default).map_err(|_| {
                Failure::engine("shape", "R7005", "The request signature has an invalid default.".into())
            })?,
            None => Value::None,
        };
        supplied.push((param.name, value));
    }
    let get =
        |name: &str| supplied.iter().find(|(n, _)| &**n == name).map(|(_, v)| v).unwrap_or(&Value::None);
    let gesture = cx.w.task.as_ref().is_some_and(|task| {
        matches!(task.kind, TaskKind::Input { activation: true } | TaskKind::FollowUp { activation: true })
    });
    if crate::schema::request(path).is_some_and(|entry| entry.gesture) && !gesture {
        return Err(Failure::engine("denied", "R7102", "The request needs a gesture chain.".into()));
    }
    let malformed =
        || Failure::engine("shape", "R7005", "The file request arguments cannot be encoded.".into());
    match path {
        "system.file.open" => {
            let Value::Boolean(multiple) = get("multiple") else {
                return Err(malformed());
            };
            let Value::List(accept) = get("accept") else {
                return Err(malformed());
            };
            let accept = accept
                .iter()
                .map(|v| match v {
                    Value::Text(text) => Ok(text.to_string()),
                    _ => Err(malformed()),
                })
                .collect::<Result<_, _>>()?;
            Ok(Request::FileOpen { id, multiple: *multiple, accept })
        }
        "system.file.save" => {
            let Value::Text(name) = get("name") else {
                return Err(malformed());
            };
            match (get("content"), get("url")) {
                (Value::Text(content), Value::None) => Ok(Request::FileSave {
                    id,
                    name: name.to_string(),
                    content: Some(content.as_bytes().to_vec()),
                    url: None,
                }),
                (Value::File(file), Value::None) => Ok(Request::FileSave {
                    id,
                    name: name.to_string(),
                    content: Some(file.bytes().ok_or_else(malformed)?.to_vec()),
                    url: None,
                }),
                (Value::None, Value::Text(url)) => {
                    let allowed = crate::binding::media_origin(url).is_some()
                        && cx.w.requests.adapter.as_ref().is_none_or(|a| a.allows_media(url));
                    if !allowed {
                        return Err(Failure::engine(
                            "denied",
                            "R7102",
                            "The file download URL is not an allowed HTTPS origin.".into(),
                        ));
                    }
                    Ok(Request::FileSave {
                        id,
                        name: name.to_string(),
                        content: None,
                        url: Some(url.to_string()),
                    })
                }
                _ => Err(malformed()),
            }
        }
        _ => Err(Failure::engine("unsupported", "R7403", "The system request is not implemented.".into())),
    }
}

/// File references remain stable throughout this package's run.
pub(crate) fn value(value: &ReplyValue, files: &mut std::collections::BTreeMap<u64, FileRef>) -> Value {
    match value {
        ReplyValue::None => Value::None,
        ReplyValue::Bool(b) => Value::Boolean(*b),
        ReplyValue::Number(n) => Value::Number(*n),
        ReplyValue::Text(text) => Value::text(text),
        ReplyValue::List(items) => Value::list(items.iter().map(|v| self::value(v, files)).collect()),
        ReplyValue::Record(fields) => Value::record(
            fields.iter().map(|(name, v)| (Rc::from(name.as_str()), self::value(v, files))).collect(),
        ),
        ReplyValue::File(file) => {
            Value::File(files.entry(file.reference).or_insert_with(|| FileRef::from_shell(file)).clone())
        }
    }
}
