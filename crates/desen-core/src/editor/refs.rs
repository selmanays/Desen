//! References between nodes: `@name` resolved as 05 §6.3 item 1 says, the
//! rewrites of a rename (08 §8.10 item 5), and the check that a command
//! leaves every `@name` naming the thing it named.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::Page;
use super::tree::{parents, preorder};
use super::validity::IdentityMap;
use crate::check::locate::member_identity;
use crate::syntax::document::{Member, Package, ThingId, ThingTree};
use crate::syntax::node::{MatchArm, MatchSubject, NameOrHole, Node, expr};
use crate::value::Value;

/// Rebuilds `value` bottom-up, replacing each node `f` gives a value for.
pub(crate) fn map_value(value: &Value, f: &mut dyn FnMut(&Node) -> Option<Value>) -> Value {
    let Some(node) = value.as_node() else { return value.clone() };
    let node = map_children(node, &mut |child| map_value(child, f));
    f(&node).unwrap_or_else(|| expr(node))
}

/// Maps a semantic edit against original held occurrences, before replacing
/// their children. Plain containers keep the same source order.
pub(super) fn map_occurrences(value: &Value, f: &mut dyn FnMut(&Value, &Node) -> Option<Value>) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(|v| map_occurrences(v, f)).collect()),
        Value::Record(fields) => {
            Value::record(fields.iter().map(|(k, v)| (k.clone(), map_occurrences(v, f))).collect())
        }
        _ => {
            let Some(node) = value.as_node() else { return value.clone() };
            let node = map_children(node, &mut |child| map_occurrences(child, f));
            f(value, &node).unwrap_or_else(|| expr(node))
        }
    }
}

/// Calls `f` on every node of `value`, outermost first.
pub(crate) fn visit(value: &Value, f: &mut dyn FnMut(&Node)) {
    if let Some(node) = value.as_node() {
        f(node);
        crate::syntax::normal::for_each_child(node, &mut |child| visit(child, f));
    }
}

fn map_opt(value: &Option<Value>, g: &mut dyn FnMut(&Value) -> Value) -> Option<Value> {
    value.as_ref().map(g)
}

fn map_all(values: &[Value], g: &mut dyn FnMut(&Value) -> Value) -> Vec<Value> {
    values.iter().map(g).collect()
}

fn map_named(values: &[(Rc<str>, Value)], g: &mut dyn FnMut(&Value) -> Value) -> Vec<(Rc<str>, Value)> {
    values.iter().map(|(k, v)| (k.clone(), g(v))).collect()
}

/// `node` with every value directly inside it replaced by `g`'s result.
fn map_children(node: &Node, g: &mut dyn FnMut(&Value) -> Value) -> Node {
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
        | Node::TToken { .. } => node.clone(),
        Node::Thing { name, keys } => Node::Thing { name: name.clone(), keys: map_all(keys, g) },
        Node::ThingId { id } => Node::ThingId { id: g(id) },
        Node::VariablePart { variable, path } => Node::VariablePart { variable: g(variable), path: g(path) },
        Node::Call { function, args } => Node::Call { function: function.clone(), args: map_all(args, g) },
        Node::MemberCall { member, args } => {
            Node::MemberCall { member: member.clone(), args: map_named(args, g) }
        }
        Node::Member { target, name } => Node::Member { target: g(target), name: name.clone() },
        Node::StateOf { target, name } => Node::StateOf { target: g(target), name: name.clone() },
        Node::Apply { target, args } => Node::Apply { target: g(target), args: map_all(args, g) },
        Node::Index { target, index } => Node::Index { target: g(target), index: g(index) },
        Node::Select { target, field, value, tree } => {
            Node::Select { target: g(target), field: field.clone(), value: g(value), tree: *tree }
        }
        Node::Unary { operator, operand } => Node::Unary { operator: *operator, operand: g(operand) },
        Node::Binary { operator, left, right } => {
            Node::Binary { operator: *operator, left: g(left), right: g(right) }
        }
        Node::Cond { test, then, otherwise } => {
            Node::Cond { test: g(test), then: g(then), otherwise: g(otherwise) }
        }
        Node::Match { subject, arms } => Node::Match {
            subject: match subject {
                MatchSubject::Subject(s) => MatchSubject::Subject(g(s)),
                MatchSubject::Tuple(items) => MatchSubject::Tuple(map_all(items, g)),
                MatchSubject::Guard => MatchSubject::Guard,
            },
            arms: arms.iter().map(|a| MatchArm { pattern: g(&a.pattern), value: g(&a.value) }).collect(),
        },
        Node::List { items } => Node::List { items: map_all(items, g) },
        Node::Record { entries } => Node::Record { entries: map_named(entries, g) },
        Node::Text { parts } => Node::Text { parts: map_all(parts, g) },
        Node::Lambda { params, body } => Node::Lambda { params: params.clone(), body: g(body) },
        Node::Alt { options } => Node::Alt { options: map_all(options, g) },
        Node::Tuple { items } => Node::Tuple { items: map_all(items, g) },
        Node::TypeTest { ty } => Node::TypeTest { ty: g(ty) },
        Node::Set { target, value } => Node::Set { target: g(target), value: g(value) },
        Node::Let { name, value } => Node::Let { name: name.clone(), value: g(value) },
        Node::Toggle { target, item } => Node::Toggle { target: g(target), item: map_opt(item, g) },
        Node::Increment { target, by } => Node::Increment { target: g(target), by: map_opt(by, g) },
        Node::Add { value, target, at } => {
            Node::Add { value: g(value), target: g(target), at: map_opt(at, g) }
        }
        Node::Remove { value, target } => Node::Remove { value: g(value), target: g(target) },
        Node::Show { thing } => Node::Show { thing: g(thing) },
        Node::Hide { thing } => Node::Hide { thing: g(thing) },
        Node::Focus { thing } => Node::Focus { thing: g(thing) },
        Node::Scroll { thing, to, animated } => {
            Node::Scroll { thing: g(thing), to: g(to), animated: *animated }
        }
        Node::Navigate { screen, arguments, replace, back } => Node::Navigate {
            screen: screen.clone(),
            arguments: map_opt(arguments, g),
            replace: *replace,
            back: *back,
        },
        Node::Open { url, target, arguments } => {
            Node::Open { url: *url, target: g(target), arguments: map_opt(arguments, g) }
        }
        Node::Copy { value } => Node::Copy { value: g(value) },
        Node::Invoke { target, arguments } => {
            Node::Invoke { target: target.clone(), arguments: map_named(arguments, g) }
        }
        Node::Cancel { handle } => Node::Cancel { handle: g(handle) },
        Node::GroupHistory { state, key } => Node::GroupHistory { state: state.clone(), key: g(key) },
        Node::Emit { event, payload } => Node::Emit { event: event.clone(), payload: map_opt(payload, g) },
        Node::If { test, then, otherwise } => {
            Node::If { test: g(test), then: g(then), otherwise: map_opt(otherwise, g) }
        }
        Node::Each { source, item, index, body } => {
            Node::Each { source: g(source), item: item.clone(), index: index.clone(), body: g(body) }
        }
        Node::Timer { op, delay, body } => Node::Timer { op: *op, delay: g(delay), body: g(body) },
        Node::Declarations { entries } => Node::Declarations {
            entries: entries
                .iter()
                .map(|e| crate::syntax::node::DeclEntry {
                    name: e.name.clone(),
                    ty: map_opt(&e.ty, g),
                    value: map_opt(&e.value, g),
                    key: e.key.clone(),
                    range: e.range.clone(),
                })
                .collect(),
        },
        Node::EventDeclarations { entries } => Node::EventDeclarations {
            entries: entries
                .iter()
                .map(|e| crate::syntax::node::EventDecl {
                    name: e.name.clone(),
                    payload: map_opt(&e.payload, g),
                })
                .collect(),
        },
        Node::Repeat { source, item, index, key } => {
            Node::Repeat { source: g(source), item: item.clone(), index: index.clone(), key: map_opt(key, g) }
        }
        Node::TBuiltin { name, args } => Node::TBuiltin { name: name.clone(), args: map_all(args, g) },
        Node::TRecord { fields } => Node::TRecord { fields: map_named(fields, g) },
        Node::TUnion { members } => Node::TUnion { members: map_all(members, g) },
        Node::TOptional { ty } => Node::TOptional { ty: g(ty) },
        Node::TBind { ty } => Node::TBind { ty: g(ty) },
    }
}

/// What `@name` names from a thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    One(ThingId),
    /// Two things at the same distance (D1002).
    Many,
    /// No thing (D1007).
    Nothing,
}

/// Resolves `@name` from `from` as the checker does (05 §6.3 item 1): in a
/// template its own name is its root; otherwise each ancestor-or-self in
/// turn, itself and then its subtree level by level.
pub(crate) fn resolve(
    tree: &ThingTree,
    up: &[Option<ThingId>],
    template: bool,
    from: ThingId,
    name: &str,
) -> Found {
    if template && tree.root().is_some_and(|root| root.name == name) {
        return Found::One(tree.root);
    }
    let mut ancestor = Some(from);
    let mut steps = 0;
    while let Some(at) = ancestor {
        let mut level = vec![at];
        while !level.is_empty() {
            let found: Vec<ThingId> =
                level.iter().copied().filter(|&id| tree.get(id).is_some_and(|t| t.name == name)).collect();
            match found.as_slice() {
                [one] => return Found::One(*one),
                [_, ..] => return Found::Many,
                [] => {}
            }
            level = level
                .iter()
                .filter_map(|&id| tree.get(id))
                .flat_map(|t| t.children.iter().copied())
                .collect();
        }
        steps += 1;
        if steps > tree.things.len() {
            break;
        }
        ancestor = up.get(at.0 as usize).copied().flatten();
    }
    Found::Nothing
}

/// A key's argument values, when it has an argument list.
fn key_arguments(key: &str) -> Option<(&str, Vec<Value>)> {
    let open = key.find('(')?;
    let path = key.get(..open)?;
    let inner = key.get(open + 1..)?.strip_suffix(')')?;
    let mut args = Vec::new();
    for part in crate::syntax::order::split_arguments(inner) {
        args.push(crate::syntax::parse_expr(part).ok()?);
    }
    Some((path, args))
}

const LISTEN: &str = "events.listen.";

/// The thing segment of an `events.listen.T.E` key.
fn listened(key: &str) -> Option<&str> {
    key.strip_prefix(LISTEN)?.split(['.', '(']).next()
}

/// A key with its argument values and its listened thing rewritten; the
/// same key when nothing changed or the result does not read as a key.
fn rewrite_key(
    key: &str,
    f: &mut dyn FnMut(&Node) -> Option<Value>,
    thing: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let mut out = key.to_string();
    if let Some(segment) = listened(key)
        && let Some(renamed) = thing(segment)
    {
        out = format!("{LISTEN}{renamed}{}", key.get(LISTEN.len() + segment.len()..).unwrap_or(""));
    }
    if let Some((path, args)) = key_arguments(&out) {
        let mapped: Vec<Value> = args.iter().map(|a| map_value(a, f)).collect();
        if mapped != args {
            let texts: Option<Vec<String>> = mapped.iter().map(crate::syntax::printer::inline_text).collect();
            if let Some(texts) = texts
                && let Ok(canonical) = crate::syntax::parse_key(&format!("{path}({})", texts.join(", ")))
            {
                out = canonical;
            }
        }
    }
    out
}

/// Rewrites every `@old` in `tree` that names `target` to `@new`, where
/// `old` is the target's name, in values and in keys (08 §8.10 item 5).
/// Returns the identities of the lines it changed, as they were.
pub(crate) fn rename_thing(
    tree: &mut ThingTree,
    page: &Page,
    template: bool,
    target: ThingId,
    new: &str,
) -> Vec<String> {
    let before = tree.clone();
    let up = parents(&before);
    let Some(old) = before.get(target).map(|t| t.name.clone()) else { return Vec::new() };
    let mut changed = Vec::new();
    for (site, path) in preorder(&before) {
        let identity = format!("{}#{}", page.file(), path.join("/"));
        let names = |name: &str| -> bool {
            name == old && resolve(&before, &up, template, site, name) == Found::One(target)
        };
        let mut rename = |node: &Node| -> Option<Value> {
            match node {
                Node::Thing { name, keys } if names(name) => {
                    Some(expr(Node::Thing { name: Rc::from(new), keys: keys.clone() }))
                }
                _ => None,
            }
        };
        let Some(thing) = tree.things.get_mut(site.0 as usize) else { continue };
        for (name, member) in thing.arguments.iter_mut() {
            let value = map_value(&member.value, &mut rename);
            if value != member.value {
                member.value = value;
                changed.push(member_identity(&identity, name));
            }
        }
        let mut properties = Vec::with_capacity(thing.properties.len());
        for (key, member) in &thing.properties {
            let value = map_value(&member.value, &mut rename);
            let new_key =
                rewrite_key(key, &mut rename, &mut |segment| names(segment).then(|| new.to_string()));
            if value != member.value || new_key != *key {
                changed.push(member_identity(&identity, key));
            }
            properties.push((new_key, Member { value, note: member.note.clone() }));
        }
        thing.properties = properties;
    }
    changed
}

/// Whether an example of this independent tree presents the moved subtree.
/// Example state and forced properties belong to this tree's scope.
pub(crate) fn has_example_for(tree: &ThingTree, path: &[String]) -> bool {
    let Some(member) = tree.root().and_then(|root| root.property("structure.example")) else { return false };
    crate::check::list_items(&member.value).unwrap_or_default().iter().any(|example| {
        crate::check::record_entries(example).unwrap_or_default().iter().any(|(field, value)| {
            matches!(&**field, "states" | "forced")
                && crate::check::record_entries(value).unwrap_or_default().iter().any(|(key, _)| {
                    let target = key.split('@').next().unwrap_or(key);
                    let steps: Vec<&str> = target.split('/').collect();
                    steps.len() >= path.len()
                        && steps
                            .iter()
                            .zip(path)
                            .all(|(step, name)| step.split('[').next() == Some(name.as_str()))
                })
        })
    })
}

/// Rewrites the keys of the page root's examples whose path names the thing
/// at `old` or one under it, so that they name it at `new`: a rename, a
/// move or a `-<n>` suffix changed its path (08 §8.10 item 5, 03 §6 item
/// 6). Paths are thing names from the root. A step keeps its copy key,
/// except the step of an ancestor the move gave it, whose key is not known.
/// Returns the identity of the line it changed, as it was.
pub(crate) fn rewrite_example_paths(
    tree: &mut ThingTree,
    page: &Page,
    old: &[String],
    new: &[String],
) -> Option<String> {
    let root = tree.things.get_mut(tree.root.0 as usize)?;
    let identity = format!("{}#{}", page.file(), root.name);
    let (_, member) = root.properties.iter_mut().find(|(key, _)| key == "structure.example")?;
    let mut keys = |key: &Rc<str>, value: &Value| -> (Rc<str>, Value) {
        (example_path(key, old, new).map_or_else(|| key.clone(), Rc::from), value.clone())
    };
    let value = map_items(&member.value, |example| {
        map_fields(example, |field, value| match &**field {
            "states" | "forced" => (field.clone(), map_fields(value, &mut keys)),
            _ => (field.clone(), value.clone()),
        })
    });
    if value == member.value {
        return None;
    }
    member.value = value;
    Some(member_identity(&identity, "structure.example"))
}

/// Rewrites a state entry path only in the examples of its independent tree.
pub(super) fn rewrite_state_examples(
    tree: &mut ThingTree,
    page: &Page,
    path: &[String],
    key: &str,
    old: &str,
    new: &str,
) -> Option<String> {
    let root = tree.things.get_mut(tree.root.0 as usize)?;
    let identity = format!("{}#{}", page.file(), root.name);
    let (_, member) = root.properties.iter_mut().find(|(key, _)| key == "structure.example")?;
    let value = map_items(&member.value, |example| {
        map_fields(example, |field, value| {
            if &**field != "states" {
                return (field.clone(), value.clone());
            }
            let fields = map_fields(value, |name, value| {
                let renamed = name
                    .split_once('@')
                    .filter(|(steps, tail)| {
                        *tail == format!("{key}:${old}")
                            && steps.split('/').count() == path.len()
                            && steps
                                .split('/')
                                .zip(path)
                                .all(|(step, name)| step.split('[').next() == Some(name.as_str()))
                    })
                    .map(|(steps, _)| Rc::from(format!("{steps}@{key}:${new}")));
                (renamed.unwrap_or_else(|| name.clone()), value.clone())
            });
            (field.clone(), fields)
        })
    });
    if value == member.value {
        return None;
    }
    member.value = value;
    Some(member_identity(&identity, "structure.example"))
}

/// An example key (`"<path>"`, `"<path>@state.local:$x"`) with its path
/// moved from `old` to `new`; `None` when it does not change.
fn example_path(key: &str, old: &[String], new: &[String]) -> Option<String> {
    let (path, rest) = key.find('@').map_or((key, ""), |at| key.split_at(at));
    let steps: Vec<&str> = path.split('/').collect();
    let name = |step: &str| step.find('[').map_or(step, |at| &step[..at]).to_string();
    let copy_key = |step: &str| step.find('[').map_or("", |at| &step[at..]).to_string();
    if steps.len() < old.len() || steps.iter().zip(old).any(|(step, old)| name(step) != *old) {
        return None;
    }
    let shared = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let own = steps.get(old.len().checked_sub(1)?).copied().unwrap_or("");
    let mut out: Vec<String> = new
        .iter()
        .enumerate()
        .map(|(i, name)| match steps.get(i) {
            Some(step) if i < shared => step.to_string(),
            _ if i + 1 == new.len() => format!("{name}{}", copy_key(own)),
            _ => name.clone(),
        })
        .collect();
    out.extend(steps.iter().skip(old.len()).map(|step| step.to_string()));
    let moved = format!("{}{rest}", out.join("/"));
    (moved != key).then_some(moved)
}

/// A list value, plain or a literal, with each item replaced by `f`'s.
fn map_items(value: &Value, mut f: impl FnMut(&Value) -> Value) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(&mut f).collect()),
        Value::Expr(_) => match value.as_node() {
            Some(Node::List { items }) => expr(Node::List { items: items.iter().map(f).collect() }),
            _ => value.clone(),
        },
        _ => value.clone(),
    }
}

/// A record value, plain or a literal, with each field replaced by `f`'s.
fn map_fields(value: &Value, mut f: impl FnMut(&Rc<str>, &Value) -> (Rc<str>, Value)) -> Value {
    match value {
        Value::Record(fields) => Value::record(fields.iter().map(|(k, v)| f(k, v)).collect()),
        Value::Expr(_) => match value.as_node() {
            Some(Node::Record { entries }) => {
                expr(Node::Record { entries: entries.iter().map(|(k, v)| f(k, v)).collect() })
            }
            _ => value.clone(),
        },
        _ => value.clone(),
    }
}

/// Every line of every editable source, with its identity, for rewrites across files.
fn each_line(document: &mut Package, f: &mut dyn FnMut(&str, &mut Value) -> bool) -> Vec<String> {
    let mut changed = Vec::new();
    let sources = document
        .pages
        .iter_mut()
        .flat_map(|(name, page)| page.trees.iter_mut().map(move |tree| (Page::new(name), tree)))
        .chain(document.templates.iter_mut().map(|(name, tree)| (Page::template(name), tree)));
    for (page, tree) in sources {
        let order = preorder(tree);
        for (id, path) in order {
            let identity = format!("{}#{}", page.file(), path.join("/"));
            let Some(thing) = tree.things.get_mut(id.0 as usize) else { continue };
            for (key, member) in
                thing.arguments.iter_mut().chain(thing.properties.iter_mut().map(|(k, m)| (&*k, m)))
            {
                if f(key, &mut member.value) {
                    changed.push(member_identity(&identity, key));
                }
            }
        }
    }
    changed
}

/// A screen's rename: `navigate` and `open` targets and the manifest's
/// `entry` (08 §8.10 item 5).
pub(crate) fn rename_screen(document: &mut Package, old: &str, new: &str) -> Vec<String> {
    let mut rename = |node: &Node| -> Option<Value> {
        match node {
            Node::Navigate { screen: Some(NameOrHole::Name(name)), arguments, replace, back }
                if &**name == old =>
            {
                Some(expr(Node::Navigate {
                    screen: Some(NameOrHole::Name(Rc::from(new))),
                    arguments: arguments.clone(),
                    replace: *replace,
                    back: *back,
                }))
            }
            Node::Open { url: false, target: Value::Text(name), arguments } if &**name == old => {
                Some(expr(Node::Open { url: false, target: Value::text(new), arguments: arguments.clone() }))
            }
            _ => None,
        }
    };
    let mut changed = each_line(document, &mut |_, value| {
        let mapped = map_value(value, &mut rename);
        let differs = mapped != *value;
        *value = mapped;
        differs
    });
    for (key, member) in document.manifest.options.iter_mut() {
        if key == "entry" && matches!(&member.value, Value::Symbol(name) if &**name == old) {
            member.value = Value::symbol(new);
            changed.push("package.dsn#manifest/option:entry".to_string());
        }
    }
    changed
}

/// A template's rename: the `structure.instance` values that name it.
pub(crate) fn rename_template(document: &mut Package, old: &str, new: &str) -> Vec<String> {
    each_line(document, &mut |key, value| {
        let names = key == "structure.instance" && matches!(value, Value::Symbol(name) if &**name == old);
        if names {
            *value = Value::symbol(new);
        }
        names
    })
}

/// Every `@name` of the document that names one thing: (the identity of
/// the thing it is written on, the identity of the thing it names).
fn pairs(document: &Package) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for (file, tree) in document.source_trees() {
        let Some(page) = Page::from_file(&file) else { continue };
        let template = super::tree::role(tree, "template");
        let up = parents(tree);
        let order = preorder(tree);
        let identities: Vec<(ThingId, String)> =
            order.iter().map(|(id, path)| (*id, format!("{}#{}", page.file(), path.join("/")))).collect();
        let identity_of = |id: ThingId| identities.iter().find(|(i, _)| *i == id).map(|(_, s)| s.clone());
        for (site, site_identity) in &identities {
            let Some(thing) = tree.get(*site) else { continue };
            let mut names: Vec<Rc<str>> = Vec::new();
            let mut values: Vec<&Value> = thing.arguments.values().map(|m| &m.value).collect();
            let mut keyed: Vec<Value> = Vec::new();
            for (key, member) in &thing.properties {
                values.push(&member.value);
                if let Some((_, args)) = key_arguments(key) {
                    keyed.extend(args);
                }
                if let Some(segment) = listened(key) {
                    names.push(Rc::from(segment));
                }
            }
            let mut collect = |node: &Node| {
                if let Node::Thing { name, .. } = node {
                    names.push(name.clone());
                }
            };
            for value in values.into_iter().chain(keyed.iter()) {
                visit(value, &mut collect);
            }
            for name in names {
                if let Found::One(target) = resolve(tree, &up, template, *site, &name)
                    && let Some(target) = identity_of(target)
                {
                    out.insert((site_identity.clone(), target));
                }
            }
        }
    }
    out
}

/// The first `@name` of `before` that no longer names the same thing in
/// `after`, following the identities `map` moved: (the thing it is written
/// on, the thing it named). A reference that named nothing may come to name
/// a thing: that only fixes an error. `before` leaves out the references
/// the command itself takes out of the document.
pub(crate) fn lost(before: &Package, after: &Package, map: &IdentityMap) -> Option<(String, String)> {
    let now = pairs(after);
    pairs(before).into_iter().find(|(site, target)| match (map.map(site), map.map(target)) {
        (Some(site), Some(target)) => !now.contains(&(site, target)),
        _ => false,
    })
}
