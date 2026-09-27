//! `check-value(key, source)` (spec 05 §15.9) and `desen::Diagnostic` as a
//! runtime value (10 §2.1).

use std::rc::Rc;

use super::env::PackageTypes;
use super::locate::TextMap;
use super::{Checker, Cx, EventTy};
use crate::base::json::Json;
use crate::diag::{Diagnostic, Edit, EditOp, Location, Severity, sort_and_dedup};
use crate::syntax::document::Member;
use crate::syntax::normal::normalize_value;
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
    let (text, spans) = crate::syntax::format_value_spans(key, &member.value).unwrap_or_default();
    let printed = TextMap::new(text, spans);
    let source_map = TextMap::new(source.trim_end_matches(['\n', '\r']).to_string(), Vec::new());
    let types = PackageTypes::new();
    let mut checker = Checker::new(None, &types, &printed);
    // Printed spans are the source's own only when the source is canonical.
    if printed.text() != source.trim() {
        checker.whole = Some(source_map.whole());
    }
    if key.contains('.') {
        match crate::syntax::parse_key(key) {
            Ok(canonical) => {
                checker.property(&canonical, &member, None);
            }
            Err(mut diagnostics) => checker.out.append(&mut diagnostics),
        }
    } else {
        let cx = Cx::new(None, EventTy::Any).reactive(true);
        checker.expr(&member.value, None, &cx);
    }
    let mut diagnostics = checker.out;
    for d in &mut diagnostics {
        d.file = String::new();
        d.identity = None;
    }
    sort_and_dedup(&mut diagnostics);
    CheckedValue { value: Some(value), diagnostics }
}

fn text(s: &str) -> Value {
    Value::text(s)
}

fn opt_number(n: Option<u32>) -> Value {
    n.map_or(Value::None, |n| Value::Number(f64::from(n)))
}

fn opt_text(s: Option<&str>) -> Value {
    s.map_or(Value::None, text)
}

fn put_location(record: &mut Record, location: Option<Location>) {
    record.insert(Rc::from("line"), opt_number(location.map(|l| l.line)));
    record.insert(Rc::from("column"), opt_number(location.map(|l| l.column)));
    record.insert(Rc::from("end-line"), opt_number(location.map(|l| l.end_line)));
    record.insert(Rc::from("end-column"), opt_number(location.map(|l| l.end_column)));
}

fn op_symbol(op: EditOp) -> &'static str {
    match op {
        EditOp::Replace => "replace",
        EditOp::Remove => "remove",
        EditOp::Insert => "insert",
        EditOp::Rename => "rename",
        EditOp::ReplaceText => "replace-text",
        EditOp::RenameFile => "rename-file",
        EditOp::RemoveFile => "remove-file",
    }
}

/// A `desen::Edit` (10 §3.2). A document edit's value is carried as
/// canonical text; it is read back into its node where it parses.
fn edit_value(edit: &Edit) -> Value {
    let mut record = Record::new();
    record.insert(Rc::from("op"), Value::symbol(op_symbol(edit.op)));
    record.insert(Rc::from("target"), text(&edit.target));
    let value = match (&edit.value, edit.op) {
        (None, _) => Value::None,
        (Some(v), EditOp::ReplaceText) => text(v),
        (Some(v), _) => crate::syntax::parse_expr(v).unwrap_or_else(|_| text(v)),
    };
    record.insert(Rc::from("value"), value);
    record.insert(Rc::from("field"), opt_text(edit.field.as_deref()));
    record.insert(Rc::from("index"), opt_number(edit.index));
    record.insert(Rc::from("name"), opt_text(edit.name.as_deref()));
    put_location(&mut record, edit.location);
    Value::record(record)
}

/// A `desen::Diagnostic` as a value, with its fields in the order of
/// 10 §2.1. `time` is `none`: check diagnostics carry no task time.
pub fn diagnostic_value(d: &Diagnostic) -> Value {
    let mut record = Record::new();
    record.insert(Rc::from("code"), text(d.code));
    let severity = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    record.insert(Rc::from("severity"), Value::symbol(severity));
    record.insert(Rc::from("message"), text(&d.message));
    record.insert(Rc::from("file"), text(&d.file));
    put_location(&mut record, d.location);
    record.insert(Rc::from("identity"), opt_text(d.identity.as_deref()));
    let related: Vec<Value> = d
        .related
        .iter()
        .map(|r| {
            let mut rec = Record::new();
            rec.insert(Rc::from("message"), text(&r.message));
            rec.insert(Rc::from("file"), text(&r.file));
            put_location(&mut rec, r.location);
            rec.insert(Rc::from("identity"), opt_text(r.identity.as_deref()));
            Value::record(rec)
        })
        .collect();
    record.insert(Rc::from("related"), Value::list(related));
    let fixes: Vec<Value> = d
        .fixes
        .iter()
        .map(|f| {
            let mut rec = Record::new();
            rec.insert(Rc::from("label"), text(&f.label));
            rec.insert(Rc::from("edits"), Value::list(f.edits.iter().map(edit_value).collect()));
            Value::record(rec)
        })
        .collect();
    record.insert(Rc::from("fixes"), Value::list(fixes));
    record.insert(Rc::from("task"), d.task.map_or(Value::None, |t| Value::Number(t as f64)));
    record.insert(Rc::from("time"), Value::None);
    Value::record(record)
}

/// A `list<desen::Diagnostic>`.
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
