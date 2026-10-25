//! Variables files (02 §8): each collection's type, its axis and the axes of
//! the package, the mode lines of each entry, each value as a constant of
//! the collection's type, and `var()` cycles; the keys and literal modes of
//! `state.mode` (04 §7.3); the values a `var()` takes in its modes
//! (schema/00 §13.2 item 2).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::model::FileDoc;
use super::types::Place;
use super::{At, Checker, Cx, EventTy};
use crate::syntax::SpanKind;
use crate::syntax::document::{Collection, File, ModeValue, VarEntry};
use crate::syntax::node::{DeclEntry, Node};
use crate::syntax::normal::for_each_child;
use crate::types::{Type, TypeEnv, TypeName};
use crate::value::Value;

/// One written value of an entry: its file, collection and entry, and its
/// mode line in the per-mode form.
struct Written<'d> {
    file: usize,
    identity: String,
    entry: usize,
    mode: Option<&'d ModeValue>,
    at: &'d VarEntry,
    value: &'d Value,
}

impl<'a> Checker<'a> {
    /// The checks of every variables file (02 §8.2–§8.5).
    pub(super) fn variables(&mut self, docs: &'a [Rc<FileDoc>]) {
        let mut axes: BTreeMap<&str, &[String]> = BTreeMap::new();
        let mut entries: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        let mut written: Vec<Written<'a>> = Vec::new();
        for (index, doc) in docs.iter().enumerate() {
            let File::Variables(collection) = &doc.file else { continue };
            self.set_file(index);
            let base = format!("{}#{}", doc.path, collection.name);
            let ty = self.collection_type(collection, &base);
            if let Some(scope) = &collection.scope {
                self.identity = Some(format!("{base}/scope"));
                for path in &scope.paths {
                    if crate::schema::entry(path).is_none() {
                        self.report("D2102", format!("`{path}` is not a schema path."), At::Scope(scope));
                    } else if super::tokens::covered_by(path, &ty, self.types).is_empty() {
                        self.report(
                            "D2105",
                            format!("No token line at or under `{path}` takes a `{ty}`, so this scope path has no effect."),
                            At::Scope(scope),
                        );
                    }
                }
            }
            if let Some(axis) = &collection.axis {
                self.identity = Some(format!("{base}/axis"));
                for (at, mode) in axis.modes.iter().enumerate() {
                    if axis.modes.iter().take(at).any(|m| m == mode) {
                        self.report(
                            "D2204",
                            format!("The mode `{mode}` is written twice in the axis `{}`.", axis.name),
                            At::Axis(axis),
                        );
                    }
                }
                match axes.get(axis.name.as_str()) {
                    Some(first) if *first != axis.modes.as_slice() => self.report(
                        "D2202",
                        format!(
                            "Another collection of this package declares the axis `{}` as `{}`.",
                            axis.name,
                            first.join(" | ")
                        ),
                        At::Axis(axis),
                    ),
                    Some(_) => {}
                    None => {
                        axes.insert(&axis.name, &axis.modes);
                    }
                }
            }
            for entry in &collection.entries {
                let number = entries.len();
                let number = *entries.entry((&collection.name, &entry.name)).or_insert(number);
                let identity = format!("{base}/entry:{}", entry.name);
                self.identity = Some(identity.clone());
                self.line = self.text.find(SpanKind::VarEntry, entry);
                self.mode_lines(collection, entry);
                match &entry.modes {
                    None => {
                        self.entry_value(&entry.value, &ty);
                        written.push(Written {
                            file: index,
                            identity,
                            entry: number,
                            mode: None,
                            at: entry,
                            value: &entry.value,
                        });
                    }
                    Some(modes) => {
                        for mode in modes {
                            let identity = format!("{identity}/mode:{}", mode.mode);
                            self.identity = Some(identity.clone());
                            self.line = self.text.find(SpanKind::ModeValue, mode);
                            self.entry_value(&mode.value, &ty);
                            written.push(Written {
                                file: index,
                                identity,
                                entry: number,
                                mode: Some(mode),
                                at: entry,
                                value: &mode.value,
                            });
                        }
                    }
                }
            }
        }
        self.variable_cycles(&entries, &written);
        self.line = None;
        self.identity = None;
    }

    /// The collection's type T, and D2203 when T is not allowed (02 §8.2
    /// item 3).
    fn collection_type(&mut self, collection: &'a Collection, base: &str) -> Type {
        self.identity = Some(format!("{base}/type"));
        if super::tokens::limit(&collection.ty).is_some() {
            self.report(
                "D2203",
                "A collection's type is a value type, not the tokens of another collection.",
                At::Value(&collection.ty),
            );
            return Type::Any;
        }
        let ty = self.written_type(&collection.ty, Place::Local);
        if let Some(part) = self.disallowed_collection_type(&collection.ty, true, 0, &mut BTreeSet::new()) {
            self.report(
                "D2203",
                format!("A collection's type is a value type; `{part}` is not allowed here."),
                At::Value(&collection.ty),
            );
        }
        ty
    }

    /// Inspect written parts, not the `any` used to recover an unresolved
    /// type. A separate forbidden part still receives D2203 (10 §2.5).
    fn disallowed_collection_type(
        &self,
        ty: &Value,
        top: bool,
        depth: u32,
        seen: &mut BTreeSet<Rc<str>>,
    ) -> Option<String> {
        if depth > super::MAX_DEPTH {
            return None;
        }
        let node = ty.as_node()?;
        match node {
            Node::TBuiltin { name, .. }
                if matches!(
                    &**name,
                    "any" | "time" | "thing" | "file" | "expr" | "handle" | "source" | "stream"
                ) =>
            {
                return Some(name.to_string());
            }
            Node::TBuiltin { name, .. } if top && &**name == "none" => return Some(name.to_string()),
            Node::TToken { collection } if top => return Some(format!("var({collection})")),
            Node::TOptional { ty } => return self.disallowed_collection_type(ty, top, depth + 1, seen),
            Node::TNamed { package: Some(package), name } if &**package == "desen" => {
                let name = TypeName::engine(name);
                return self
                    .types
                    .named(&name)
                    .filter(|_| !self.storable(&Type::Named(name.clone())))
                    .map(|_| format!("desen::{}", name.name));
            }
            Node::TNamed { package: None, name } => {
                if !seen.insert(name.clone()) {
                    return None;
                }
                let model = self.model?;
                let (file, decl) = super::package::type_decls(model.files)
                    .into_iter()
                    .rev()
                    .find(|(_, decl)| decl.name == **name)?;
                model.file(file)?;
                return match &decl.alias {
                    Some(alias) => self.disallowed_collection_type(alias, top, depth + 1, seen),
                    None => decl
                        .fields
                        .iter()
                        .find_map(|field| self.disallowed_collection_type(&field.ty, false, depth + 1, seen)),
                };
            }
            _ => {}
        }
        let mut found = None;
        for_each_child(node, &mut |child| {
            if found.is_none() {
                found = self.disallowed_collection_type(child, false, depth + 1, seen);
            }
        });
        found
    }

    /// Whether a collection's values may have type `ty`: not `none`, and
    /// nothing in it `any`, `time`, `thing`, `file`, `expr` or a handle,
    /// source or stream.
    fn storable(&self, ty: &Type) -> bool {
        if *ty == Type::None {
            return false;
        }
        let mut stack = vec![ty.clone()];
        let mut seen: Vec<Rc<str>> = Vec::new();
        while let Some(ty) = stack.pop() {
            match ty {
                Type::Any
                | Type::Time
                | Type::Thing
                | Type::File
                | Type::Expr
                | Type::Handle(_)
                | Type::Source(_)
                | Type::Stream(_) => return false,
                Type::List(item) | Type::Map(item) | Type::Optional(item) => stack.push(*item),
                Type::Record(fields) => stack.extend(fields.iter().map(|f| f.ty.clone())),
                Type::Union(members) => stack.extend(members.iter().cloned()),
                Type::Named(name) => {
                    if !seen.contains(&name.name) {
                        seen.push(name.name.clone());
                        stack.extend(self.types.named(&name).map(|d| d.definition.clone()));
                    }
                }
                _ => {}
            }
        }
        true
    }

    /// D2210 (02 §8.10): on a line that strict collections cover, the value
    /// takes its value from their tokens only.
    pub(super) fn strict(&mut self, key: &str, value: &Value, site: Option<super::Site>) {
        let Some(model) = self.model else { return };
        let strict: Vec<&str> = model
            .policies(self.types)
            .iter()
            .filter(|p| p.strict && super::tokens::covers_line(&p.covered, key))
            .map(|p| p.name.as_str())
            .collect();
        if strict.is_empty() {
            return;
        }
        let limited = |name: &str| self.declared_limit(site, name).is_some_and(|c| strict.contains(&c));
        if super::tokens::sourced(value, &|c| strict.contains(&c), &limited) {
            return;
        }
        let names = strict.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
        self.report(
            "D2210",
            format!("`{key}` is covered by the strict collection {names}; its value is one of their tokens."),
            At::Value(value),
        );
    }

    /// What a parameter takes (04 §1.2, 05 §3): a `var(c)` parameter the
    /// tokens of `c` (D2406), a ranged one a constant in its range in every
    /// mode (D3016).
    pub(super) fn parameter_value(&mut self, decl: &DeclEntry, value: &Value, site: Option<super::Site>) {
        // An unknown collection is D1104 at the type, and causes nothing more.
        if let Some(collection) = decl.ty.as_ref().and_then(super::tokens::limit)
            && self.model.is_some_and(|model| model.collection(collection).is_some())
        {
            let limited = |name: &str| self.declared_limit(site, name) == Some(collection);
            if !super::tokens::sourced(value, &|c| c == collection, &limited) {
                self.report(
                    "D2406",
                    format!("`${}` takes a token of `{collection}`: `var({collection}.…)`.", decl.name),
                    At::Value(value),
                );
            }
        }
        let Some(text) = &decl.range else { return };
        let Some(range) = parameter_range(text) else { return };
        let values: Vec<&Value> = match value.as_node() {
            Some(Node::Variable { collection, entry }) => self.variable_values(collection, entry),
            _ if value.is_plain() => vec![value],
            _ => Vec::new(),
        };
        if let Some(problem) = values.iter().find_map(|v| super::formats::range_error(&range, text, v)) {
            self.report("D3016", format!("`${}`: {problem}.", decl.name), At::Value(value));
        }
    }

    /// The collection the `var(c)` type of the declaration `$name` visible
    /// at `site` names: the thing's own and its ancestors' declarations.
    pub(super) fn declared_limit(&self, site: Option<super::Site>, name: &str) -> Option<&'a str> {
        let site = site?;
        let tree = self.model?.tree(site.tree)?;
        let mut at = Some(site.thing);
        while let Some(id) = at {
            let info = tree.info(id)?;
            if let Some(decl) = info.decls.iter().find(|d| &*d.name == name) {
                return decl.entry.ty.as_ref().and_then(super::tokens::limit);
            }
            at = info.parent;
        }
        None
    }

    /// D2205: the per-mode form has one line per mode of the axis, in its
    /// order, and needs an axis (02 §8.4 item 4).
    fn mode_lines(&mut self, collection: &Collection, entry: &'a VarEntry) {
        let Some(modes) = &entry.modes else { return };
        match &collection.axis {
            None => self.report(
                "D2205",
                format!(
                    "`{}` has a line per mode, but the collection `{}` has no axis.",
                    entry.name, collection.name
                ),
                At::VarEntry(entry),
            ),
            Some(axis) if !modes.iter().map(|m| &m.mode).eq(axis.modes.iter()) => self.report(
                "D2205",
                format!(
                    "`{}` has one line for each of `{}`, in that order.",
                    entry.name,
                    axis.modes.join(" | ")
                ),
                At::VarEntry(entry),
            ),
            Some(_) => {}
        }
    }

    /// D2209 and the value's type (02 §8.5 items 1–4): a constant of type
    /// `ty` whose `var()`s name entries of the package.
    fn entry_value(&mut self, value: &Value, ty: &Type) {
        if !super::members::is_constant(value, true) {
            self.report(
                "D2209",
                "A variable value is a constant: no state, thing, event, operator or action.",
                At::Value(value),
            );
            return;
        }
        let cx = Cx::new(None, EventTy::Missing);
        self.expr(value, Some(ty), &cx);
    }

    /// D2201 on every value through which its entry reaches itself by
    /// `var()` (02 §8.5 item 5, 10 §2.4 item 1).
    fn variable_cycles(&mut self, entries: &BTreeMap<(&str, &str), usize>, written: &[Written<'a>]) {
        let refs = |value: &Value| {
            let mut found = Vec::new();
            variable_refs(value, &mut found);
            found.into_iter().filter_map(|(c, e)| entries.get(&(&*c, &*e)).copied()).collect::<Vec<_>>()
        };
        let mut edges = vec![Vec::new(); entries.len()];
        let mut targets = Vec::with_capacity(written.len());
        for value in written {
            let to = refs(value.value);
            if let Some(list) = edges.get_mut(value.entry) {
                list.extend(to.iter().copied());
            }
            targets.push(to);
        }
        let component = components(&edges);
        for (value, to) in written.iter().zip(targets) {
            let own = component.get(value.entry);
            if !to.iter().any(|t| component.get(*t) == own) {
                continue;
            }
            self.set_file(value.file);
            self.identity = Some(value.identity.clone());
            self.line = match value.mode {
                Some(mode) => self.text.find(SpanKind::ModeValue, mode),
                None => self.text.find(SpanKind::VarEntry, value.at),
            };
            self.report(
                "D2201",
                format!("`{}` reaches itself through `var()`.", value.at.name),
                At::Value(value.value),
            );
        }
    }

    /// D2207 and D2208 on a `state.mode` line (04 §7.3 items 2–3). With
    /// dependencies, or a variables file that did not parse, axes and modes
    /// this check does not see may be declared: neither is reported.
    pub(super) fn state_modes(&mut self, value: &Value) {
        let Some(model) = self.model else { return };
        let uses = model.manifest.and_then(|(_, m)| m.uses.as_ref()).is_some_and(|u| !u.entries.is_empty());
        if model.variables_unparsed {
            return;
        }
        let vendored = match &model.context.vendored {
            Some(found) => {
                let missing = model
                    .manifest
                    .and_then(|(_, m)| m.uses.as_ref())
                    .is_some_and(|uses| uses.entries.iter().any(|u| !found.aliases.contains(&u.alias)));
                if found.unseen || missing {
                    return;
                }
                found.axes.as_slice()
            }
            None if uses => return,
            None => &[],
        };
        let entries = match value {
            Value::Record(record) => record.entries(),
            Value::Expr(node) => match &**node {
                Node::Record { entries } => entries.as_slice(),
                _ => return,
            },
            _ => return,
        };
        let axes: Vec<(&str, &[String])> = model
            .axes()
            .into_iter()
            .chain(vendored.iter().map(|(name, modes)| (name.as_str(), modes.as_slice())))
            .collect();
        for (key, mode) in entries {
            match axes.iter().find(|(name, _)| *name == &**key) {
                None => self.report(
                    "D2207",
                    format!("No collection of this package or its dependencies declares the axis `{key}`."),
                    At::Value(value),
                ),
                Some(_) => {
                    if let Value::Symbol(m) = mode
                        && !axes
                            .iter()
                            .filter(|(name, _)| *name == &**key)
                            .any(|(_, modes)| modes.iter().any(|declared| declared == &**m))
                    {
                        self.report(
                            "D2208",
                            format!("The axis `{key}` declares no mode `{m}`."),
                            At::Value(mode),
                        );
                    }
                }
            }
        }
    }

    /// The constants `var(collection.entry)` takes in the modes of its
    /// collection, an alias followed into the entry it names (04 §7.2 item
    /// 4); an entry met again is not followed.
    pub(super) fn variable_values(&self, collection: &str, entry: &str) -> Vec<&'a Value> {
        let Some(model) = self.model else { return Vec::new() };
        let mut out = Vec::new();
        let mut seen: Vec<(Rc<str>, Rc<str>)> = Vec::new();
        let mut stack: Vec<(Rc<str>, Rc<str>)> = vec![(Rc::from(collection), Rc::from(entry))];
        while let Some((c, e)) = stack.pop() {
            if seen.contains(&(c.clone(), e.clone())) {
                continue;
            }
            seen.push((c.clone(), e.clone()));
            let Some(found) = model.collection(&c).and_then(|c| c.entries.iter().find(|x| *x.name == *e))
            else {
                continue;
            };
            let values: Vec<&'a Value> = match &found.modes {
                None => vec![&found.value],
                Some(modes) => modes.iter().map(|m| &m.value).collect(),
            };
            for value in values {
                match value.as_node() {
                    Some(Node::Variable { collection, entry }) => {
                        stack.push((collection.clone(), entry.clone()))
                    }
                    _ => out.push(value),
                }
            }
        }
        out
    }
}

/// A parameter's range (04 §1.2): the clamping forms of schema/00 §13.1
/// only, so a value outside it has a nearest value in it.
pub(crate) fn parameter_range(text: &str) -> Option<super::formats::Range> {
    let range = super::formats::parse_range(text)?;
    let inclusive = |bound: Option<(f64, bool)>| bound.is_none_or(|(_, inclusive)| inclusive);
    (inclusive(range.min) && inclusive(range.max) && !range.every).then_some(range)
}

/// Every `var(c.e)` inside a value.
fn variable_refs(value: &Value, out: &mut Vec<(Rc<str>, Rc<str>)>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| variable_refs(item, out)),
        Value::Record(record) => record.iter().for_each(|(_, v)| variable_refs(v, out)),
        Value::Expr(node) => {
            if let Node::Variable { collection, entry } = &**node {
                out.push((collection.clone(), entry.clone()));
                return;
            }
            for_each_child(node, &mut |child| variable_refs(child, out));
        }
        _ => {}
    }
}

/// The strongly connected component of each node of a graph (Kosaraju):
/// two nodes share one when each reaches the other.
fn components(edges: &[Vec<usize>]) -> Vec<usize> {
    let n = edges.len();
    let mut order = Vec::with_capacity(n);
    let mut visited = vec![false; n];
    for start in 0..n {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        if let Some(v) = visited.get_mut(start) {
            *v = true;
        }
        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            match edges.get(node).and_then(|list| list.get(*next)).copied() {
                Some(to) => {
                    *next += 1;
                    if let Some(v) = visited.get_mut(to)
                        && !*v
                    {
                        *v = true;
                        stack.push((to, 0));
                    }
                }
                None => {
                    order.push(node);
                    stack.pop();
                }
            }
        }
    }
    let mut reverse = vec![Vec::new(); n];
    for (from, list) in edges.iter().enumerate() {
        for &to in list {
            if let Some(back) = reverse.get_mut(to) {
                back.push(from);
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    for (id, &root) in order.iter().rev().enumerate() {
        if component.get(root).is_none_or(|&c| c != usize::MAX) {
            continue;
        }
        let mut stack = vec![root];
        if let Some(c) = component.get_mut(root) {
            *c = id;
        }
        while let Some(node) = stack.pop() {
            for &from in reverse.get(node).into_iter().flatten() {
                if let Some(c) = component.get_mut(from)
                    && *c == usize::MAX
                {
                    *c = id;
                    stack.push(from);
                }
            }
        }
    }
    component
}
