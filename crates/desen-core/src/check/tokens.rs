//! Token policy derived from authored collections and `data.schema`
//! columns, never from names (02 §8.10): what a collection's `scope`
//! covers, which strict collections cover a line, whether a value takes
//! its value from tokens only, and the design-value class of plan A.

use std::collections::BTreeSet;

use crate::schema::{self, Class, SchemaEntry};
use crate::syntax::document::{Collection, Scope};
use crate::syntax::node::{Node, UnaryOp};
use crate::types::lower::{NameContext, lower};
use crate::types::{Type, TypeEnv, assignable};
use crate::value::Value;

/// Whether a schema entry is a line class a token can stand on: a leaf, a
/// mode group, a shorthand or composite group or an alias, with `tokens`
/// and not static.
fn token_line(entry: &SchemaEntry) -> bool {
    matches!(entry.class, Class::Leaf | Class::ModeGroup | Class::Group | Class::Alias)
        && entry.tokens
        && !entry.is_static
}

/// The schema entries `scope` covers for a collection of type `ty`: each
/// token line at or under a scope path whose value, shorthand or composite
/// type `ty` is assignable to.
pub(crate) fn covered(scope: &Scope, ty: &Type, env: &dyn TypeEnv) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    for path in &scope.paths {
        out.extend(covered_by(path, ty, env));
    }
    out
}

/// The entries one scope path covers for type `ty`.
pub(crate) fn covered_by(path: &str, ty: &Type, env: &dyn TypeEnv) -> Vec<&'static str> {
    let prefix = format!("{path}.");
    schema::entries()
        .iter()
        .filter(|e| e.path == path || e.path.starts_with(&prefix))
        .filter(|e| token_line(e))
        .filter(|e| super::members::plain_type(e).is_some_and(|target| assignable(ty, &target, env)))
        .map(|e| e.path)
        .collect()
}

/// Whether the line keyed `key` is covered by `covered`: its own entry,
/// or a leaf it gives its value to.
pub(crate) fn covers_line(covered: &BTreeSet<&'static str>, key: &str) -> bool {
    covered.contains(key)
        || schema::entry(key).is_some_and(|e| e.covers.iter().any(|leaf| covered.contains(leaf)))
}

/// A collection's lowered type, its named types resolved by `env`.
pub(crate) fn collection_type(collection: &Collection) -> Option<Type> {
    lower(&collection.ty, NameContext::Package).ok()
}

/// Whether `value` takes its value only from tokens of collections
/// `allowed` admits: a `var()` of one, its negation, `none`, the branches
/// of `?:` and `match` made of those, and a read `limited` admits (a
/// parameter or state typed `var(c)` with an admitted `c`).
pub(crate) fn sourced(value: &Value, allowed: &dyn Fn(&str) -> bool, limited: &dyn Fn(&str) -> bool) -> bool {
    match value {
        Value::None => true,
        Value::Expr(node) => match &**node {
            Node::Variable { collection, .. } => allowed(collection),
            Node::VariablePart { variable, .. } => sourced(variable, allowed, limited),
            Node::Unary { operator: UnaryOp::Minus, operand } => sourced(operand, allowed, limited),
            Node::Cond { then, otherwise, .. } => {
                sourced(then, allowed, limited) && sourced(otherwise, allowed, limited)
            }
            Node::Match { arms, .. } => arms.iter().all(|arm| sourced(&arm.value, allowed, limited)),
            Node::Var { name } => limited(name),
            _ => false,
        },
        _ => false,
    }
}

/// Whether a written type has `var(c)` anywhere in it, which makes it not
/// storable (05 §3.4).
pub(crate) fn has_limit(ty: &Value, depth: u32) -> bool {
    let Some(node) = ty.as_node() else { return false };
    if matches!(node, Node::TToken { .. }) {
        return true;
    }
    if depth > super::MAX_DEPTH {
        return false;
    }
    let mut found = false;
    crate::syntax::normal::for_each_child(node, &mut |child| found = found || has_limit(child, depth + 1));
    found
}

/// The collection a `var(c)` type node names, through `bind`.
pub(crate) fn limit(ty: &Value) -> Option<&str> {
    match ty.as_node()? {
        Node::TToken { collection } => Some(collection),
        Node::TBind { ty } | Node::TOptional { ty } => limit(ty),
        _ => None,
    }
}

/// Whether a schema type text names a colour or a paint.
fn colour_text(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| matches!(word, "color" | "Paint"))
}

/// Whether a range text bounds a length below by zero or keeps it in px.
fn non_negative_or_px(range: &str) -> bool {
    range
        .split(',')
        .map(str::trim)
        .any(|part| part == "px" || part.starts_with("≥ 0") || part.starts_with("0.."))
}

/// The design-value class of plan A, derived from `data.schema` columns:
/// colour and paint rows, the leaves a composite group with a `font`
/// field covers, and plain `length` rows with tokens whose range is px or
/// non-negative on the row or on every leaf it covers.
pub fn token_class() -> Vec<&'static str> {
    thread_local! {
        static CLASS: Vec<&'static str> = derive_token_class();
    }
    CLASS.with(Clone::clone)
}

fn derive_token_class() -> Vec<&'static str> {
    let entries = schema::entries();
    let font_leaves: BTreeSet<&str> = entries
        .iter()
        .filter(|e| e.class == Class::Group && e.composite.contains(&"font"))
        .flat_map(|e| e.covers.iter().copied())
        .collect();
    entries
        .iter()
        .filter(|e| token_line(e))
        .filter(|e| {
            let texts = [e.ty, e.shorthand].into_iter().flatten();
            let colour = texts.clone().any(colour_text)
                || (e.class == Class::Group
                    && e.composite.iter().any(|child| {
                        schema::entry(&format!("{}.{child}", e.path))
                            .and_then(|c| c.ty)
                            .is_some_and(colour_text)
                    }));
            let length = matches!(
                (e.class, e.ty, e.shorthand),
                (Class::Leaf, Some("length" | "length?"), _)
                    | (Class::Group | Class::Alias, _, Some("length"))
            ) && {
                let ranged = |entry: &SchemaEntry| entry.range.is_some_and(non_negative_or_px);
                ranged(e)
                    || (!e.covers.is_empty()
                        && e.covers.iter().all(|leaf| schema::entry(leaf).is_some_and(ranged)))
            };
            colour || length || font_leaves.contains(e.path)
        })
        .map(|e| e.path)
        .collect()
}
