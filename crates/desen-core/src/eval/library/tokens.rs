//! Pure DTCG adapters. The native codec owns mapping, diagnostics and commands.
//! Callers supply granted files; this module performs no I/O or document edit.

use super::{Args, document::diagnostic_value};
use crate::eval::limits::{ByteWork, ValueWork};
use crate::{
    diag::Diagnostic,
    eval::{
        env::{EvalError, EvalResult},
        expr::Eval,
        limits,
        package_map::{Unfit, Written, written_value},
    },
    syntax,
    value::{Record, Value},
};
use std::rc::Rc;

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}
fn fit(document: &Value) -> EvalResult<Written> {
    written_value(document).map_err(|e| match e {
        Unfit::Unprintable => EvalError::new("R7005", "The document has no normal form (D6204)."),
        Unfit::Type(place) => {
            EvalError::new("R7006", format!("The document does not fit `desen::Package`: {place}."))
        }
    })
}
fn path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\0', '\\'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
fn source_bytes(document: &Written, bytes: &mut ByteWork<'_, '_>) -> EvalResult<()> {
    let mut failure = None;
    let printed =
        syntax::lines::visit_source_with(&document.package, &mut |chunk| match bytes.write(chunk) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        });
    if let Some(error) = failure {
        return Err(error);
    }
    printed.ok_or_else(|| EvalError::new("R7005", "The document has no canonical source."))
}
fn diagnostics(found: &[Diagnostic]) -> EvalResult<Value> {
    limits::list(found.iter().map(diagnostic_value).collect())
}
fn granted_bytes(file: &crate::value::FileRef) -> EvalResult<&[u8]> {
    file.bytes()
        .ok_or_else(|| EvalError::new("R7005", "This file reference does not contain readable bytes."))
}
fn source_path<'c>(a: &Args<'c, '_>, index: usize) -> EvalResult<Option<&'c str>> {
    match a.optional(index)? {
        None => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text)),
        Some(_) => Err(EvalError::new("R7006", "A token source path is a text or none.")),
    }
}

fn import(a: &Args<'_, '_>, work: &mut ValueWork<'_>) -> EvalResult<Value> {
    a.arity(2, 4)?;
    let input = a.value(0)?;
    // The call boundary has validated and charged every argument through the
    // single general strong-owner ValueWork visitor, while work was occurring.
    work.charge(1)?;
    let document = fit(input)?;
    let files = a.map(1)?;
    let (tokens, resolver) = (source_path(a, 2)?, source_path(a, 3)?);
    let (root, is_resolver) = match (tokens, resolver) {
        (Some(path), None) => (path, false),
        (None, Some(path)) => (path, true),
        _ => return Err(EvalError::new("R7005", "Give exactly one tokens or resolver source path.")),
    };
    limits::check_text(root)?;
    if !path(root) {
        return Err(EvalError::new("R7005", "A token source path is relative and traversal-free."));
    }
    work.charge(1)?;
    {
        let mut bytes = ByteWork::new(work);
        source_bytes(&document, &mut bytes)?;
        // The very same accumulator charges actual granted-file bytes before
        // UTF-8 decoding/copying. Invalid UTF-8 is still consumed input.
        for (_, value) in files.iter() {
            match value {
                Value::Text(text) => bytes.write_bytes(text.as_bytes())?,
                Value::File(file) => bytes.write_bytes(granted_bytes(file)?)?,
                _ => {
                    return Err(EvalError::new("R7006", "Token files are texts or granted file references."));
                }
            }
        }
    }
    let mut texts = Vec::new();
    let mut found = Vec::new();
    for (name, value) in files.iter() {
        if !path(name) {
            found.push(
                Diagnostic::new(
                    crate::tokens::STRUCTURE,
                    "Token file paths are relative and traversal-free.",
                )
                .in_file(name.to_string()),
            );
            continue;
        }
        let bytes = match value {
            Value::Text(text) => text.as_bytes(),
            Value::File(file) => {
                let bytes = granted_bytes(file)?;
                if bytes.len() > crate::syntax::folder::MAX_ASSET_BYTES {
                    found.push(
                        Diagnostic::new("D6008", "A token source file is at most 16 MiB.")
                            .in_file(name.to_string()),
                    );
                    continue;
                }
                bytes
            }
            _ => unreachable!(),
        };
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                // Supplied Value::Text was already validated by ValueWork.
                // Decoded File bytes remain internal file text until codec
                // values are made; those output Values keep normal limits.
                texts.push((name.to_string(), text.to_string()));
            }
            Err(_) => found.push(
                Diagnostic::new(crate::tokens::INVALID_JSON, "The token file is not UTF-8.")
                    .in_file(name.to_string()),
            ),
        }
    }
    let mut commands = Value::list(Vec::new());
    let mut summary = Vec::new();
    if found.is_empty() {
        let families = crate::tokens::families(document.files.iter().map(|(path, _)| path.as_str()));
        let source = if is_resolver {
            crate::tokens::Source::Resolver(root)
        } else {
            crate::tokens::Source::Tokens(root)
        };
        work.charge(1)?;
        match crate::tokens::import(&document.package, &families, &texts, source) {
            Ok(result) => {
                commands = result.commands;
                found = result.diagnostics;
                summary = result
                    .summary
                    .into_iter()
                    .map(|item| {
                        record(vec![
                            ("name", Value::text(&item.name)),
                            ("created", Value::Boolean(item.created)),
                            ("added", Value::Number(item.added as f64)),
                            ("changed", Value::Number(item.changed as f64)),
                        ])
                    })
                    .collect();
            }
            Err(issues) => found = issues,
        }
    }
    let result = record(vec![
        ("commands", commands),
        ("collections", limits::list(summary)?),
        ("diagnostics", diagnostics(&found)?),
    ]);
    Ok(result)
}

fn json_source(value: &crate::base::json::Json, work: &mut ValueWork<'_>) -> EvalResult<String> {
    let mut text = String::new();
    let mut source = limits::SourceWork::new(work);
    let mut failure = None;
    let complete =
        crate::base::json::write_pretty_with(value, &mut text, &mut |chunk| match source.write(chunk) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        });
    match (complete, failure) {
        (_, Some(error)) => Err(error),
        (true, None) => Ok(text),
        (false, None) => {
            Err(EvalError::new("R7005", "The native JSON source producer stopped without a refusal."))
        }
    }
}

struct NativeExport<'w, 'e> {
    work: &'w mut ValueWork<'e>,
}
impl NativeExport<'_, '_> {
    /// Actual borrowed Json copy debt: one node and its real member/text work
    /// before the clone. This is internal Json, not a new runtime collection.
    fn json_debt(&mut self, root: &crate::base::json::Json) -> EvalResult<()> {
        use crate::base::json::Json;
        let mut pending = vec![root];
        while let Some(value) = pending.pop() {
            self.work.charge(1)?;
            match value {
                Json::String(text) => self.work.text(text)?,
                Json::Array(items) => {
                    self.work.charge(items.len() as u64)?;
                    pending.extend(items.iter().rev());
                }
                Json::Object(members) => {
                    self.work.charge(members.len() as u64)?;
                    for (name, value) in members.iter().rev() {
                        self.work.text(name)?;
                        pending.push(value);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
impl crate::tokens::ExportSink for NativeExport<'_, '_> {
    type Error = EvalError;
    fn before(&mut self, work: crate::tokens::ExportWork<'_>) -> EvalResult<()> {
        use crate::tokens::ExportWork;
        match work {
            ExportWork::Step(cost) => self.work.charge(cost),
            ExportWork::Text(text) => self.work.text(text),
            ExportWork::Value(value) => self.work.validate(value).map(|_| ()),
            ExportWork::Json(value) => self.json_debt(value),
            ExportWork::Members(members) => {
                self.work.charge(members.len() as u64)?;
                for (name, value) in members {
                    self.work.text(name)?;
                    self.json_debt(value)?;
                }
                Ok(())
            }
        }
    }
    fn write(&mut self, value: &crate::base::json::Json) -> EvalResult<String> {
        json_source(value, self.work)
    }
}

fn export(a: &Args<'_, '_>, work: &mut ValueWork<'_>) -> EvalResult<Value> {
    a.arity(1, 2)?;
    work.charge(1)?;
    let document = fit(a.value(0)?)?;
    let names = match a.optional(1)? {
        None => None,
        Some(value) => {
            let Value::List(items) = value else {
                return Err(EvalError::new("R7006", "Export collection names are a list of texts or none."));
            };
            Some(
                items
                    .iter()
                    .map(|item| match item {
                        Value::Text(name) => Ok(name.to_string()),
                        _ => Err(EvalError::new("R7006", "Export collection names are texts.")),
                    })
                    .collect::<EvalResult<Vec<_>>>()?,
            )
        }
    };
    work.charge(1)?;
    source_bytes(&document, &mut ByteWork::new(work))?;
    let mut found = Vec::new();
    if let Some(names) = &names {
        for name in names.iter().filter(|name| !document.package.variables.contains_key(name.as_str())) {
            found.push(
                Diagnostic::new(crate::tokens::NO_DTCG_FORM, format!("There is no collection `{name}`."))
                    .with_identity(format!("variables/{name}.dsn#{name}")),
            );
        }
    }
    let mut tokens = Value::None;
    let mut resolver = Value::None;
    let mut collections = Value::list(Vec::new());
    if found.is_empty() {
        work.charge(1)?;
        match crate::tokens::export_controlled(
            &document.package,
            names.as_deref(),
            &mut NativeExport { work },
        ) {
            Ok(exported) => {
                tokens = limits::text(&exported.tokens)?;
                if let Some(text) = exported.resolver {
                    resolver = limits::text(&text)?;
                }
                collections =
                    limits::list(exported.collections.iter().map(|name| Value::text(name)).collect())?;
                found = exported.diagnostics;
            }
            Err(crate::tokens::ExportError::Diagnostics(issues)) => found = issues,
            Err(crate::tokens::ExportError::Write(error)) => return Err(error),
        }
    }
    let result = record(vec![
        ("tokens", tokens),
        ("resolver", resolver),
        ("collections", collections),
        ("diagnostics", diagnostics(&found)?),
    ]);
    Ok(result)
}

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "token-import" => a.arity(2, 4)?,
        "token-export" => a.arity(1, 2)?,
        _ => unreachable!(),
    }
    let mut step = |cost| ev.env.step(cost);
    let mut work = ValueWork::new(&mut step);
    for i in 0..a.len() {
        work.validate(a.value(i)?)?;
    }
    let result = match a.name {
        "token-import" => import(a, &mut work)?,
        "token-export" => export(a, &mut work)?,
        _ => unreachable!(),
    };
    work.validate(&result)?;
    Ok(result)
}
