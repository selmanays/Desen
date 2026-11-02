//! How a contract call fails (spec 04 §8.4, §12.2; 05 §3.5 `desen::Error`)
//! and how a response's parts come together within RESPONSE_SIZE.

use std::rc::Rc;

use super::tree::{self, JsonKind};
use crate::base::json::MAX_DEPTH;
use crate::diag::Diagnostic;
use crate::value::{Record, Value};

/// RESPONSE_SIZE: the bytes of one response or chunk (07 §16).
pub const RESPONSE_SIZE: usize = 16_777_216;

/// The built-in error kinds the adapter produces (04 §8.4 item 3).
pub const NETWORK: &str = "network";
pub const SHAPE: &str = "shape";
pub const UNBOUND: &str = "unbound";
pub const UNKNOWN: &str = "unknown";

/// The fixed English sentence of an error the engine produces, by kind
/// (04 §8.4 item 5).
fn engine_message(kind: &str) -> &'static str {
    match kind {
        NETWORK => "The request did not reach the server, or its answer did not arrive.",
        SHAPE => "The data does not match the contract.",
        UNBOUND => "The app has no binding for this member.",
        _ => "",
    }
}

/// A contract call that has no value: the `desen::Error` it fails with and
/// the runtime diagnostic (R7301, R7302 or R7303) that goes with it. The
/// runtime adds the diagnostic's identity, task and time (10 §5.1).
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub kind: Rc<str>,
    pub message: String,
    /// The HTTP status of an HTTP error; `none` otherwise (04 §8.4 item 4).
    pub code: Option<u16>,
    /// Boxed, as a diagnostic is large and a failure is rare.
    pub diagnostic: Option<Box<Diagnostic>>,
}

impl Failure {
    pub(crate) fn heap_bytes(&self) -> usize {
        2 * std::mem::size_of::<usize>()
            + self.kind.len()
            + self.message.capacity()
            + self
                .diagnostic
                .as_ref()
                .map_or(0, |diagnostic| std::mem::size_of::<Diagnostic>() + diagnostic.heap_bytes())
    }

    /// An error the engine produces: its kind's fixed sentence, no code.
    pub(crate) fn engine(kind: &str, code: &'static str, diagnostic: String) -> Failure {
        Failure {
            kind: kind.into(),
            message: engine_message(kind).to_string(),
            code: None,
            diagnostic: Some(Box::new(Diagnostic::new(code, diagnostic))),
        }
    }

    /// An error response: the kind the `errors` map names, or `unknown`,
    /// and the body's message.
    pub(crate) fn http(kind: &str, status: u16, body: &[u8]) -> Failure {
        Failure { kind: kind.into(), message: body_message(body), code: Some(status), diagnostic: None }
    }

    /// A transport error or a timeout (04 §12.2 item 5): no diagnostic, as
    /// the design shows this status itself.
    pub fn network() -> Failure {
        Failure {
            kind: NETWORK.into(),
            message: engine_message(NETWORK).to_string(),
            code: None,
            diagnostic: None,
        }
    }

    pub(crate) fn stream_error(body: &[u8]) -> Failure {
        Failure { kind: UNKNOWN.into(), message: body_message(body), code: None, diagnostic: None }
    }

    /// The `desen::Error` value: `{ kind: symbol, message: text, code: number? }`.
    pub fn error_value(&self) -> Value {
        let mut record = Record::new();
        record.insert("kind".into(), Value::symbol(&self.kind));
        record.insert("message".into(), Value::text(&self.message));
        record.insert("code".into(), self.code.map_or(Value::None, |c| Value::Number(f64::from(c))));
        Value::record(record)
    }
}

/// The message of an error response (04 §8.4 item 5): the body's JSON
/// `message` text, or else its `error` text, or else `""`.
fn body_message(body: &[u8]) -> String {
    let Ok(text) = std::str::from_utf8(body) else { return String::new() };
    let Ok(json) = tree::parse(text, MAX_DEPTH) else { return String::new() };
    let text_of = |name: &str| match json.members()?.iter().find(|m| m.name == name)?.value.kind {
        JsonKind::String(ref s) => Some(s.clone()),
        _ => None,
    };
    text_of("message").or_else(|| text_of("error")).map(|m| crate::unicode::nfc(&m)).unwrap_or_default()
}

/// The parts of one response as they arrive (09 §4.6): the status of its
/// `head` and the bytes of its `chunk`s, up to RESPONSE_SIZE. A response
/// over the limit keeps no bytes and fails with `network` (R7303).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResponseBody {
    status: Option<u16>,
    bytes: Vec<u8>,
    too_large: bool,
}

impl ResponseBody {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.bytes.capacity()
    }

    pub fn new() -> ResponseBody {
        ResponseBody::default()
    }

    /// The `head` part.
    pub fn head(&mut self, status: u16) {
        self.status = Some(status);
    }

    /// A `chunk` part.
    pub fn chunk(&mut self, bytes: &[u8]) {
        if self.too_large {
            return;
        }
        if self.bytes.len().saturating_add(bytes.len()) > RESPONSE_SIZE {
            self.too_large = true;
            self.bytes = Vec::new();
            return;
        }
        self.bytes.extend_from_slice(bytes);
    }

    pub fn status(&self) -> Option<u16> {
        self.status
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the chunks went over RESPONSE_SIZE.
    pub fn too_large(&self) -> bool {
        self.too_large
    }
}

#[cfg(test)]
impl ResponseBody {
    pub(crate) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::*;
        record([
            ("status", optional(self.status, |v| uint(u64::from(v)))),
            ("bytes", OracleValue::Bytes(self.bytes.clone())),
            ("too_large", boolean(self.too_large)),
        ])
    }
}
