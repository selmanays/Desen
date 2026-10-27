//! Normal form (spec 08 §5.1): literal folding, text parts, zeros, NFC,
//! type normalization, canonical order, empty notes and the dangling `else`.
//!
//! The parser builds values through the same constructors, so a parsed
//! document is already in normal form (08 §5.3 item 1).

use std::rc::Rc;

use super::document::{
    CanvasPlacement, Collection, Contract, DesignPage, Field, File, FileNote, LineNote, Manifest, Member,
    MemberDecl, ModeValue, Note, Package, Param, Rename, Sample, Section, Thing, ThingTree, TypeDecl,
    TypeFile, Use, VarEntry,
};
use super::node::{BinaryOp, DeclEntry, EventDecl, MatchArm, MatchSubject, NameOrHole, Node, UnaryOp, expr};
use super::order::{sort_members, sort_properties};
use super::parser::{MANIFEST_OPTIONS, MEMBER_OPTIONS, SAMPLE_OPTIONS};
use crate::unicode::normalize::nfc;
use crate::value::{Record, Value};

/// A list: plain when every item is plain (08 §2.1 item 2).
pub(crate) fn list_value(items: Vec<Value>) -> Value {
    if items.iter().all(Value::is_plain) { Value::list(items) } else { expr(Node::List { items }) }
}

/// A record: plain when every value is plain. Keys are kept as given.
pub(crate) fn record_value(entries: Vec<(Rc<str>, Value)>) -> Value {
    if entries.iter().all(|(_, v)| v.is_plain()) {
        Value::record(entries.into_iter().collect::<Record>())
    } else {
        expr(Node::Record { entries })
    }
}

/// A text from parts: adjacent literal parts merge, empty ones drop, and a
/// text with no interpolation left is plain (08 §5.1 items 1–2).
pub(crate) fn text_value(parts: Vec<Value>) -> Value {
    let mut merged: Vec<Value> = Vec::new();
    for part in parts {
        match (merged.last_mut(), &part) {
            (_, Value::Text(text)) if text.is_empty() => {}
            (Some(Value::Text(previous)), Value::Text(text)) => {
                *previous = Rc::from(nfc(&format!("{previous}{text}")).as_str());
            }
            _ => merged.push(part),
        }
    }
    match merged.as_slice() {
        [] => Value::Text(Rc::from("")),
        [Value::Text(text)] => Value::Text(text.clone()),
        _ => expr(Node::Text { parts: merged }),
    }
}

/// Unary minus: a numeric literal folds to a negative literal.
pub(crate) fn fold_negation(operand: Value) -> Value {
    let folded = match &operand {
        Value::Number(x) => Value::number(-x),
        Value::Length { px, pct } if *px == 0.0 => Value::length(0.0, -pct),
        Value::Flex(x) => Value::flex(-x),
        Value::Duration(x) => Value::duration(-x),
        Value::Angle(x) => Value::angle(-x),
        _ => None,
    };
    folded.unwrap_or_else(|| expr(Node::Unary { operator: UnaryOp::Minus, operand }))
}

/// A binary node; a percentage plus or minus an unsigned number folds to a
/// mixed length (01 §5.5 item 1).
pub(crate) fn fold_binary(operator: BinaryOp, left: Value, right: Value) -> Value {
    if let Value::Length { px, pct } = left
        && px == 0.0
    {
        return fold_percent(operator, pct, left, right);
    }
    expr(Node::Binary { operator, left, right })
}

/// A binary node whose left operand is the percentage `pct`. The parser
/// calls it for a `0%` literal too, whose value is the number 0 (08 §2.2);
/// the folded length then normalizes to its px number (08 §5.1 item 3).
pub(crate) fn fold_percent(operator: BinaryOp, pct: f64, left: Value, right: Value) -> Value {
    if matches!(operator, BinaryOp::Add | BinaryOp::Sub)
        && let Value::Number(n) = right
        && n >= 0.0
    {
        let px = if operator == BinaryOp::Add { n } else { -n };
        if let Some(length) = Value::length(px, pct) {
            return length;
        }
    }
    expr(Node::Binary { operator, left, right })
}

fn is_none_type(value: &Value) -> bool {
    matches!(value.as_node(), Some(Node::TBuiltin { name, args }) if &**name == "none" && args.is_empty())
}

fn flatten_type(value: Value, members: &mut Vec<Value>, optional: &mut bool) {
    match value.as_node() {
        Some(Node::TUnion { members: inner }) => {
            for member in inner.clone() {
                flatten_type(member, members, optional);
            }
        }
        Some(Node::TOptional { ty }) => {
            *optional = true;
            flatten_type(ty.clone(), members, optional);
        }
        _ if is_none_type(&value) => *optional = true,
        _ => members.push(value),
    }
}

/// A union in normal form (08 §2.6 item 4): nested unions flatten, `none`
/// and optional members make the whole optional.
pub(crate) fn make_union(members: Vec<Value>) -> Value {
    if members.len() == 1
        && let Some(single) = members.first()
        && !matches!(single.as_node(), Some(Node::TUnion { .. } | Node::TOptional { .. }))
    {
        return single.clone();
    }
    let mut flat = Vec::new();
    let mut optional = false;
    for member in members {
        flatten_type(member, &mut flat, &mut optional);
    }
    let base = match flat.len() {
        0 => return expr(Node::TBuiltin { name: Rc::from("none"), args: Vec::new() }),
        1 => flat.pop().unwrap_or(Value::None),
        _ => expr(Node::TUnion { members: flat }),
    };
    if optional { expr(Node::TOptional { ty: base }) } else { base }
}

pub(crate) fn make_optional(ty: Value) -> Value {
    make_union(vec![ty, expr(Node::TBuiltin { name: Rc::from("none"), args: Vec::new() })])
}

/// Whether a value holds a hole `?` anywhere (01 §7.15).
pub(crate) fn has_hole(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(has_hole),
        Value::Record(record) => record.iter().any(|(_, item)| has_hole(item)),
        Value::Expr(node) => {
            if matches!(
                &**node,
                Node::Hole
                    | Node::Navigate { screen: Some(NameOrHole::Hole), .. }
                    | Node::Invoke { target: NameOrHole::Hole, .. }
                    | Node::Reload { source: NameOrHole::Hole }
                    | Node::Emit { event: NameOrHole::Hole, .. }
                    | Node::Undo { state: NameOrHole::Hole }
                    | Node::Redo { state: NameOrHole::Hole }
                    | Node::ClearHistory { state: NameOrHole::Hole }
                    | Node::GroupHistory { state: NameOrHole::Hole, .. }
            ) {
                return true;
            }
            let mut found = false;
            for_each_child(node, &mut |child| found = found || has_hole(child));
            found
        }
        _ => false,
    }
}

/// The bytes `node`'s own buffers hold, each list at its capacity, and its
/// names as `name` counts them; the values inside it are left to
/// `for_each_child`, and the node itself to its holder.
pub(crate) fn node_buffers(node: &Node, name: &mut dyn FnMut(&Rc<str>) -> usize) -> usize {
    use std::mem::size_of;
    let values = |items: &Vec<Value>| items.capacity() * size_of::<Value>();
    let entries = |items: &Vec<(Rc<str>, Value)>, name: &mut dyn FnMut(&Rc<str>) -> usize| {
        items.capacity() * size_of::<(Rc<str>, Value)>() + items.iter().map(|(n, _)| name(n)).sum::<usize>()
    };
    let target = |target: &NameOrHole, name: &mut dyn FnMut(&Rc<str>) -> usize| match target {
        NameOrHole::Name(n) => name(n),
        NameOrHole::Hole => 0,
    };
    match node {
        Node::SelfRef
        | Node::Parent
        | Node::Event
        | Node::Wild
        | Node::Hole
        | Node::ThingId { .. }
        | Node::VariablePart { .. }
        | Node::Index { .. }
        | Node::Unary { .. }
        | Node::Binary { .. }
        | Node::Cond { .. }
        | Node::TypeTest { .. }
        | Node::Set { .. }
        | Node::Toggle { .. }
        | Node::Increment { .. }
        | Node::Add { .. }
        | Node::Remove { .. }
        | Node::Show { .. }
        | Node::Hide { .. }
        | Node::Focus { .. }
        | Node::Scroll { .. }
        | Node::Open { .. }
        | Node::Copy { .. }
        | Node::Cancel { .. }
        | Node::If { .. }
        | Node::Timer { .. }
        | Node::TOptional { .. }
        | Node::TBind { .. } => 0,
        Node::Var { name: n } | Node::TSymbol { name: n } | Node::TToken { collection: n } => name(n),
        Node::Member { name: n, .. } | Node::StateOf { name: n, .. } | Node::Let { name: n, .. } => name(n),
        Node::Select { field, .. } => name(field),
        Node::Variable { collection, entry } => name(collection) + name(entry),
        Node::Qualified { package, name: n } => name(package) + name(n),
        Node::TNamed { package, name: n } => package.as_ref().map_or(0, &mut *name) + name(n),
        Node::Thing { name: n, keys } => name(n) + values(keys),
        Node::Call { function, args } => name(function) + values(args),
        Node::TBuiltin { name: n, args } => name(n) + values(args),
        Node::Apply { args, .. } => values(args),
        Node::List { items } | Node::Tuple { items } => values(items),
        Node::Text { parts } => values(parts),
        Node::Alt { options } => values(options),
        Node::TUnion { members } => values(members),
        Node::MemberCall { member, args } => name(member) + entries(args, name),
        Node::Record { entries: items } | Node::TRecord { fields: items } => entries(items, name),
        Node::Invoke { target: t, arguments } => target(t, name) + entries(arguments, name),
        Node::Navigate { screen, .. } => screen.as_ref().map_or(0, |s| target(s, name)),
        Node::Reload { source: t }
        | Node::Emit { event: t, .. }
        | Node::Undo { state: t }
        | Node::Redo { state: t }
        | Node::ClearHistory { state: t }
        | Node::GroupHistory { state: t, .. } => target(t, name),
        Node::Match { subject, arms } => {
            arms.capacity() * size_of::<MatchArm>()
                + match subject {
                    MatchSubject::Tuple(items) => values(items),
                    MatchSubject::Subject(_) | MatchSubject::Guard => 0,
                }
        }
        Node::Lambda { params, .. } => {
            params.capacity() * size_of::<Rc<str>>() + params.iter().map(&mut *name).sum::<usize>()
        }
        Node::Each { item, index, .. } => name(item) + index.as_ref().map_or(0, &mut *name),
        Node::Repeat { item, index, .. } => {
            item.as_ref().map_or(0, &mut *name) + index.as_ref().map_or(0, &mut *name)
        }
        Node::Declarations { entries: items } => {
            items.capacity() * size_of::<DeclEntry>()
                + items.iter().map(|e| name(&e.name) + e.key.as_ref().map_or(0, &mut *name)).sum::<usize>()
        }
        Node::EventDeclarations { entries: items } => {
            items.capacity() * size_of::<EventDecl>() + items.iter().map(|e| name(&e.name)).sum::<usize>()
        }
    }
}

/// Calls `f` on every value directly inside `node`.
pub(crate) fn for_each_child<'a>(node: &'a Node, f: &mut dyn FnMut(&'a Value)) {
    match node {
        Node::Var { .. }
        | Node::SelfRef
        | Node::Parent
        | Node::Event
        | Node::Variable { .. }
        | Node::Qualified { .. }
        | Node::Wild
        | Node::Hole
        | Node::Reload { .. }
        | Node::Undo { .. }
        | Node::Redo { .. }
        | Node::ClearHistory { .. }
        | Node::TNamed { .. }
        | Node::TSymbol { .. }
        | Node::TToken { .. } => {}
        Node::Thing { keys: items, .. }
        | Node::Call { args: items, .. }
        | Node::List { items }
        | Node::Text { parts: items }
        | Node::Alt { options: items }
        | Node::Tuple { items }
        | Node::TBuiltin { args: items, .. }
        | Node::TUnion { members: items } => items.iter().for_each(f),
        Node::ThingId { id: v }
        | Node::Member { target: v, .. }
        | Node::StateOf { target: v, .. }
        | Node::Unary { operand: v, .. }
        | Node::TypeTest { ty: v }
        | Node::Let { value: v, .. }
        | Node::Show { thing: v }
        | Node::Hide { thing: v }
        | Node::Focus { thing: v }
        | Node::Copy { value: v }
        | Node::Cancel { handle: v }
        | Node::GroupHistory { key: v, .. }
        | Node::TOptional { ty: v }
        | Node::TBind { ty: v } => f(v),
        Node::MemberCall { args, .. } | Node::Invoke { arguments: args, .. } => {
            args.iter().for_each(|(_, v)| f(v))
        }
        Node::Record { entries } | Node::TRecord { fields: entries } => {
            entries.iter().for_each(|(_, v)| f(v))
        }
        Node::Apply { target, args } => {
            f(target);
            args.iter().for_each(f);
        }
        Node::VariablePart { variable, path } => {
            f(variable);
            f(path);
        }
        Node::Index { target, index } => {
            f(target);
            f(index);
        }
        Node::Select { target, value, .. } => {
            f(target);
            f(value);
        }
        Node::Binary { left, right, .. } => {
            f(left);
            f(right);
        }
        Node::Cond { test, then, otherwise } => {
            f(test);
            f(then);
            f(otherwise);
        }
        Node::Match { subject, arms } => {
            match subject {
                MatchSubject::Subject(s) => f(s),
                MatchSubject::Tuple(items) => items.iter().for_each(&mut *f),
                MatchSubject::Guard => {}
            }
            for arm in arms {
                f(&arm.pattern);
                f(&arm.value);
            }
        }
        Node::Lambda { body, .. } => f(body),
        Node::Set { target, value } | Node::Remove { value, target } => {
            f(target);
            f(value);
        }
        Node::Toggle { target, item } => {
            f(target);
            item.iter().for_each(f);
        }
        Node::Increment { target, by } => {
            f(target);
            by.iter().for_each(f);
        }
        Node::Add { value, target, at } => {
            f(value);
            f(target);
            at.iter().for_each(f);
        }
        Node::Scroll { thing, to, .. } => {
            f(thing);
            f(to);
        }
        Node::Navigate { arguments, .. } => arguments.iter().for_each(f),
        Node::Open { target, arguments, .. } => {
            f(target);
            arguments.iter().for_each(f);
        }
        Node::Emit { payload, .. } => payload.iter().for_each(f),
        Node::If { test, then, otherwise } => {
            f(test);
            f(then);
            otherwise.iter().for_each(f);
        }
        Node::Each { source, body, .. } => {
            f(source);
            f(body);
        }
        Node::Timer { delay, body, .. } => {
            f(delay);
            f(body);
        }
        Node::Declarations { entries } => {
            for entry in entries {
                entry.ty.iter().for_each(&mut *f);
                entry.value.iter().for_each(&mut *f);
            }
        }
        Node::EventDeclarations { entries } => {
            entries.iter().for_each(|e| e.payload.iter().for_each(&mut *f))
        }
        Node::Repeat { source, key, .. } => {
            f(source);
            key.iter().for_each(f);
        }
    }
}

#[cfg(test)]
thread_local! {
    static DEPTH_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// True when `value` nests deeper than `budget` levels; each list, record
/// and node is one level. An unknown depth uses a walk bounded by `budget`.
pub(crate) fn depth_exceeds(value: &Value, budget: usize) -> bool {
    if let Some(depth) = value.cached_nesting() {
        return depth > budget;
    }
    #[cfg(test)]
    DEPTH_WALKS.with(|walks| walks.set(walks.get() + 1));
    let children_exceed = |budget: usize| -> bool {
        let Some(below) = budget.checked_sub(1) else {
            return true;
        };
        match value {
            Value::List(items) => items.iter().any(|v| depth_exceeds(v, below)),
            Value::Record(record) => record.iter().any(|(_, v)| depth_exceeds(v, below)),
            Value::Expr(node) => {
                let mut exceeded = false;
                for_each_child(node, &mut |v| exceeded = exceeded || depth_exceeds(v, below));
                exceeded
            }
            _ => false,
        }
    };
    match value {
        Value::List(_) | Value::Record(_) | Value::Expr(_) => children_exceed(budget),
        _ => false,
    }
}

/// True for an item that an `else` after it would attach to (06 §2.2).
pub(crate) fn is_open_tailed(value: &Value) -> bool {
    match value.as_node() {
        Some(Node::If { otherwise: None, .. }) => true,
        Some(Node::If { otherwise: Some(otherwise), .. }) => is_open_tailed(otherwise),
        Some(Node::Each { body, .. } | Node::Timer { body, .. }) => is_open_tailed(body),
        Some(Node::Set { value, .. } | Node::Let { value, .. }) => is_open_tailed(value),
        _ => false,
    }
}

fn norm_opt(value: &Option<Value>) -> Option<Value> {
    value.as_ref().map(normalize_value)
}

fn norm_all(values: &[Value]) -> Vec<Value> {
    values.iter().map(normalize_value).collect()
}

fn norm_key(key: &str) -> Rc<str> {
    Rc::from(nfc(key).as_str())
}

#[cfg(test)]
thread_local! {
    pub(crate) static NORMALIZED_VALUES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// N(v) for a value (08 §5.1).
pub fn normalize_value(value: &Value) -> Value {
    #[cfg(test)]
    NORMALIZED_VALUES.with(|n| n.set(n.get() + 1));
    match value {
        Value::Number(x) => Value::number(*x).unwrap_or(Value::Number(*x)),
        Value::Length { px, pct } => Value::length(*px, *pct).unwrap_or(Value::Length { px: *px, pct: *pct }),
        Value::Flex(x) => Value::flex(*x).unwrap_or(Value::Flex(*x)),
        Value::Duration(x) => Value::duration(*x).unwrap_or(Value::Duration(*x)),
        Value::Angle(x) => Value::angle(*x).unwrap_or(Value::Angle(*x)),
        Value::Text(text) => Value::text(text),
        Value::List(items) => Value::list(norm_all(items)),
        Value::Record(record) => {
            Value::record(record.iter().map(|(k, v)| (norm_key(k), normalize_value(v))).collect::<Record>())
        }
        Value::Expr(node) => normalize_node(node),
        other => other.clone(),
    }
}

fn normalize_node(node: &Node) -> Value {
    let n = normalize_value;
    let node = match node {
        Node::Thing { name, keys } => Node::Thing { name: name.clone(), keys: norm_all(keys) },
        Node::ThingId { id } => Node::ThingId { id: n(id) },
        Node::VariablePart { variable, path } => Node::VariablePart { variable: n(variable), path: n(path) },
        Node::Call { function, args } => Node::Call { function: function.clone(), args: norm_all(args) },
        Node::MemberCall { member, args } => Node::MemberCall {
            member: member.clone(),
            args: args.iter().map(|(k, v)| (k.clone(), n(v))).collect(),
        },
        Node::Member { target, name } => Node::Member { target: n(target), name: name.clone() },
        Node::StateOf { target, name } => Node::StateOf { target: n(target), name: name.clone() },
        Node::Apply { target, args } => Node::Apply { target: n(target), args: norm_all(args) },
        Node::Index { target, index } => Node::Index { target: n(target), index: n(index) },
        Node::Select { target, field, value, tree } => {
            Node::Select { target: n(target), field: field.clone(), value: n(value), tree: *tree }
        }
        Node::Unary { operator: UnaryOp::Minus, operand } => return fold_negation(n(operand)),
        Node::Unary { operator, operand } => Node::Unary { operator: *operator, operand: n(operand) },
        Node::Binary { operator, left, right } => return fold_binary(*operator, n(left), n(right)),
        Node::Cond { test, then, otherwise } => {
            Node::Cond { test: n(test), then: n(then), otherwise: n(otherwise) }
        }
        Node::Match { subject, arms } => Node::Match {
            subject: match subject {
                MatchSubject::Subject(s) => MatchSubject::Subject(n(s)),
                MatchSubject::Tuple(items) => MatchSubject::Tuple(norm_all(items)),
                MatchSubject::Guard => MatchSubject::Guard,
            },
            arms: arms.iter().map(|a| MatchArm { pattern: n(&a.pattern), value: n(&a.value) }).collect(),
        },
        Node::List { items } => return list_value(norm_all(items)),
        Node::Record { entries } => {
            return record_value(entries.iter().map(|(k, v)| (norm_key(k), n(v))).collect());
        }
        Node::Text { parts } => return text_value(norm_all(parts)),
        Node::Lambda { params, body } => Node::Lambda { params: params.clone(), body: n(body) },
        Node::Alt { options } => Node::Alt { options: norm_all(options) },
        Node::Tuple { items } => Node::Tuple { items: norm_all(items) },
        Node::TypeTest { ty } => Node::TypeTest { ty: n(ty) },
        Node::Set { target, value } => Node::Set { target: n(target), value: n(value) },
        Node::Let { name, value } => Node::Let { name: name.clone(), value: n(value) },
        Node::Toggle { target, item } => Node::Toggle { target: n(target), item: norm_opt(item) },
        Node::Increment { target, by } => Node::Increment { target: n(target), by: norm_opt(by) },
        Node::Add { value, target, at } => Node::Add { value: n(value), target: n(target), at: norm_opt(at) },
        Node::Remove { value, target } => Node::Remove { value: n(value), target: n(target) },
        Node::Show { thing } => Node::Show { thing: n(thing) },
        Node::Hide { thing } => Node::Hide { thing: n(thing) },
        Node::Focus { thing } => Node::Focus { thing: n(thing) },
        Node::Scroll { thing, to, animated } => {
            Node::Scroll { thing: n(thing), to: n(to), animated: *animated }
        }
        Node::Navigate { screen, arguments, replace, back } => Node::Navigate {
            screen: screen.clone(),
            arguments: norm_opt(arguments),
            replace: *replace,
            back: *back,
        },
        Node::Open { url, target, arguments } => {
            Node::Open { url: *url, target: n(target), arguments: norm_opt(arguments) }
        }
        Node::Copy { value } => Node::Copy { value: n(value) },
        Node::Invoke { target, arguments } => Node::Invoke {
            target: target.clone(),
            arguments: arguments.iter().map(|(k, v)| (k.clone(), n(v))).collect(),
        },
        Node::Cancel { handle } => Node::Cancel { handle: n(handle) },
        Node::GroupHistory { state, key } => Node::GroupHistory { state: state.clone(), key: n(key) },
        Node::Emit { event, payload } => Node::Emit { event: event.clone(), payload: norm_opt(payload) },
        Node::If { test, then, otherwise } => {
            let then = n(then);
            let otherwise = norm_opt(otherwise);
            // The dangling `else` (08 §5.1 item 9).
            let then = if otherwise.is_some() && is_open_tailed(&then) {
                expr(Node::List { items: vec![then] })
            } else {
                then
            };
            Node::If { test: n(test), then, otherwise }
        }
        Node::Each { source, item, index, body } => {
            Node::Each { source: n(source), item: item.clone(), index: index.clone(), body: n(body) }
        }
        Node::Timer { op, delay, body } => Node::Timer { op: *op, delay: n(delay), body: n(body) },
        Node::Declarations { entries } => {
            if entries.is_empty() {
                return Value::record(Record::new());
            }
            Node::Declarations {
                entries: entries
                    .iter()
                    .map(|e| DeclEntry {
                        name: e.name.clone(),
                        ty: norm_opt(&e.ty),
                        value: norm_opt(&e.value),
                        key: e.key.as_ref().map(|k| norm_key(k)),
                        range: e.range.as_ref().map(|r| norm_key(r)),
                    })
                    .collect(),
            }
        }
        Node::EventDeclarations { entries } => {
            if entries.is_empty() {
                return Value::list(Vec::new());
            }
            Node::EventDeclarations {
                entries: entries
                    .iter()
                    .map(|e| EventDecl { name: e.name.clone(), payload: norm_opt(&e.payload) })
                    .collect(),
            }
        }
        Node::Repeat { source, item, index, key } => {
            Node::Repeat { source: n(source), item: item.clone(), index: index.clone(), key: norm_opt(key) }
        }
        Node::TBuiltin { name, args } => Node::TBuiltin { name: name.clone(), args: norm_all(args) },
        Node::TRecord { fields } => {
            Node::TRecord { fields: fields.iter().map(|(k, v)| (k.clone(), n(v))).collect() }
        }
        Node::TUnion { members } => return make_union(norm_all(members)),
        Node::TOptional { ty } => return make_optional(n(ty)),
        Node::TBind { ty } => Node::TBind { ty: n(ty) },
        other => other.clone(),
    };
    expr(node)
}

fn norm_texts(texts: &[String]) -> Vec<String> {
    texts.iter().map(|t| nfc(t)).collect()
}

fn norm_line_note(note: &Option<LineNote>) -> Option<LineNote> {
    let note = note.as_ref()?;
    let note = LineNote { before: norm_texts(&note.before), after: note.after.as_ref().map(|a| nfc(a)) };
    (!note.is_empty()).then_some(note)
}

fn norm_note(note: &Option<Note>) -> Option<Note> {
    let note = note.as_ref()?;
    let note = Note {
        before: norm_texts(&note.before),
        after: note.after.as_ref().map(|a| nfc(a)),
        end: norm_texts(&note.end),
    };
    (!note.is_empty()).then_some(note)
}

fn norm_file_note(note: &Option<FileNote>) -> Option<FileNote> {
    let note = note.as_ref()?;
    let note = FileNote { head: norm_texts(&note.head), tail: norm_texts(&note.tail) };
    (!note.is_empty()).then_some(note)
}

fn norm_member(member: &Member) -> Member {
    Member { value: normalize_value(&member.value), note: norm_line_note(&member.note) }
}

fn norm_members(members: &[(String, Member)], known: &[&str]) -> Vec<(String, Member)> {
    let mut out: Vec<(String, Member)> = members.iter().map(|(k, m)| (k.clone(), norm_member(m))).collect();
    sort_members(&mut out, known);
    out
}

/// N(t) for the things of one file. Property keys are kept as they are; the
/// printer writes each key's canonical text.
pub fn normalize_tree(tree: &ThingTree) -> ThingTree {
    let things = tree
        .things
        .iter()
        .map(|thing| {
            let mut properties: Vec<(String, Member)> =
                thing.properties.iter().map(|(k, m)| (canonical_key(k), norm_member(m))).collect();
            sort_properties(&mut properties);
            Thing {
                name: thing.name.clone(),
                arguments: thing.arguments.iter().map(|(k, m)| (k.clone(), norm_member(m))).collect(),
                properties,
                children: thing.children.clone(),
                note: norm_note(&thing.note),
                file: norm_file_note(&thing.file),
            }
        })
        .collect();
    ThingTree { things, root: tree.root }
}

/// The canonical text of a key, or the key itself when it does not parse
/// (the printer then refuses it, 08 §5.2 item 2).
fn canonical_key(key: &str) -> String {
    super::parse_key(key).unwrap_or_else(|_| key.to_string())
}

fn norm_type_decl(decl: &TypeDecl) -> TypeDecl {
    TypeDecl {
        name: decl.name.clone(),
        key: decl.key.clone(),
        fields: decl
            .fields
            .iter()
            .map(|f| Field {
                name: f.name.clone(),
                ty: normalize_value(&f.ty),
                note: norm_line_note(&f.note),
            })
            .collect(),
        alias: norm_opt(&decl.alias),
        note: norm_note(&decl.note),
    }
}

fn norm_member_decl(decl: &MemberDecl) -> MemberDecl {
    MemberDecl {
        name: decl.name.clone(),
        params: decl
            .params
            .iter()
            .map(|p| Param { name: p.name.clone(), ty: normalize_value(&p.ty) })
            .collect(),
        result: normalize_value(&decl.result),
        options: norm_members(&decl.options, &MEMBER_OPTIONS),
        note: norm_note(&decl.note),
    }
}

fn sorted<T: Clone>(items: &[T], key: impl Fn(&T) -> &str) -> Vec<T> {
    let mut out = items.to_vec();
    out.sort_by(|a, b| key(a).cmp(key(b)));
    out
}

pub fn normalize_contract(contract: &Contract) -> Contract {
    Contract {
        types: sorted(&contract.types.iter().map(norm_type_decl).collect::<Vec<_>>(), |t| &t.name),
        data: sorted(&contract.data.iter().map(norm_member_decl).collect::<Vec<_>>(), |m| &m.name),
        actions: sorted(&contract.actions.iter().map(norm_member_decl).collect::<Vec<_>>(), |m| &m.name),
        file: norm_file_note(&contract.file),
    }
}

pub fn normalize_types(types: &TypeFile) -> TypeFile {
    TypeFile {
        types: sorted(&types.types.iter().map(norm_type_decl).collect::<Vec<_>>(), |t| &t.name),
        file: norm_file_note(&types.file),
    }
}

fn norm_meta(meta: &super::document::TokenMeta) -> super::document::TokenMeta {
    let member = |m: &Member| Member { value: normalize_value(&m.value), note: norm_line_note(&m.note) };
    let mut extensions: Vec<(String, Member)> =
        meta.extensions.iter().map(|(key, m)| (crate::unicode::nfc(key), member(m))).collect();
    extensions.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    super::document::TokenMeta {
        description: meta.description.as_ref().map(member),
        deprecated: meta.deprecated.as_ref().map(member),
        extensions,
    }
}

pub fn normalize_collection(collection: &Collection) -> Collection {
    let mut groups: Vec<super::document::Group> = collection
        .groups
        .iter()
        .map(|g| super::document::Group {
            path: g.path.clone(),
            meta: norm_meta(&g.meta),
            note: norm_note(&g.note),
        })
        .collect();
    groups.sort_by(|a, b| a.path.cmp(&b.path));
    Collection {
        name: collection.name.clone(),
        ty: normalize_value(&collection.ty),
        axis: collection.axis.as_ref().map(|a| super::document::Axis {
            name: a.name.clone(),
            modes: a.modes.clone(),
            note: norm_line_note(&a.note),
        }),
        meta: norm_meta(&collection.meta),
        scope: collection.scope.as_ref().map(|s| {
            let mut paths = s.paths.clone();
            paths.sort_by_key(|path| crate::schema::entry_index(path).unwrap_or(usize::MAX));
            paths.dedup();
            super::document::Scope { strict: s.strict, paths, note: norm_line_note(&s.note) }
        }),
        groups,
        entries: collection
            .entries
            .iter()
            .map(|e| VarEntry {
                name: e.name.clone(),
                value: normalize_value(&e.value),
                modes: e.modes.as_ref().map(|modes| {
                    modes
                        .iter()
                        .map(|m| ModeValue {
                            mode: m.mode.clone(),
                            value: normalize_value(&m.value),
                            note: norm_line_note(&m.note),
                        })
                        .collect()
                }),
                meta: norm_meta(&e.meta),
                note: norm_note(&e.note),
            })
            .collect(),
        note: norm_note(&collection.note),
        file: norm_file_note(&collection.file),
    }
}

pub fn normalize_sample(sample: &Sample) -> Sample {
    Sample {
        name: sample.name.clone(),
        options: norm_members(&sample.options, &SAMPLE_OPTIONS),
        note: norm_note(&sample.note),
        file: norm_file_note(&sample.file),
    }
}

pub fn normalize_manifest(manifest: &Manifest) -> Manifest {
    Manifest {
        owner: manifest.owner.clone(),
        name: manifest.name.clone(),
        options: norm_members(&manifest.options, &MANIFEST_OPTIONS),
        uses: manifest.uses.as_ref().filter(|s| !s.entries.is_empty()).map(|s| Section {
            entries: sorted(
                &s.entries
                    .iter()
                    .map(|u| Use { alias: u.alias.clone(), pin: nfc(&u.pin), note: norm_line_note(&u.note) })
                    .collect::<Vec<_>>(),
                |u| &u.alias,
            ),
            note: norm_note(&s.note),
        }),
        renames: manifest.renames.as_ref().filter(|s| !s.entries.is_empty()).map(|s| Section {
            entries: s
                .entries
                .iter()
                .map(|r| Rename {
                    kind: r.kind.clone(),
                    from: r.from.clone(),
                    to: r.to.clone(),
                    note: norm_line_note(&r.note),
                })
                .collect(),
            note: norm_note(&s.note),
        }),
        note: norm_note(&manifest.note),
        file: norm_file_note(&manifest.file),
    }
}

pub fn normalize_page(page: &DesignPage) -> DesignPage {
    DesignPage {
        name: page.name.clone(),
        trees: page.trees.iter().map(normalize_tree).collect(),
        placements: page
            .placements
            .iter()
            .map(|(name, point)| {
                let coordinate = |n: f64| if n == 0.0 { 0.0 } else { n };
                (name.clone(), CanvasPlacement { x: coordinate(point.x), y: coordinate(point.y) })
            })
            .collect(),
        note: norm_note(&page.note),
        file: norm_file_note(&page.file),
        placements_note: norm_line_note(&page.placements_note),
    }
}

pub fn normalize_file(file: &File) -> File {
    match file {
        File::Package { language, manifest } => {
            File::Package { language: *language, manifest: normalize_manifest(manifest) }
        }
        File::Contract(contract) => File::Contract(normalize_contract(contract)),
        File::Types(types) => File::Types(normalize_types(types)),
        File::Variables(collection) => File::Variables(normalize_collection(collection)),
        File::Sample(sample) => File::Sample(normalize_sample(sample)),
        File::Thing(tree) => File::Thing(normalize_tree(tree)),
        File::Page(page) => File::Page(normalize_page(page)),
    }
}

/// N(d) for a package (08 §5.1).
pub fn normalize_package(package: &Package) -> Package {
    Package {
        language: package.language,
        manifest: normalize_manifest(&package.manifest),
        contract: package.contract.as_ref().map(normalize_contract),
        types: package.types.as_ref().map(normalize_types),
        variables: package.variables.iter().map(|(k, c)| (k.clone(), normalize_collection(c))).collect(),
        pages: package.pages.iter().map(|(k, p)| (k.clone(), normalize_page(p))).collect(),
        templates: package.templates.iter().map(|(k, t)| (k.clone(), normalize_tree(t))).collect(),
        samples: package.samples.iter().map(|(k, s)| (k.clone(), normalize_sample(s))).collect(),
    }
}

/// Normalize an owned edit relative to an already-normal document.
pub(crate) fn normalize_edited(mut package: Package, previous: &Package) -> Package {
    use super::source::unchanged;

    if !unchanged(&previous.manifest, &package.manifest) {
        package.manifest = normalize_manifest(&package.manifest);
    }
    if let Some(contract) = &mut package.contract
        && previous.contract.as_ref().is_none_or(|before| !unchanged(before, contract))
    {
        *contract = normalize_contract(contract);
    }
    if let Some(types) = &mut package.types
        && previous.types.as_ref().is_none_or(|before| !unchanged(before, types))
    {
        *types = normalize_types(types);
    }
    for (name, collection) in &mut package.variables {
        if previous.variables.get(name).is_none_or(|before| !unchanged(before, collection)) {
            *collection = normalize_collection(collection);
        }
    }
    for (name, page) in &mut package.pages {
        if previous.pages.get(name).is_none_or(|before| !unchanged(before, page)) {
            *page = normalize_page(page);
        }
    }
    for (name, tree) in &mut package.templates {
        if previous.templates.get(name).is_none_or(|before| !unchanged(before, tree)) {
            *tree = normalize_tree(tree);
        }
    }
    for (name, sample) in &mut package.samples {
        if previous.samples.get(name).is_none_or(|before| !unchanged(before, sample)) {
            *sample = normalize_sample(sample);
        }
    }
    package
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_holes_are_unfinished_values_even_when_nested_in_another_value() {
        for node in [
            Node::Navigate { screen: Some(NameOrHole::Hole), arguments: None, replace: false, back: false },
            Node::Invoke { target: NameOrHole::Hole, arguments: Vec::new() },
            Node::Reload { source: NameOrHole::Hole },
            Node::Emit { event: NameOrHole::Hole, payload: None },
            Node::Undo { state: NameOrHole::Hole },
            Node::Redo { state: NameOrHole::Hole },
            Node::ClearHistory { state: NameOrHole::Hole },
            Node::GroupHistory { state: NameOrHole::Hole, key: Value::Number(1.0) },
        ] {
            let value = expr(node);
            assert!(has_hole(&value), "{value:?}");
            let nested =
                Value::record([(Rc::from("actions"), Value::list(vec![value]))].into_iter().collect());
            assert!(has_hole(&nested));
        }
        assert!(!has_hole(&expr(Node::Invoke {
            target: NameOrHole::Name(Rc::from("submit")),
            arguments: Vec::new()
        })));
    }

    #[test]
    fn cached_depth_skips_walks() {
        let flat_record = Value::record([(Rc::from("value"), Value::None)].into_iter().collect());
        let nested = Value::expr(Node::Call {
            function: Rc::from("example"),
            args: vec![Value::list(vec![flat_record.clone()])],
        });
        for (value, depth) in [
            (Value::None, 0),
            (Value::list(Vec::new()), 1),
            (flat_record, 1),
            (Value::expr(Node::SelfRef), 1),
            (nested.clone(), 3),
        ] {
            assert_eq!(value.nesting(), depth);
            DEPTH_WALKS.set(0);
            for budget in 0..=4 {
                assert_eq!(depth_exceeds(&value, budget), depth > budget);
            }
            assert_eq!(DEPTH_WALKS.get(), 0, "known depth does not visit children");
        }

        let mut replaced = Record::new();
        replaced.insert(Rc::from("value"), Value::None);
        replaced.insert(Rc::from("value"), nested);
        let replaced = Value::record(replaced);
        assert_eq!(replaced.cached_nesting(), None);
        for budget in 0..=5 {
            DEPTH_WALKS.set(0);
            assert_eq!(depth_exceeds(&replaced, budget), 4 > budget);
            assert_eq!(DEPTH_WALKS.get(), 1, "only the unknown record is walked");
            assert_eq!(replaced.cached_nesting(), None, "the bounded check does not count the depth");
        }
        assert_eq!(replaced.nesting(), 4);
        DEPTH_WALKS.set(0);
        assert!(!depth_exceeds(&replaced, 4));
        assert_eq!(DEPTH_WALKS.get(), 0);

        let limit = crate::eval::limits::VALUE_NESTING;
        let depth = limit + 1;
        let (mut known, mut unknown) = (Value::None, Value::None);
        for _ in 0..depth {
            known = Value::list(vec![known]);
            let mut record = Record::new();
            record.insert(Rc::from("value"), Value::None);
            record.insert(Rc::from("value"), unknown);
            unknown = Value::record(record);
        }
        for budget in [0, 1, limit - 1, limit, depth, depth + 1] {
            DEPTH_WALKS.set(0);
            assert_eq!(depth_exceeds(&known, budget), depth > budget);
            assert_eq!(DEPTH_WALKS.get(), 0);
            assert_eq!(depth_exceeds(&unknown, budget), depth > budget);
            assert_eq!(DEPTH_WALKS.get(), depth.min(budget + 1), "unknown depth stops at the budget");
            assert_eq!(unknown.cached_nesting(), None);
        }
    }
}
