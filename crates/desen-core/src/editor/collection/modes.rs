//! Shared mode renames follow native syntax and resolved declaration bindings.
//! Unprovable producers and escapes are refused before the document is written.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::{identity_of, missing};
use crate::check::{self, Typing};
use crate::editor::{
    Page, Rejection, ThingRef, refs,
    tree::{self, Edit},
};
use crate::syntax::{
    document::{Package, ThingTree},
    identity,
    node::{BinaryOp, DeclEntry, MatchSubject, Node},
};
use crate::value::{Record, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Map,
    Mode,
}

#[derive(Clone)]
struct Definition {
    value: Option<Value>,
    ty: Option<Value>,
    persisted: bool,
}

struct Plan<'a> {
    typing: &'a Typing,
    axis: &'a str,
    mode: Option<&'a str>,
    new: &'a str,
    definitions: BTreeMap<String, Definition>,
    roles: BTreeMap<String, Role>,
    active: BTreeSet<String>,
    replacements: BTreeMap<usize, Value>,
    consumed: BTreeSet<usize>,
}

fn node_id(value: &Value) -> Option<usize> {
    match value {
        Value::Expr(node) => Some(crate::syntax::span_addr::<Node>(node)),
        _ => None,
    }
}

fn refused() -> Rejection {
    Rejection::new(
        "Mode rename cannot prove this dynamic producer, binding or consumer preserves its meaning.",
    )
}

fn effective_map(value: &Value) -> bool {
    let Some(Node::Member { target, name }) = value.as_node() else { return false };
    if &**name != "mode" {
        return false;
    }
    let Some(Node::Member { target, name }) = target.as_node() else { return false };
    &**name == "state"
        && matches!(
            target.as_node(),
            Some(Node::SelfRef | Node::Parent | Node::Thing { .. } | Node::ThingId { .. })
        )
}

fn word(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) => Some(text),
        _ => None,
    }
}

/// Data functions take a datapath list, unlike an index expression.
fn path_key(value: &Value) -> Option<&str> {
    let items: &[Value] = match value {
        Value::List(items) => items,
        _ => match value.as_node()? {
            Node::List { items } => items,
            _ => return None,
        },
    };
    if items.len() == 1 { word(&items[0]) } else { None }
}

fn key_path(name: &str) -> Value {
    Value::list(vec![Value::text(name)])
}

/// Only a literal empty native datapath denotes a root merge here.
fn empty_path(value: &Value) -> bool {
    match value {
        Value::List(items) => items.is_empty(),
        Value::Expr(node) => matches!(&**node, Node::List { items } if items.is_empty()),
        _ => false,
    }
}

/// The native three-argument conversion preserves every entry's key and value.
/// Keep the native conversion and selectors; no source coercion is introduced.
fn entry_roundtrip(value: &Value) -> Option<(&Value, &Value)> {
    let Node::Call { function, args } = value.as_node()? else { return None };
    if &**function != "to-map" || args.len() != 3 {
        return None;
    }
    let Node::Call { function, args: entries } = args[0].as_node()? else { return None };
    if &**function != "entries" || entries.len() != 1 {
        return None;
    }
    let selector = |value: &Value, field: &str| {
        let Some(Node::Lambda { params, body }) = value.as_node() else { return false };
        let Some(Node::Member { target, name }) = body.as_node() else { return false };
        params.len() == 1
            && &**name == field
            && matches!(target.as_node(), Some(Node::Var { name }) if name == &params[0])
    };
    (selector(&args[1], "key") && selector(&args[2], "value")).then_some((&args[0], &entries[0]))
}

impl Plan<'_> {
    fn binding(&self, value: &Value) -> Option<String> {
        let targets = self.typing.binding_targets(value)?;
        if targets.len() != 1 {
            return None;
        }
        targets.iter().next()?.clone().filter(|id| self.definitions.contains_key(id))
    }

    fn origin(&self, value: &Value, seen: &mut BTreeSet<String>) -> Option<Role> {
        if effective_map(value) {
            return Some(Role::Map);
        }
        match value.as_node()? {
            Node::Var { .. } | Node::StateOf { .. } => {
                let id = self.binding(value)?;
                if let Some(role) = self.roles.get(&id) {
                    return Some(*role);
                }
                if !seen.insert(id.clone()) {
                    return None;
                }
                let role = self.definitions.get(&id)?.value.as_ref().and_then(|v| self.origin(v, seen));
                seen.remove(&id);
                role
            }
            Node::Member { target, name } if self.origin(target, seen) == Some(Role::Map) => {
                (&**name == self.axis).then_some(Role::Mode)
            }
            Node::Index { target, index } if self.origin(target, seen) == Some(Role::Map) => {
                (word(index) == Some(self.axis)).then_some(Role::Mode)
            }
            Node::Call { function, args }
                if &**function == "get"
                    && args.len() == 2
                    && self.origin(&args[0], seen) == Some(Role::Map) =>
            {
                (path_key(&args[1]) == Some(self.axis)).then_some(Role::Mode)
            }
            Node::Call { function, args }
                if matches!(&**function, "put" | "delete-at")
                    && args.first().and_then(|v| self.origin(v, seen)) == Some(Role::Map) =>
            {
                Some(Role::Map)
            }
            Node::Call { function, args }
                if &**function == "merge" && args.len() == 3 && empty_path(&args[1]) =>
            {
                self.origin(&args[0], seen).or_else(|| self.origin(&args[2], seen))
            }
            Node::Call { .. } if entry_roundtrip(value).is_some() => {
                self.origin(entry_roundtrip(value)?.1, seen)
            }
            Node::Cond { then, otherwise, .. }
            | Node::Binary { operator: BinaryOp::Coalesce, left: then, right: otherwise } => {
                self.origin(then, seen).or_else(|| self.origin(otherwise, seen))
            }
            Node::Match { arms, .. } => arms.iter().find_map(|a| self.origin(&a.value, seen)),
            _ => None,
        }
    }

    fn role(&self, value: &Value) -> Option<Role> {
        self.origin(value, &mut BTreeSet::new())
    }

    fn consume(&mut self, value: &Value) {
        if let Some(id) = node_id(value) {
            self.consumed.insert(id);
        }
    }

    fn replace(&mut self, original: &Value, next: Value) -> Value {
        if next != *original
            && let Some(id) = node_id(original)
        {
            self.replacements.insert(id, next.clone());
        }
        next
    }

    fn demand_binding(&mut self, value: &Value, role: Role) -> Result<(), Rejection> {
        let id = self.binding(value).ok_or_else(refused)?;
        if let Some(old) = self.roles.insert(id.clone(), role)
            && old != role
        {
            return Err(refused());
        }
        // Cyclic or externally supplied values have no closed provenance.
        if !self.active.insert(id.clone()) {
            return Err(refused());
        }
        let definition = self.definitions.get(&id).cloned().ok_or_else(refused)?;
        if definition.persisted && (role == Role::Map || self.mode.is_some()) {
            return Err(Rejection::new(
                "Mode rename cannot prove externally persisted state values can be migrated.",
            ));
        }
        self.demand(definition.value.as_ref().ok_or_else(refused)?, role)?;
        if let Some(ty) = &definition.ty {
            if role == Role::Map {
                self.map_type(ty)?;
            } else if self.mode.is_some() {
                self.mode_type(ty)?;
            }
        }
        self.active.remove(&id);
        Ok(())
    }

    fn examples(&mut self, owner: &str, value: &Value) -> Result<Value, Rejection> {
        if self.roles.is_empty() {
            return Ok(value.clone());
        }
        // Record form is only root arguments. Parameter producers are already
        // rejected when their source cannot be proven by the native bindings.
        if check::record_entries(value).is_some() {
            return Ok(value.clone());
        }
        let items = check::list_items(value).ok_or_else(refused)?;
        let mut next = Vec::new();
        for example in items {
            let mut fields = check::record_entries(&example).ok_or_else(refused)?;
            for (key, value) in &mut fields {
                if &**key != "states" {
                    continue;
                }
                let mut states = check::record_entries(value).ok_or_else(refused)?;
                for (path, value) in &mut states {
                    if let Some(target) = self.typing.example_state_target(owner, path)
                        && let Some(role) = self.roles.get(target).copied()
                    {
                        *value = self.demand(value, role)?;
                    }
                }
                *value = rebuild_record(value, states);
            }
            next.push(rebuild_record(&example, fields));
        }
        Ok(if matches!(value, Value::List(_)) {
            Value::list(next)
        } else {
            Value::expr(Node::List { items: next })
        })
    }

    fn map_type(&mut self, value: &Value) -> Result<Value, Rejection> {
        let next = match value.as_node().ok_or_else(refused)? {
            Node::TBuiltin { name, args } if &**name == "map" && args.len() == 1 => {
                if self.mode.is_none() {
                    value.clone()
                } else {
                    Value::expr(Node::TBuiltin { name: name.clone(), args: vec![self.mode_type(&args[0])?] })
                }
            }
            Node::TRecord { fields } => {
                if self.mode.is_none()
                    && fields.iter().any(|(k, _)| &**k == self.axis)
                    && fields.iter().any(|(k, _)| &**k == self.new)
                {
                    return Err(refused());
                }
                let mut fields = fields.clone();
                for (key, ty) in &mut fields {
                    if &**key == self.axis {
                        if self.mode.is_none() {
                            *key = Rc::from(self.new);
                        } else {
                            *ty = self.mode_type(ty)?;
                        }
                    }
                }
                Value::expr(Node::TRecord { fields })
            }
            Node::TOptional { ty } => Value::expr(Node::TOptional { ty: self.map_type(ty)? }),
            Node::TUnion { members } => Value::expr(Node::TUnion {
                members: members.iter().map(|v| self.map_type(v)).collect::<Result<_, _>>()?,
            }),
            _ => return Err(refused()),
        };
        Ok(self.replace(value, next))
    }

    fn mode_type(&mut self, value: &Value) -> Result<Value, Rejection> {
        let Some(node) = value.as_node() else { return Err(refused()) };
        let next = match node {
            Node::TSymbol { name } if Some(&**name) == self.mode => {
                Value::expr(Node::TSymbol { name: Rc::from(self.new) })
            }
            Node::TSymbol { .. } => value.clone(),
            Node::TBuiltin { name, args } if &**name == "symbol" && args.is_empty() => value.clone(),
            Node::TUnion { members } => Value::expr(Node::TUnion {
                members: members.iter().map(|v| self.mode_type(v)).collect::<Result<_, _>>()?,
            }),
            Node::TOptional { ty } => Value::expr(Node::TOptional { ty: self.mode_type(ty)? }),
            // A named/foreign type may serve unrelated values: never mutate it by spelling.
            _ => return Err(refused()),
        };
        Ok(self.replace(value, next))
    }

    fn demand(&mut self, value: &Value, role: Role) -> Result<Value, Rejection> {
        self.consume(value);
        if value.is_none() {
            return Ok(value.clone());
        }
        if role == Role::Mode && self.mode.is_none() {
            return Ok(value.clone());
        }
        if role == Role::Mode
            && let Value::Symbol(name) = value
        {
            return Ok(if Some(&**name) == self.mode { Value::symbol(self.new) } else { value.clone() });
        }
        if role == Role::Map
            && let Value::Record(fields) = value
        {
            return self.map_fields(fields.entries()).map(Value::record);
        }
        if effective_map(value) && role == Role::Map {
            return Ok(value.clone());
        }
        let next = match value.as_node().ok_or_else(refused)? {
            Node::Var { .. } | Node::StateOf { .. } => {
                self.demand_binding(value, role)?;
                value.clone()
            }
            Node::Record { entries } if role == Role::Map => {
                Value::expr(Node::Record { entries: self.map_fields(entries)?.entries().to_vec() })
            }
            Node::Cond { test, then, otherwise } => Value::expr(Node::Cond {
                test: test.clone(),
                then: self.demand(then, role)?,
                otherwise: self.demand(otherwise, role)?,
            }),
            Node::Binary { operator: BinaryOp::Coalesce, left, right } => Value::expr(Node::Binary {
                operator: BinaryOp::Coalesce,
                left: self.demand(left, role)?,
                right: self.demand(right, role)?,
            }),
            Node::Match { subject, arms } => {
                let mut arms = arms.clone();
                for arm in &mut arms {
                    arm.value = self.demand(&arm.value, role)?;
                }
                Value::expr(Node::Match { subject: subject.clone(), arms })
            }
            Node::Member { target, name }
                if role == Role::Mode && self.role(target) == Some(Role::Map) && &**name == self.axis =>
            {
                self.consume(target);
                Value::expr(Node::Member { target: self.demand(target, Role::Map)?, name: name.clone() })
            }
            Node::Index { target, index }
                if role == Role::Mode
                    && self.role(target) == Some(Role::Map)
                    && word(index) == Some(self.axis) =>
            {
                Value::expr(Node::Index { target: self.demand(target, Role::Map)?, index: index.clone() })
            }
            Node::Call { function, args }
                if role == Role::Mode
                    && &**function == "get"
                    && args.len() == 2
                    && self.role(&args[0]) == Some(Role::Map)
                    && path_key(&args[1]) == Some(self.axis) =>
            {
                Value::expr(Node::Call {
                    function: function.clone(),
                    args: vec![self.demand(&args[0], Role::Map)?, args[1].clone()],
                })
            }
            Node::Call { function, args }
                if role == Role::Map && &**function == "merge" && args.len() == 3 && empty_path(&args[1]) =>
            {
                Value::expr(Node::Call {
                    function: function.clone(),
                    args: vec![
                        self.demand(&args[0], Role::Map)?,
                        args[1].clone(),
                        self.demand(&args[2], Role::Map)?,
                    ],
                })
            }
            Node::Call { function, args } if role == Role::Map && entry_roundtrip(value).is_some() => {
                let (entries, source) = entry_roundtrip(value).ok_or_else(refused)?;
                self.consume(entries);
                let Some(Node::Call { function: entry_function, .. }) = entries.as_node() else {
                    return Err(refused());
                };
                Value::expr(Node::Call {
                    function: function.clone(),
                    args: vec![
                        Value::expr(Node::Call {
                            function: entry_function.clone(),
                            args: vec![self.demand(source, Role::Map)?],
                        }),
                        args[1].clone(),
                        args[2].clone(),
                    ],
                })
            }
            Node::Call { function, args }
                if role == Role::Map
                    && matches!(&**function, "put" | "delete-at")
                    && args.len() == if &**function == "put" { 3 } else { 2 } =>
            {
                let key = path_key(&args[1]).ok_or_else(refused)?;
                let mut next = vec![
                    self.demand(&args[0], Role::Map)?,
                    if key == self.axis && self.mode.is_none() {
                        key_path(self.new)
                    } else {
                        args[1].clone()
                    },
                ];
                if args.len() == 3 {
                    next.push(if key == self.axis {
                        self.demand(&args[2], Role::Mode)?
                    } else {
                        args[2].clone()
                    });
                }
                Value::expr(Node::Call { function: function.clone(), args: next })
            }
            _ => return Err(refused()),
        };
        Ok(self.replace(value, next))
    }

    fn map_fields(&mut self, fields: &[(Rc<str>, Value)]) -> Result<Record, Rejection> {
        if self.mode.is_none()
            && fields.iter().any(|(key, _)| &**key == self.axis)
            && fields.iter().any(|(key, _)| &**key == self.new)
        {
            return Err(Rejection::new("Renaming an axis would merge two map keys."));
        }
        fields
            .iter()
            .map(|(key, value)| {
                if &**key == self.axis {
                    Ok((
                        if self.mode.is_none() { Rc::from(self.new) } else { key.clone() },
                        self.demand(value, Role::Mode)?,
                    ))
                } else {
                    Ok((key.clone(), value.clone()))
                }
            })
            .collect()
    }

    fn scan(&mut self, value: &Value, verify: bool) -> Result<(), Rejection> {
        if let Value::List(items) = value {
            for value in items.iter() {
                self.scan(value, verify)?;
            }
            return Ok(());
        }
        if let Value::Record(fields) = value {
            for (_, value) in fields.iter() {
                self.scan(value, verify)?;
            }
            return Ok(());
        }
        let Some(node) = value.as_node() else { return Ok(()) };
        match node {
            Node::Binary { operator: BinaryOp::Eq | BinaryOp::Ne, left, right }
                if self.mode.is_some()
                    && (self.role(left) == Some(Role::Mode) || self.role(right) == Some(Role::Mode)) =>
            {
                let next = Value::expr(Node::Binary {
                    operator: if let Node::Binary { operator, .. } = node {
                        *operator
                    } else {
                        unreachable!()
                    },
                    left: self.demand(left, Role::Mode)?,
                    right: self.demand(right, Role::Mode)?,
                });
                self.replace(value, next);
            }
            Node::Match { subject: MatchSubject::Subject(subject), arms }
                if self.mode.is_some() && self.role(subject) == Some(Role::Mode) =>
            {
                self.demand(subject, Role::Mode)?;
                let mut next = arms.clone();
                for arm in &mut next {
                    if !matches!(arm.pattern.as_node(), Some(Node::Wild)) {
                        arm.pattern = self.demand(&arm.pattern, Role::Mode)?;
                    }
                }
                self.replace(
                    value,
                    Value::expr(Node::Match { subject: MatchSubject::Subject(subject.clone()), arms: next }),
                );
            }
            Node::Member { target, name } if self.role(target) == Some(Role::Map) => {
                self.demand(target, Role::Map)?;
                if &**name == self.axis && self.mode.is_none() {
                    self.replace(
                        value,
                        Value::expr(Node::Member { target: target.clone(), name: Rc::from(self.new) }),
                    );
                }
            }
            Node::Index { target, index } if self.role(target) == Some(Role::Map) => {
                let key = word(index).ok_or_else(refused)?;
                self.demand(target, Role::Map)?;
                if key == self.axis && self.mode.is_none() {
                    self.replace(
                        value,
                        Value::expr(Node::Index { target: target.clone(), index: Value::text(self.new) }),
                    );
                }
            }
            Node::Call { function, args }
                if &**function == "get" && args.len() == 2 && self.role(&args[0]) == Some(Role::Map) =>
            {
                let key = path_key(&args[1]).ok_or_else(refused)?;
                self.demand(&args[0], Role::Map)?;
                if key == self.axis && self.mode.is_none() {
                    self.replace(
                        value,
                        Value::expr(Node::Call {
                            function: function.clone(),
                            args: vec![args[0].clone(), key_path(self.new)],
                        }),
                    );
                }
            }
            Node::Declarations { entries } => {
                for entry in entries {
                    if let Some(default) = &entry.value
                        && let Some(role) = self.role(default)
                    {
                        self.demand(default, role)?;
                    }
                }
            }
            Node::Set { target, value: assigned } => {
                if let Some(role) = self
                    .binding(target)
                    .and_then(|id| self.roles.get(&id).copied())
                    .or_else(|| self.role(target))
                {
                    self.consume(target);
                    let next = self.demand(assigned, role)?;
                    self.replace(value, Value::expr(Node::Set { target: target.clone(), value: next }));
                }
            }
            _ => {}
        }
        if verify
            && let Some(role) = self.role(value)
            && (role == Role::Map || self.mode.is_some())
            && !node_id(value).is_some_and(|id| self.consumed.contains(&id))
        {
            return Err(refused());
        }
        let mut children = Vec::new();
        crate::syntax::normal::for_each_child(node, &mut |child| children.push(child.clone()));
        for child in children {
            self.scan(&child, verify)?;
        }
        Ok(())
    }

    fn materialize(&self, value: &Value) -> Value {
        refs::map_occurrences(value, &mut |original, _| {
            let next = self.replacements.get(&node_id(original)?)?;
            Some(self.materialize(next))
        })
    }
}

fn visit_nodes(value: &Value, f: &mut dyn FnMut(&Node)) {
    match value {
        Value::List(items) => {
            for value in items.iter() {
                visit_nodes(value, f);
            }
        }
        Value::Record(fields) => {
            for (_, value) in fields.iter() {
                visit_nodes(value, f);
            }
        }
        _ => {
            if let Some(node) = value.as_node() {
                f(node);
                crate::syntax::normal::for_each_child(node, &mut |child| visit_nodes(child, f));
            }
        }
    }
}

fn rebuild_record(original: &Value, fields: Vec<(Rc<str>, Value)>) -> Value {
    if matches!(original, Value::Record(_)) {
        Value::record(fields.into_iter().collect())
    } else {
        Value::expr(Node::Record { entries: fields })
    }
}

fn definitions(document: &Package) -> BTreeMap<String, Definition> {
    let mut out = BTreeMap::new();
    for (page, tree) in document
        .pages
        .iter()
        .flat_map(|(name, page)| page.trees.iter().map(move |t| (Page::new(name), t)))
        .chain(document.templates.iter().map(|(name, t)| (Page::template(name), t)))
    {
        for (id, path) in tree::preorder(tree) {
            let owner = ThingRef { page: page.clone(), path }.identity();
            for (key, member) in &tree.things[id.0 as usize].properties {
                if matches!(key.as_str(), "state.local" | "state.derived")
                    && let Some(Node::Declarations { entries }) = member.value.as_node()
                {
                    for entry in entries {
                        out.insert(
                            identity::entry_identity(
                                &identity::member_identity(&owner, key),
                                &entry.name,
                                true,
                            ),
                            Definition {
                                value: entry.value.clone(), ty: entry.ty.clone(),
                                persisted: tree.things[id.0 as usize].property("state.persistence").and_then(|m|m.value.as_node()).is_some_and(|node| matches!(node,Node::Declarations { entries } if entries.iter().any(|p|p.name == entry.name))),
                            },
                        );
                    }
                }
            }
        }
    }
    out
}

fn roots(document: &Package, typing: &Typing) -> Vec<(String, Value, bool)> {
    let mut out = Vec::new();
    for (page, tree) in document
        .pages
        .iter()
        .flat_map(|(name, page)| page.trees.iter().map(move |t| (Page::new(name), t)))
        .chain(document.templates.iter().map(|(name, t)| (Page::template(name), t)))
    {
        for (id, path) in tree::preorder(tree) {
            let owner = ThingRef { page: page.clone(), path }.identity();
            let thing = &tree.things[id.0 as usize];
            for (name, member) in &thing.arguments {
                out.push((identity::member_identity(&owner, name), member.value.clone(), false));
            }
            for (key, member) in &thing.properties {
                out.push((
                    identity::member_identity(&owner, key),
                    member.value.clone(),
                    matches!(key.as_str(), "state.mode" | "structure.package.modes"),
                ));
                if let Some(values) = typing.key_values(&owner, key) {
                    for value in values {
                        out.push((identity::member_identity(&owner, key), value.clone(), false));
                    }
                }
            }
        }
    }
    out
}

pub(super) fn rename(
    edit: &mut Edit,
    collection: &str,
    mode: Option<&str>,
    name: &str,
    target: &str,
) -> Result<(), Rejection> {
    if !crate::syntax::lexer::is_name(name) {
        return Err(Rejection::new("An axis or mode needs a language name."));
    }
    let axis = edit
        .document
        .variables
        .get(collection)
        .and_then(|c| c.axis.as_ref())
        .ok_or_else(|| missing(target))?;
    let old_axis = axis.name.clone();
    if let Some(mode) = mode
        && !axis.modes.iter().any(|m| m == mode)
    {
        return Err(missing(target));
    }
    if mode.unwrap_or(&old_axis) == name {
        return Ok(());
    }
    if !edit.context.mode_sources_complete(&edit.document.manifest) {
        return Err(Rejection::new("Mode rename requires complete local and vendored variables sources."));
    }
    if edit.context.axes().iter().any(|(axis, _)| axis == &old_axis || (mode.is_none() && axis == name)) {
        return Err(Rejection::new("Mode rename would change a shared read-only vendored axis."));
    }
    for found in edit.document.variables.values().filter_map(|c| c.axis.as_ref()) {
        if (mode.is_none() && found.name == name)
            || (mode.is_some() && found.name == old_axis && found.modes.iter().any(|m| m == name))
        {
            return Err(Rejection::new("Mode rename would merge existing axes or modes."));
        }
    }
    let snapshot = check::binding_snapshot(&edit.document, &edit.context);
    let all = roots(&snapshot.normal, &snapshot.typing);
    let mut plan = Plan {
        typing: &snapshot.typing,
        axis: &old_axis,
        mode,
        new: name,
        definitions: definitions(&snapshot.normal),
        roles: BTreeMap::new(),
        active: BTreeSet::new(),
        replacements: BTreeMap::new(),
        consumed: BTreeSet::new(),
    };
    let mut providers = BTreeMap::new();
    for (id, value, provider) in &all {
        if *provider {
            providers.insert(id.clone(), plan.demand(value, Role::Map)?);
        }
    }
    // Discover provenance to a fixed point before rejecting any escape. A later
    // handler or comparison may constrain a declaration visited earlier.
    loop {
        let before = plan.roles.clone();
        let definitions: Vec<_> =
            plan.definitions.iter().map(|(id, def)| (id.clone(), def.clone())).collect();
        for (id, definition) in definitions {
            if let Some(value) = &definition.value
                && let Some(role) = plan.role(value)
            {
                if definition.persisted && (role == Role::Map || mode.is_some()) {
                    return Err(Rejection::new(
                        "Mode rename cannot prove externally persisted state values can be migrated.",
                    ));
                }
                if let Some(old) = plan.roles.insert(id, role)
                    && old != role
                {
                    return Err(refused());
                }
                plan.demand(value, role)?;
                if let Some(ty) = &definition.ty {
                    if role == Role::Map {
                        plan.map_type(ty)?;
                    } else if mode.is_some() {
                        plan.mode_type(ty)?;
                    }
                }
            }
        }
        for (_, value, _) in &all {
            plan.scan(value, false)?;
        }
        if plan.roles == before {
            break;
        }
    }
    for (id, value, _) in &all {
        if let Some(owner) = id.strip_suffix("@structure.example") {
            providers.insert(id.clone(), plan.examples(owner, value)?);
        }
    }
    for (_, value, _) in &all {
        plan.scan(value, true)?;
    }
    // A shared node may denote distinct authored occurrences. Never let an
    // address-based plan silently rewrite an unrelated occurrence of that node.
    let mut occurrences = BTreeMap::<usize, usize>::new();
    for (_, value, _) in &all {
        visit_nodes(value, &mut |node| {
            let id = node as *const Node as usize;
            *occurrences.entry(id).or_default() += 1;
        });
    }
    if plan.replacements.keys().any(|id| occurrences.get(id).copied().unwrap_or(0) > 1) {
        return Err(Rejection::new("Mode rename needs unambiguous authored syntax occurrences."));
    }
    let mut document = snapshot.normal.clone();
    let mut written = Vec::new();
    let mut map = crate::editor::IdentityMap::default();
    for (page, tree) in document
        .pages
        .iter_mut()
        .flat_map(|(name, page)| page.trees.iter_mut().map(move |t| (Page::new(name), t)))
        .chain(document.templates.iter_mut().map(|(name, t)| (Page::template(name), t)))
    {
        rewrite_tree(tree, &page, &plan, &providers, &mut written, &mut map)?;
    }
    for (key, collection) in &mut document.variables {
        let Some(axis) = &mut collection.axis else { continue };
        if axis.name != old_axis {
            continue;
        }
        if let Some(old_mode) = mode
            && !axis.modes.iter().any(|m| m == old_mode)
        {
            continue;
        }
        let base = identity_of(key);
        if let Some(old_mode) = mode {
            for mode in &mut axis.modes {
                if mode == old_mode {
                    *mode = name.to_string();
                }
            }
            for entry in &mut collection.entries {
                if let Some(lines) = &mut entry.modes {
                    for line in lines {
                        if line.mode == old_mode {
                            line.mode = name.to_string();
                        }
                    }
                }
                map.add(
                    format!("{base}/entry:{}/mode:{}", entry.name, identity::escape(old_mode)),
                    Some(format!("{base}/entry:{}/mode:{}", entry.name, identity::escape(name))),
                );
            }
            map.add(
                format!("{base}/axis/mode:{}", identity::escape(old_mode)),
                Some(format!("{base}/axis/mode:{}", identity::escape(name))),
            );
        } else {
            axis.name = name.to_string();
        }
        written.push(base);
    }
    edit.document = document;
    edit.map.then(&map);
    edit.written.extend(written);
    Ok(())
}

fn rewrite_tree(
    tree: &mut ThingTree,
    page: &Page,
    plan: &Plan<'_>,
    providers: &BTreeMap<String, Value>,
    written: &mut Vec<String>,
    map: &mut crate::editor::IdentityMap,
) -> Result<(), Rejection> {
    for (id, path) in tree::preorder(tree) {
        let owner = ThingRef { page: page.clone(), path }.identity();
        let thing = &mut tree.things[id.0 as usize];
        for (key, member) in thing
            .arguments
            .iter_mut()
            .map(|(k, v)| (k.as_str(), v))
            .chain(thing.properties.iter_mut().map(|(k, v)| (k.as_str(), v)))
        {
            let at = identity::member_identity(&owner, key);
            let mut value = providers.get(&at).cloned().unwrap_or_else(|| member.value.clone());
            if let Some(Node::Declarations { entries }) = value.as_node() {
                let mut next: Vec<DeclEntry> = entries.clone();
                for entry in &mut next {
                    let at = identity::entry_identity(&at, &entry.name, true);
                    if let Some(role) = plan.roles.get(&at) {
                        // Re-run only closed literal roots; expression replacements already hold every edit.
                        let definition = &plan.definitions[&at];
                        if *role == Role::Mode
                            && let (Some(old), Some(Value::Symbol(symbol))) = (plan.mode, &definition.value)
                            && &**symbol == old
                        {
                            entry.value = Some(Value::symbol(plan.new));
                        }
                        if *role == Role::Map
                            && let Some(Value::Record(fields)) = &definition.value
                        {
                            let mut fields = fields.entries().to_vec();
                            for (key, value) in &mut fields {
                                if &**key == plan.axis {
                                    if plan.mode.is_none() {
                                        *key = Rc::from(plan.new);
                                    } else if matches!(value,Value::Symbol(s) if Some(&**s)==plan.mode) {
                                        *value = Value::symbol(plan.new);
                                    }
                                }
                            }
                            entry.value = Some(Value::record(fields.into_iter().collect()));
                        }
                    }
                }
                value = Value::expr(Node::Declarations { entries: next });
            }
            value = plan.materialize(&value);
            if value != member.value {
                member.value = value;
                written.push(at);
            }
        }
        let mut keys = BTreeSet::new();
        for (key, _) in &mut thing.properties {
            if let Some(args) = plan.typing.key_values(&owner, key) {
                let next: Vec<_> = args.iter().map(|v| plan.materialize(v)).collect();
                if next != args {
                    let parts = next
                        .iter()
                        .map(crate::syntax::printer::inline_text)
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(refused)?;
                    let path = key.split('(').next().unwrap_or(key);
                    let renamed = crate::syntax::parse_key(&format!("{path}({})", parts.join(", ")))
                        .map_err(|_| refused())?;
                    map.add(
                        identity::member_identity(&owner, key),
                        Some(identity::member_identity(&owner, &renamed)),
                    );
                    written.push(identity::member_identity(&owner, &renamed));
                    *key = renamed;
                }
            }
            if !keys.insert(key.clone()) {
                return Err(Rejection::new("Mode rename would merge two property keys."));
            }
        }
    }
    Ok(())
}
