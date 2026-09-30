//! `logic.functions.document` (spec 05 §15.9): package documents
//! (`parse-package`, `format-package`, `check`, `expand`, `run-command`), single
//! values (reading and writing expressions, values and keys, and
//! `check-value`) and the parts of document identities
//! (`escape-identity`).

use std::rc::Rc;

use super::{Args, domain};
use crate::diag::{Diagnostic, Edit, EditOp, Location, Severity};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::expr::Eval;
use crate::eval::limits;
use crate::eval::node_map::node_from_fields;
use crate::eval::ops::kind_name;
use crate::eval::package_map::{Unfit, content_value, package_value, written_value};
use crate::syntax;
use crate::syntax::document::Content;
use crate::syntax::node::Node;
use crate::value::{Record, Value};

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}

fn number(x: u32) -> Value {
    Value::Number(f64::from(x))
}

fn opt_text(text: &Option<String>) -> Value {
    text.as_deref().map_or(Value::None, Value::text)
}

/// The four place fields of 10 §2.2: all present or all `none`.
fn place(fields: &mut Vec<(&str, Value)>, location: Option<Location>) {
    let (line, column, end_line, end_column) = match location {
        Some(l) => (number(l.line), number(l.column), number(l.end_line), number(l.end_column)),
        None => (Value::None, Value::None, Value::None, Value::None),
    };
    fields.extend([("line", line), ("column", column), ("end-line", end_line), ("end-column", end_column)]);
}

fn edit_op(op: EditOp) -> &'static str {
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

/// A `desen::Edit` (10 §3.2). An edit's `value` is carried as its text.
fn edit_value(edit: &Edit) -> Value {
    let mut fields = vec![
        ("op", Value::symbol(edit_op(edit.op))),
        ("target", Value::text(&edit.target)),
        ("value", opt_text(&edit.value)),
        ("field", opt_text(&edit.field)),
        ("index", edit.index.map_or(Value::None, number)),
        ("name", opt_text(&edit.name)),
    ];
    place(&mut fields, edit.location);
    record(fields)
}

/// A diagnostic as a `desen::Diagnostic` value (10 §2.1).
pub fn diagnostic_value(d: &Diagnostic) -> Value {
    let severity = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let mut fields = vec![
        ("code", Value::text(d.code)),
        ("severity", Value::symbol(severity)),
        ("message", Value::text(&d.message)),
        ("file", Value::text(&d.file)),
    ];
    place(&mut fields, d.location);
    let related = d
        .related
        .iter()
        .map(|r| {
            let mut fields = vec![("message", Value::text(&r.message)), ("file", Value::text(&r.file))];
            place(&mut fields, r.location);
            fields.push(("identity", opt_text(&r.identity)));
            record(fields)
        })
        .collect();
    let fixes = d
        .fixes
        .iter()
        .map(|fix| {
            record(vec![
                ("label", Value::text(&fix.label)),
                ("edits", Value::list(fix.edits.iter().map(edit_value).collect())),
            ])
        })
        .collect();
    fields.extend([
        ("identity", opt_text(&d.identity)),
        ("related", Value::list(related)),
        ("fixes", Value::list(fixes)),
        ("task", d.task.map_or(Value::None, |t| Value::Number(t as f64))),
        ("time", d.time.map_or(Value::None, Value::Time)),
    ]);
    record(fields)
}

fn diagnostics(list: &[Diagnostic]) -> Value {
    Value::list(list.iter().map(diagnostic_value).collect())
}

/// `{ value, diagnostics }` from a single-value parse.
fn parsed(result: Result<Value, Vec<Diagnostic>>) -> Value {
    let (value, found) = match result {
        Ok(value) => (value, Value::list(Vec::new())),
        Err(found) => (Value::None, diagnostics(&found)),
    };
    record(vec![("value", value), ("diagnostics", found)])
}

/// Whether a node is an expression node (08 §2.3), as `format-expr` needs.
fn is_expression(node: &Node) -> bool {
    !(node.is_action()
        || node.is_type()
        || matches!(
            node,
            Node::Declarations { .. }
                | Node::EventDeclarations { .. }
                | Node::Repeat { .. }
                | Node::MemberCall { .. }
        ))
}

/// The files of `parse-package`'s argument (05 §15.9): each a text or a
/// file, by path.
fn given_files(files: &Record) -> EvalResult<Vec<(String, Content)>> {
    files
        .iter()
        .map(|(path, value)| match value {
            Value::Text(text) => Ok((path.to_string(), Content::Text(text.clone()))),
            Value::File(file) => {
                Content::from_file(file.clone()).map(|content| (path.to_string(), content)).ok_or_else(|| {
                    EvalError::new(
                        "R7005",
                        format!("The selected file at `{path}` has no bytes available to parse."),
                    )
                })
            }
            other => Err(EvalError::new(
                "R7006",
                format!("`parse-package` needs a text or a file at `{path}`, not a {}.", kind_name(other)),
            )),
        })
        .collect()
}

/// `parse-package(files)` (05 §15.9, 08 §1): the document of the files, the
/// files that do not parse and the parse diagnostics.
fn parse_package(files: &Record) -> EvalResult<Value> {
    let folder = syntax::read_folder(given_files(files)?, &[]);
    let document = package_value(&folder);
    limits::check_nesting(&document)?;
    let unparsed = Value::list(folder.unparsed.iter().map(|path| Value::text(path)).collect());
    Ok(record(vec![
        ("document", document),
        ("unparsed", unparsed),
        ("diagnostics", diagnostics(&folder.diagnostics)),
    ]))
}

/// `format-package(document)` (05 §15.9, 08 §5.4): the canonical files of
/// the document's normal form and its line map (08 §6.3); both empty when a
/// node has no normal form (08 §5.2).
fn format_package(document: &Value) -> EvalResult<Value> {
    let empty =
        || record(vec![("files", Value::record(Record::new())), ("lines", Value::record(Record::new()))]);
    let written = match written_value(document) {
        Ok(written) => written,
        Err(Unfit::Unprintable) => return Ok(empty()),
        Err(Unfit::Type(place)) => {
            return Err(EvalError::new(
                "R7006",
                format!("The document does not fit `desen::Package`: {place}."),
            ));
        }
    };
    let Some(printed) = syntax::lines::print_package(&written.package) else {
        return Ok(empty());
    };
    let mut files: Vec<(Rc<str>, Value)> =
        printed.files.iter().map(|(path, text)| (Rc::from(path.as_str()), Value::text(text))).collect();
    files.extend(
        written.files.iter().map(|(path, content)| (Rc::from(path.as_str()), content_value(content))),
    );
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let lines: Record =
        printed.lines.iter().map(|(id, line)| (Rc::from(id.as_str()), Value::text(line))).collect();
    Ok(record(vec![("files", Value::record(files.into_iter().collect())), ("lines", Value::record(lines))]))
}

/// `check(document, bindings)` (05 §15.9): the check's diagnostics and the
/// computed required engine, and the bytes of the document's canonical text
/// it checked. With a `bindings.json` text, the deploy check's diagnostics
/// follow (04 §12).
fn check(document: &Value, bindings: Option<&str>) -> EvalResult<(Value, u64)> {
    let written = match written_value(document) {
        Ok(written) => written,
        Err(Unfit::Unprintable) => {
            return Err(EvalError::new("R7005", "The document has a node with no normal form (D6204)."));
        }
        Err(Unfit::Type(place)) => {
            return Err(EvalError::new(
                "R7006",
                format!("The document does not fit `desen::Package`: {place}."),
            ));
        }
    };
    let package = &written.package;
    let (found, bytes) = crate::check::checked(package);
    let mut found = found.to_vec();
    if let Some(bindings) = bindings {
        found.extend(crate::binding::deploy_check(bindings.as_bytes(), package));
    }
    let engine = crate::check::required_engine(package.language);
    Ok((
        record(vec![("diagnostics", diagnostics(&found)), ("engine", Value::text(&engine))]),
        bytes.unwrap_or(0),
    ))
}

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "parse-package" => {
            a.arity(1, 1)?;
            parse_package(a.map(0)?)
        }
        "format-package" => {
            a.arity(1, 1)?;
            format_package(a.value(0)?)
        }
        "parse-expr" => {
            a.arity(1, 1)?;
            Ok(parsed(syntax::parse_expr(a.text(0)?)))
        }
        "parse-value" => {
            a.arity(2, 2)?;
            Ok(parsed(syntax::parse_value(a.text(0)?, a.text(1)?)))
        }
        "parse-key" => {
            a.arity(1, 1)?;
            let (key, found) = match syntax::parse_key(a.text(0)?) {
                Ok(key) => (Value::text(&key), Value::list(Vec::new())),
                Err(found) => (Value::text(""), diagnostics(&found)),
            };
            Ok(record(vec![("key", key), ("diagnostics", found)]))
        }
        "format-expr" => {
            a.arity(1, 1)?;
            let value = a.value(0)?;
            if value.as_node().is_some_and(|node| !is_expression(node)) {
                return Err(domain("`format-expr` writes expressions, not other document nodes."));
            }
            let normal = syntax::normal::normalize_value(value);
            syntax::printer::inline_text(&normal)
                .map(|text| Value::text(&text))
                .ok_or_else(|| domain("The value has no text form."))
        }
        "format-value" => {
            a.arity(3, 3)?;
            let (key, value, inline) = (a.text(0)?, a.value(1)?, a.boolean(2)?);
            syntax::format_value(key, value, inline)
                .map(|text| Value::text(&text))
                .ok_or_else(|| domain(format!("The value has no text form as the value of `{key}`.")))
        }
        "expr" => {
            a.arity(2, 2)?;
            let (op, fields) = (a.text(0)?, a.map(1)?);
            // `op` is no field of any row of the op table (08 §2.3–§2.6), so
            // fields that hold it do not fit the op's row (05 §15.9).
            // `node_from_fields` takes it, as the field maps of `get` and
            // of persistence carry it.
            if fields.get("op").is_some() {
                return Err(domain(format!(
                    "A `{op}` node has no field `op`; the op is the first argument."
                )));
            }
            let node = node_from_fields(op, fields).map(Value::expr).map_err(domain)?;
            limits::check_nesting(&node)?;
            Ok(node)
        }
        "check" => {
            a.arity(1, 2)?;
            let bindings = match a.optional(1)? {
                None => None,
                Some(Value::Text(text)) => Some(&**text),
                Some(_) => return Err(EvalError::new("R7006", "`check` needs the bindings as a text.")),
            };
            let (result, bytes) = check(a.value(0)?, bindings)?;
            ev.env.step(bytes.div_ceil(16))?;
            Ok(result)
        }
        "check-value" => {
            a.arity(2, 2)?;
            ev.env.check_value(a.text(0)?, a.text(1)?)
        }
        "expand" => {
            a.arity(3, 3)?;
            let (node, bytes) = ev.env.expand(a.value(0)?, a.text(1)?, a.value(2)?)?;
            ev.env.step(bytes.div_ceil(16))?;
            limits::check_nesting(&node)?;
            Ok(node)
        }
        "examples" => {
            a.arity(2, 2)?;
            let (names, bytes) = ev.env.examples(a.value(0)?, a.text(1)?)?;
            ev.env.step(bytes.div_ceil(16))?;
            Ok(names)
        }
        "run-command" => {
            a.arity(2, 4)?;
            let (result, bytes) =
                ev.env.run_command(a.value(0)?, a.value(1)?, a.optional(2)?, a.optional(3)?)?;
            ev.env.step(bytes.div_ceil(16))?;
            limits::check_nesting(&result)?;
            Ok(result)
        }
        "editor-options"
        | "complete-editor-input"
        | "begin-value"
        | "value-options"
        | "choose-value"
        | "finish-value"
        | "begin-key"
        | "key-options"
        | "choose-key"
        | "finish-key" => {
            let (result, bytes) = match a.name {
                "editor-options" => {
                    a.arity(2, 4)?;
                    crate::editor::editor_options(a.value(0)?, a.value(1)?, a.optional(2)?, a.optional(3)?)?
                }
                "complete-editor-input" => {
                    a.arity(4, 6)?;
                    crate::editor::complete_editor_input(
                        a.value(0)?,
                        a.value(1)?,
                        a.value(2)?,
                        a.text(3)?,
                        a.optional(4)?,
                        a.optional(5)?,
                    )?
                }
                "begin-key" => {
                    a.arity(3, 3)?;
                    crate::editor::begin_key(a.value(0)?, a.text(1)?, a.text(2)?)?
                }
                "key-options" => {
                    a.arity(2, 2)?;
                    crate::editor::key_options(a.value(0)?, a.value(1)?)?
                }
                "choose-key" => {
                    a.arity(3, 4)?;
                    crate::editor::choose_key(a.value(0)?, a.value(1)?, a.value(2)?, a.optional(3)?)?
                }
                "finish-key" => {
                    a.arity(2, 2)?;
                    crate::editor::finish_key(a.value(0)?, a.value(1)?)?
                }
                "begin-value" => {
                    a.arity(2, 2)?;
                    crate::editor::begin_value(a.value(0)?, a.text(1)?)?
                }
                "value-options" => {
                    a.arity(2, 2)?;
                    crate::editor::value_options(a.value(0)?, a.value(1)?)?
                }
                "choose-value" => {
                    a.arity(3, 4)?;
                    crate::editor::choose_value(a.value(0)?, a.value(1)?, a.value(2)?, a.optional(3)?)?
                }
                "finish-value" => {
                    a.arity(2, 2)?;
                    crate::editor::finish_value(a.value(0)?, a.value(1)?)?
                }
                _ => unreachable!(),
            };
            ev.env.step(bytes.div_ceil(16))?;
            limits::check_nesting(&result)?;
            Ok(result)
        }
        "escape-identity" => {
            a.arity(1, 1)?;
            Ok(Value::text(&syntax::identity::escape(a.text(0)?)))
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}
