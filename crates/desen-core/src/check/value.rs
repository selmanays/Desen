//! `check-value(key, source)` (spec 05 §15.9) and its result as a runtime
//! value; a diagnostic is a `desen::Diagnostic` value (10 §2.1).

use std::rc::Rc;

use super::env::PackageTypes;
use super::locate::TextMap;
use super::{Checker, Cx, EventTy};
use crate::base::json::Json;
use crate::diag::{Diagnostic, sort_and_dedup};
use crate::eval::diagnostic_value;
use crate::syntax::document::Member;
use crate::syntax::normal::normalize_value;
use crate::syntax::{Span, SpanKind, span_addr};
use crate::value::{Record, Value};

/// The result of `check-value`: `{ value: any, diagnostics: list<desen::Diagnostic> }`.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedValue {
    /// The value read from the source; `None` when it does not parse.
    pub value: Option<Value>,
    pub diagnostics: Vec<Diagnostic>,
}

impl CheckedValue {
    /// The record the language sees.
    pub fn to_value(&self) -> Value {
        let mut record = Record::new();
        record.insert(Rc::from("value"), self.value.clone().unwrap_or(Value::None));
        record.insert(Rc::from("diagnostics"), diagnostics_value(&self.diagnostics));
        Value::record(record)
    }

    /// Whether some diagnostic is an error.
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// Reads `source` as the value of a line with `key` and checks it without
/// a package: names are `any` and are not resolved (05 §15.9). Locations
/// are in `source`, and `file` is `""`.
pub fn check_value(key: &str, source: &str) -> CheckedValue {
    let value = match crate::syntax::parse_value(key, source) {
        Ok(value) => value,
        Err(diagnostics) => return CheckedValue { value: None, diagnostics },
    };
    let member = Member::new(normalize_value(&value));
    let (printed, spans) = crate::syntax::format_value_spans(key, &member.value).unwrap_or_default();
    // The value's text: the source without the whitespace around it.
    let body = source.trim();
    let start = source.len() - source.trim_start().len();
    // Printed spans are the source's own, past its leading whitespace, only
    // when the source is canonical.
    let canonical = printed == body;
    let spans = if canonical {
        // The whole text is the value's, even where the printer marks no
        // span of its own (a declaration value).
        let whole =
            Span { kind: SpanKind::Value, addr: span_addr(&member.value), start: 0, end: printed.len() };
        spans
            .into_iter()
            .chain([whole])
            .map(|s| Span { start: s.start + start, end: s.end + start, ..s })
            .collect()
    } else {
        Vec::new()
    };
    let text = TextMap::new(source.to_string(), spans);
    let types = PackageTypes::new();
    let mut checker = Checker::new(None, &types, &text);
    if !canonical {
        checker.whole = Some(text.range(start, start + body.len()));
    }
    if key.contains('.') {
        match crate::syntax::parse_key(key) {
            Ok(canonical) => {
                checker.property(&canonical, &member, None);
            }
            Err(mut diagnostics) => checker.out.append(&mut diagnostics),
        }
    } else if !checker.whole_none(&member.value, "argument") {
        let cx = Cx::new(None, EventTy::Any).reactive(true);
        checker.expr(&member.value, None, &cx);
    }
    let mut diagnostics = checker.out;
    // Names and scopes are `check`'s job (05 §15.9); the walk still counts
    // such an error, so none of its consequences is reported either.
    diagnostics.retain(|d| !is_name_code(d.code));
    for d in &mut diagnostics {
        d.file = String::new();
        d.identity = None;
    }
    sort_and_dedup(&mut diagnostics);
    CheckedValue { value: Some(value), diagnostics }
}

/// Whether `code` is one `check-value` never reports: D10xx, D11xx, D16xx
/// or D40xx (05 §15.9).
fn is_name_code(code: &str) -> bool {
    matches!(code.get(..3), Some("D10" | "D11" | "D16" | "D40"))
}

/// A `list<desen::Diagnostic>`; one diagnostic is `eval::diagnostic_value`.
pub fn diagnostics_value(list: &[Diagnostic]) -> Value {
    Value::list(list.iter().map(diagnostic_value).collect())
}

/// The JSON of a `desen::Diagnostic` (10 §2.6): its record with `none` as
/// `null` and symbols as strings.
pub fn diagnostic_json(d: &Diagnostic) -> Json {
    value_json(&diagnostic_value(d))
}

fn value_json(value: &Value) -> Json {
    match value {
        Value::None => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Number(x) => Json::Number(*x),
        Value::Text(t) | Value::Symbol(t) | Value::Path(t) => Json::String(t.to_string()),
        Value::List(items) => Json::Array(items.iter().map(value_json).collect()),
        Value::Record(record) => {
            Json::Object(record.iter().map(|(k, v)| (k.to_string(), value_json(v))).collect())
        }
        // A diagnostic holds no other kind; an edit's node value is text.
        other => Json::String(crate::syntax::format_value("a", other, true).unwrap_or_default()),
    }
}
