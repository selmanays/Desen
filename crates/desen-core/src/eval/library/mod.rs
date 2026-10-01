//! The function library `logic.functions` (spec 05 §14–§15).
//!
//! A call names a function by its short name (05 §14.1 item 3). The
//! arguments arrive evaluated, except lambdas, which the function runs per
//! element.
//!
//! The choice of an overload is static (05 §14.2 item 3): an overloaded
//! function runs the form the checker chose (`Args::form`), and its
//! arguments must fit that form, as an `any` argument's cast would (R7006).
//! `parse` runs the form its literal symbol names, which is what the
//! checker chooses by (§14.2 item 4). A call no checker typed takes the
//! first form, in the signature's order, that its runtime arguments fit.
//!
//! Cost: the call node's step is charged by the evaluator; the size cost of
//! 05 §14.8 is charged here after the function returns, and lambda bodies
//! charge their own steps as they run.
//!
//! Errors that the checker reports statically (an unknown function D2602, a
//! wrong argument count D2601, a misplaced lambda D2604) keep their D code
//! when they still reach the evaluator; a kind that does not fit at runtime
//! comes through a failed `any` cast and is R7006.

mod archive;
mod collection;
mod color;
mod data;
mod document;
mod geometry;
mod math;
mod shortcut;
mod text;
mod time;

pub(crate) use data::data_result_kinds;
pub use document::diagnostic_value;
pub(crate) use text::{hex_color, is_symbol};
pub(crate) use time::{iso_text, parse_iso};

use std::rc::Rc;

use super::env::{EvalError, EvalResult};
use super::expr::Eval;
use super::ops::kind_name;
use super::select;
use crate::syntax::node::Node;
use crate::types::Type;
use crate::value::{Record, Value};

/// One call argument: a value, or a lambda the function runs.
pub(crate) enum Arg<'n> {
    Value(Value),
    Lambda { params: &'n [Rc<str>], body: &'n Value },
}

/// The arguments of one call with typed accessors.
pub(crate) struct Args<'c, 'n> {
    pub(crate) name: &'c str,
    pub(crate) args: &'c [Arg<'n>],
    /// The call node, whose static facts the call reads.
    call: &'c Node,
    /// The form the checker chose, when it typed the call.
    form: Option<usize>,
}

/// A lambda argument ready to run.
#[derive(Clone, Copy)]
pub(crate) struct Lambda<'n> {
    params: &'n [Rc<str>],
    body: &'n Value,
}

impl Lambda<'_> {
    /// Runs the lambda with one argument, or two when it declares two
    /// parameters (the index in list functions, the depth in tree ones).
    pub(crate) fn run(&self, ev: &mut Eval<'_>, item: &Value, second: f64) -> EvalResult<Value> {
        if self.params.len() >= 2 {
            ev.lambda(self.params, self.body, &[item.clone(), Value::Number(second)])
        } else {
            ev.lambda(self.params, self.body, std::slice::from_ref(item))
        }
    }

    /// Runs the lambda as a test: it must give a boolean.
    pub(crate) fn test(&self, ev: &mut Eval<'_>, item: &Value, second: f64) -> EvalResult<bool> {
        match self.run(ev, item, second)? {
            Value::Boolean(b) => Ok(b),
            other => Err(EvalError::new(
                "R7006",
                format!("The lambda gave a {}, not a boolean.", kind_name(&other)),
            )),
        }
    }
}

pub(crate) fn kind_error(name: &str, what: &str, value: &Value) -> EvalError {
    EvalError::new("R7006", format!("`{name}` needs {what}, not a {}.", kind_name(value)))
}

pub(crate) fn domain(message: impl Into<String>) -> EvalError {
    EvalError::new("R7005", message)
}

impl<'c, 'n> Args<'c, 'n> {
    pub(crate) fn len(&self) -> usize {
        self.args.len()
    }

    /// The form of an overloaded function to run, as its index in the
    /// function's signature: the one the checker chose (05 §14.2 item 3),
    /// or for a call no checker typed `fitting`, the first form the
    /// runtime arguments fit.
    pub(crate) fn form(&self, fitting: impl FnOnce() -> usize) -> usize {
        self.form.unwrap_or_else(fitting)
    }

    /// The call's result type as the checker typed it, with the chosen
    /// form's type variables bound.
    pub(crate) fn result_type<'e>(&self, ev: &'e Eval<'_>) -> Option<&'e Type> {
        ev.env.statics(self.call)?.call.as_ref().map(|call| &call.result)
    }

    /// D2601 unless the count is within `min..=max`.
    pub(crate) fn arity(&self, min: usize, max: usize) -> EvalResult<()> {
        if self.args.len() < min || self.args.len() > max {
            return Err(EvalError::new(
                "D2601",
                format!("`{}` does not take {} arguments.", self.name, self.args.len()),
            ));
        }
        Ok(())
    }

    pub(crate) fn is_lambda(&self, i: usize) -> bool {
        matches!(self.args.get(i), Some(Arg::Lambda { .. }))
    }

    pub(crate) fn value(&self, i: usize) -> EvalResult<&'c Value> {
        match self.args.get(i) {
            Some(Arg::Value(value)) => Ok(value),
            Some(Arg::Lambda { .. }) => Err(EvalError::new(
                "D2604",
                format!("Argument {} of `{}` is not a function.", i + 1, self.name),
            )),
            None => Err(EvalError::new("D2601", format!("`{}` needs argument {}.", self.name, i + 1))),
        }
    }

    /// An optional trailing argument: absent or `none` gives `None`.
    pub(crate) fn optional(&self, i: usize) -> EvalResult<Option<&'c Value>> {
        match self.args.get(i) {
            None => Ok(None),
            Some(_) => Ok(Some(self.value(i)?).filter(|v| !v.is_none())),
        }
    }

    pub(crate) fn lambda(&self, i: usize) -> EvalResult<Lambda<'n>> {
        match self.args.get(i) {
            Some(Arg::Lambda { params, body }) => Ok(Lambda { params, body }),
            _ => Err(EvalError::new(
                "D2604",
                format!("Argument {} of `{}` must be a lambda.", i + 1, self.name),
            )),
        }
    }

    pub(crate) fn number(&self, i: usize) -> EvalResult<f64> {
        match self.value(i)? {
            Value::Number(x) => Ok(*x),
            other => Err(kind_error(self.name, "a number", other)),
        }
    }

    pub(crate) fn boolean(&self, i: usize) -> EvalResult<bool> {
        match self.value(i)? {
            Value::Boolean(b) => Ok(*b),
            other => Err(kind_error(self.name, "a boolean", other)),
        }
    }

    pub(crate) fn text(&self, i: usize) -> EvalResult<&'c str> {
        match self.value(i)? {
            Value::Text(text) => Ok(text),
            other => Err(kind_error(self.name, "a text", other)),
        }
    }

    pub(crate) fn list(&self, i: usize) -> EvalResult<&'c [Value]> {
        match self.value(i)? {
            Value::List(items) => Ok(items),
            other => Err(kind_error(self.name, "a list", other)),
        }
    }

    pub(crate) fn map(&self, i: usize) -> EvalResult<&'c Record> {
        match self.value(i)? {
            Value::Record(record) => Ok(record),
            other => Err(kind_error(self.name, "a map", other)),
        }
    }

    /// A symbol argument, as its name.
    pub(crate) fn symbol(&self, i: usize) -> EvalResult<&'c str> {
        match self.value(i)? {
            Value::Symbol(name) => Ok(name),
            other => Err(kind_error(self.name, "a symbol", other)),
        }
    }
}

/// The functions of 05 §15 that this engine build does not carry: `lower`
/// and `upper` need Unicode's full case mapping data, the formatting
/// functions CLDR and tzdb, and `highlight` its grammars.
const UNIMPLEMENTED: [&str; 7] =
    ["lower", "upper", "format-number", "format-time", "relative-day", "format-relative", "highlight"];

fn function(name: &str) -> String {
    format!("The function `{name}`")
}

/// What a call of `name` with the written arguments `args` uses that this
/// engine build does not implement, if anything: a function it does not
/// carry, `parse` in a format whose rules or data it does not carry, or a
/// zoned time function outside `utc` (`local` needs tzdb; a zone that is
/// not written as `utc` may be `local`). Loading rejects a package with
/// such a call (`compile::support`); the call fails with the same R7403
/// (`EvalError::not_implemented`).
/// Serialization produces JSON text for every successful input value.
/// A surrounding transform need not preserve that representation.
pub(crate) fn function_text_domain(name: &str) -> Option<crate::value::TextDomain> {
    match name {
        "format-json" => Some(crate::value::TextDomain::Json),
        "format-expr" | "format-value" => Some(crate::value::TextDomain::DesenSource),
        _ => None,
    }
}

/// A successful shortcut formatter always reads its owner and platform.
/// Constant evaluation has neither; invalid arguments can only fail.
pub(crate) fn owner_dependent_function(name: &str) -> bool {
    name == "format-shortcut"
}

pub(crate) fn unimplemented_function(name: &str) -> bool {
    UNIMPLEMENTED.contains(&name)
}

pub fn unimplemented_call(name: &str, args: &[Value]) -> Option<String> {
    if unimplemented_function(name) {
        return Some(function(name));
    }
    let second = args.get(1);
    if name == "parse" {
        // The format is a literal symbol (D2603).
        return match second {
            Some(Value::Symbol(format)) if text::UNIMPLEMENTED_FORMATS.contains(&&**format) => {
                Some(text::in_format(format))
            }
            _ => None,
        };
    }
    if time::ZONED.contains(&name) {
        return match second {
            Some(Value::Symbol(zone)) if &**zone == "utc" => None,
            Some(Value::Symbol(zone)) => Some(time::in_zone(name, zone)),
            None => Some(time::in_zone(name, "local")),
            Some(_) => Some(format!("`{name}` in a zone not written as `utc`")),
        };
    }
    None
}

/// Calls the library function `name` (05 §15) and charges its size cost.
pub(crate) fn call(ev: &mut Eval<'_>, node: &Node, name: &str, args: &[Arg<'_>]) -> EvalResult<Value> {
    let form = ev.env.statics(node).and_then(|s| s.call.as_ref()).map(|call| call.form);
    let a = Args { name, args, call: node, form };
    let result = match name {
        "abs" | "floor" | "ceil" | "round" | "min" | "max" | "clamp" | "mod" | "sqrt" | "pow" | "sin"
        | "cos" | "atan2" => math::call(&a),
        "point" | "rect" | "intersects" | "inside" | "intersection" | "union" => geometry::call(&a),
        "trim" | "starts-with" | "ends-with" | "contains" | "split" | "join" | "replace" | "fill"
        | "format-json" | "parse" => text::call(&a),
        "format-shortcut" => shortcut::call(ev, &a),
        "count" | "first" | "last" | "find" | "find-index" | "index-of" | "filter" | "map" | "all"
        | "some" | "sort" | "reverse" | "slice" | "concat" | "flatten" | "compact" | "unique"
        | "group-by" | "sum" | "keys" | "values" | "entries" | "to-map" | "range" => collection::call(ev, &a),
        "mix" | "alpha" | "rgb" | "hsl" | "rgb-parts" | "hsl-parts" | "contrast" => color::call(&a),
        "now" | "time" | "add-time" | "diff" | "time-parts" | "make-time" => time::call(ev, &a),
        "uid" => {
            a.arity(0, 0)?;
            ev.env.uid()
        }
        "get" | "put" | "merge" | "delete-at" | "tree-find" | "tree-path" | "tree-flatten"
        | "tree-entries" | "tree-map" | "tree-filter" | "tree-insert" => data::call(ev, &a),
        "archive-files" | "unarchive-files" => archive::call(&a),
        "parse-package"
        | "format-package"
        | "parse-expr"
        | "format-expr"
        | "expr"
        | "parse-value"
        | "format-value"
        | "parse-key"
        | "check"
        | "check-value"
        | "expand"
        | "examples"
        | "run-command"
        | "escape-identity"
        | "editor-options"
        | "complete-editor-input"
        | "begin-value"
        | "value-options"
        | "choose-value"
        | "finish-value"
        | "begin-key"
        | "key-options"
        | "choose-key"
        | "finish-key" => document::call(ev, &a),
        _ if UNIMPLEMENTED.contains(&name) => return Err(EvalError::not_implemented(&function(name))),
        _ => return Err(EvalError::new("D2602", format!("There is no function `{name}`."))),
    }?;
    let cost = size_cost(name, args, &result);
    ev.env.step(cost)?;
    Ok(result)
}

/// The size cost of 05 §14.8 item 1.
fn size_cost(name: &str, args: &[Arg<'_>], result: &Value) -> u64 {
    let per_text: u64 = match name {
        "parse" | "highlight" | "format-json" | "parse-expr" | "format-expr" | "parse-value"
        | "format-value" | "parse-key" | "check-value" => 16,
        _ => 64,
    };
    let tree = name.starts_with("tree-");
    let mut cost = package_bytes(name, args, result).div_ceil(16);
    let archive = match (name, args.first(), result) {
        ("archive-files", _, Value::File(file)) => Some(file),
        ("unarchive-files", Some(Arg::Value(Value::File(file))), _) => Some(file),
        _ => None,
    };
    if let Some(file) = archive {
        cost += (file.bytes().map_or(0, <[u8]>::len) as u64).div_ceil(16);
    }
    let mut add = |value: &Value, is_tree_argument: bool| match value {
        Value::List(items) => cost += items.len() as u64,
        Value::Text(text) => cost += (text.chars().count() as u64).div_ceil(per_text),
        Value::Record(_) if is_tree_argument => cost += tree_nodes(value),
        _ => {}
    };
    for (i, arg) in args.iter().enumerate() {
        if let Arg::Value(value) = arg {
            // The root and `tree-insert`'s node are the tree arguments.
            add(value, tree && i < 2);
        }
    }
    add(result, false);
    if name == "sort"
        && let Some(Arg::Value(Value::List(items))) = args.first()
    {
        let n = items.len() as u64;
        cost += n * u64::from(64 - n.leading_zeros());
    }
    cost
}

/// The bytes of the files `parse-package` reads or `format-package` writes
/// (05 §14.8 item 1); 0 for other functions. This engine keeps no cache of
/// parsed files, so every file counts; hidden files are never read
/// (02 §2.1).
fn package_bytes(name: &str, args: &[Arg<'_>], result: &Value) -> u64 {
    let files = match (name, args.first(), result) {
        ("parse-package", Some(Arg::Value(Value::Record(files))), _) => files.clone(),
        ("format-package", _, Value::Record(result)) => match result.get("files") {
            Some(Value::Record(files)) => files.clone(),
            _ => return 0,
        },
        _ => return 0,
    };
    files
        .iter()
        .filter(|(path, _)| !crate::syntax::folder::is_hidden(path))
        .map(|(_, content)| match content {
            Value::Text(text) => text.len() as u64,
            Value::File(file) => file.size(),
            _ => 0,
        })
        .sum()
}

/// The nodes of a tree: the root and its descendants.
fn tree_nodes(root: &Value) -> u64 {
    let mut count = 0;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        count += 1;
        stack.extend(select::children(node).unwrap_or_default());
    }
    count
}

/// Sample texts of an input format, from the same codecs as real evaluation.
pub(crate) fn input_format_samples(format: crate::value::TextFormat) -> Vec<String> {
    use crate::value::TextFormat;
    match format {
        TextFormat::IsoTime => vec![time::iso_text(0.0)],
        TextFormat::ExpressionOp => vec![crate::syntax::node::Node::Hole.op().to_string()],
        TextFormat::Json => [
            Value::None,
            Value::Boolean(true),
            Value::Number(0.0),
            Value::text("Text"),
            Value::list(Vec::new()),
            Value::record(Default::default()),
        ]
        .iter()
        .filter_map(|value| text::to_json(value, 0).ok())
        .map(|value| {
            let mut out = String::new();
            crate::base::json::write(&value, &mut out);
            out
        })
        .collect(),
        TextFormat::HexColor => crate::syntax::parse_expr("#000000")
            .ok()
            .and_then(|value| crate::syntax::printer::format_value("", &value, true))
            .into_iter()
            .collect(),
        TextFormat::Email => vec!["sample@example.test".into()],
        TextFormat::SymbolName => vec!["symbol-1".into()],
    }
}
