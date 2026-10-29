//! Names and scopes (spec 05 §6): `$x`, `@name`, `parent`, `var()`,
//! `.$x` reads and custom event names (06 §4.8).

use super::model::{DeclKind, ThingInfo, TreeDoc};
use super::types::Place;
use super::{At, Checker, Cx, Lazy, LocalKind, Site};
use crate::syntax::document::FileKind;
use crate::syntax::node::{EventDecl, Node};
use crate::types::Type;
use crate::value::Value;

/// A resolved `$x`.
#[derive(Debug, Clone)]
pub(crate) enum Binding {
    Local {
        kind: LocalKind,
        index: usize,
    },
    /// A `structure.each` alias of a thing.
    Alias {
        site: Site,
        item: bool,
    },
    /// A declaration of a thing.
    Decl {
        site: Site,
        index: usize,
        kind: DeclKind,
        bind: bool,
    },
}

/// A resolved custom event declaration.
#[derive(Debug, Clone)]
pub(crate) struct CustomEvent {
    pub site: Site,
    pub payload: Option<Value>,
}

/// The shared lexical tree lookup. Definition-interface queries have no
/// caller expression locals; ordinary checks still resolve those first.
pub(super) fn lookup_in_tree(
    tree: &TreeDoc<'_>,
    site: Site,
    name: &str,
    hide_each: Option<Site>,
) -> Option<Binding> {
    let chain = tree.chain(site.thing);
    for &id in &chain {
        let here = Site { tree: site.tree, thing: id };
        if hide_each == Some(here) {
            continue;
        }
        if let Some(each) = tree.info(id).and_then(|t| t.each.as_ref()) {
            if each.item.as_deref() == Some(name) {
                return Some(Binding::Alias { site: here, item: true });
            }
            if each.index.as_deref() == Some(name) {
                return Some(Binding::Alias { site: here, item: false });
            }
        }
    }
    for &id in &chain {
        let info = tree.info(id)?;
        if let Some(index) = info.decls.iter().position(|d| &*d.name == name) {
            let decl = info.decls.get(index)?;
            let bind = decl.kind == DeclKind::Parameter
                && matches!(decl.entry.ty.as_ref().and_then(Value::as_node), Some(Node::TBind { .. }));
            return Some(Binding::Decl {
                site: Site { tree: site.tree, thing: id },
                index,
                kind: decl.kind,
                bind,
            });
        }
    }
    None
}

impl<'a> Checker<'a> {
    /// Looks `$name` up from `cx`'s site (05 §6.1).
    pub fn lookup(&self, name: &str, cx: &Cx) -> Option<Binding> {
        if let Some(index) = self.locals.iter().rposition(|l| &*l.name == name) {
            let kind = self.locals.get(index).map_or(LocalKind::Let, |l| l.kind);
            return Some(Binding::Local { kind, index });
        }
        let site = cx.site?;
        let model = self.model?;
        let tree = model.tree(site.tree)?;
        lookup_in_tree(tree, site, name, cx.limits.hide_each)
    }

    /// Whether `$name` is visible here, for D1001.
    pub fn visible(&self, name: &str, cx: &Cx) -> bool {
        self.lookup(name, cx).is_some()
    }

    /// `$name` in an expression.
    pub fn var(&mut self, at: &Value, name: &str, cx: &Cx) -> Type {
        let binding = self.lookup(name, cx);
        self.record_binding(at, binding.as_ref());
        let Some(binding) = binding else {
            if !self.loose && !self.site_unknown(cx) {
                self.report("D1006", format!("`${name}` is not declared here."), At::Value(at));
            }
            self.note_unresolved();
            return Type::Any;
        };
        let ty = match binding {
            Binding::Local { index, .. } => {
                let Some(local) = self.locals.get_mut(index) else { return Type::Any };
                local.read = true;
                let (ty, unresolved) = (local.ty.clone(), local.unresolved);
                if unresolved {
                    self.note_unresolved();
                }
                ty
            }
            Binding::Alias { site, item } => {
                self.check_limits_alias(site, cx);
                let (item_ty, index_ty) = self.each_types(site);
                if item { item_ty } else { index_ty }
            }
            Binding::Decl { site, index, kind, .. } => {
                self.check_limits(at, name, site, kind, cx);
                self.decl_type(site, index)
            }
        };
        self.narrowed(&format!("${name}"), ty, cx)
    }

    fn site_unknown(&self, cx: &Cx) -> bool {
        cx.site.is_none()
    }

    fn check_limits_alias(&mut self, _site: Site, _cx: &Cx) {}

    fn check_limits(&mut self, at: &Value, name: &str, site: Site, kind: DeclKind, cx: &Cx) {
        if let Some((own, what)) = cx.limits.own
            && own == site
            && matches!(kind, DeclKind::Local | DeclKind::Derived | DeclKind::Source)
        {
            self.report(
                "D3004",
                format!("{what} is computed before the thing exists, so it cannot read its own `${name}`."),
                At::Value(at),
            );
        }
        if let Some((later_site, later)) = &cx.limits.later
            && *later_site == site
            && kind == DeclKind::Local
            && later.iter().any(|n| &**n == name)
        {
            self.report(
                "D3113",
                format!(
                    "A `state.local` default cannot read `${name}`, which comes later in the same value."
                ),
                At::Value(at),
            );
        }
    }

    /// The type of a declaration, computed once (05 §5.7).
    pub fn decl_type(&mut self, site: Site, index: usize) -> Type {
        match self.decl_types.get(&(site, index)) {
            Some(Lazy::Done(t, unresolved)) => {
                let (t, unresolved) = (t.clone(), *unresolved);
                if unresolved {
                    self.note_unresolved();
                }
                return t;
            }
            Some(Lazy::Computing) => {
                // Reported where the walk reaches the entry (types are
                // computed quietly).
                self.cycles.insert((site, index));
                self.note_unresolved();
                return Type::Any;
            }
            None => {}
        }
        self.decl_types.insert((site, index), Lazy::Computing);
        let before = self.unresolved;
        self.quiet += 1;
        let ty = self.compute_decl_type(site, index);
        self.quiet -= 1;
        let unresolved = self.unresolved != before;
        self.decl_types.insert((site, index), Lazy::Done(ty.clone(), unresolved));
        ty
    }

    fn compute_decl_type(&mut self, site: Site, index: usize) -> Type {
        let Some(model) = self.model else { return Type::Any };
        let Some(decl) = model.decl(site.tree, site.thing, index) else { return Type::Any };
        let place = match decl.kind {
            DeclKind::Parameter => Place::Parameter,
            DeclKind::Local => Place::Local,
            _ => Place::Derived,
        };
        if let Some(ty) = &decl.entry.ty {
            return self.written_type(ty, place);
        }
        match decl.kind {
            DeclKind::Parameter => Type::Any,
            DeclKind::Local => match &decl.entry.value {
                Some(v) => scalar_literal_type(v).unwrap_or(Type::Any),
                None => Type::Any,
            },
            DeclKind::Derived => match &decl.entry.value {
                Some(v) => {
                    // A declaration is checked in its own lexical site, never
                    // with the locals of the expression that requested its type.
                    let locals = std::mem::take(&mut self.locals);
                    let cx = self.site_cx(site).reactive(true);
                    let ty = self.expr(v, None, &cx);
                    self.locals = locals;
                    ty
                }
                None => Type::Any,
            },
            DeclKind::Source => {
                let member = match decl.entry.value.as_ref().and_then(Value::as_node) {
                    Some(Node::MemberCall { member, .. }) => Some(member.clone()),
                    _ => None,
                };
                // `source<R>` with the data member's result; unknown without
                // a contract.
                match member.and_then(|m| self.contract_result(&m, true)) {
                    Some(result) => Type::Source(Box::new(result)),
                    None => Type::Any,
                }
            }
        }
    }

    /// The context of a line of `site` with no event.
    pub fn site_cx(&self, site: Site) -> Cx {
        Cx::new(Some(site), super::EventTy::Missing)
    }

    /// The element and index types of a thing's `structure.each` (05 §5.7).
    pub fn each_types(&mut self, site: Site) -> (Type, Type) {
        let computed = match self.each_types.get(&site) {
            Some(Lazy::Done(t, unresolved)) => Some((t.clone(), *unresolved)),
            Some(Lazy::Computing) => Some((Type::Any, true)),
            None => None,
        };
        let source_ty = match computed {
            Some((t, unresolved)) => {
                if unresolved {
                    self.note_unresolved();
                }
                t
            }
            None => {
                self.each_types.insert(site, Lazy::Computing);
                let before = self.unresolved;
                let source = self
                    .model
                    .and_then(|m| m.thing(site.tree, site.thing))
                    .and_then(|t| t.each.as_ref())
                    .map(|e| e.source);
                let ty = match source {
                    Some(source) => {
                        let mut cx = self.site_cx(site).reactive(true);
                        cx.limits.hide_each = Some(site);
                        self.quiet += 1;
                        let t = self.expr(source, None, &cx);
                        self.quiet -= 1;
                        t
                    }
                    None => Type::Any,
                };
                let unresolved = self.unresolved != before;
                self.each_types.insert(site, Lazy::Done(ty.clone(), unresolved));
                ty
            }
        };
        self.element_types(&source_ty)
    }

    /// The element and index types of a `list`, `map` or their optional.
    pub fn element_types(&self, source: &Type) -> (Type, Type) {
        match self.expand(&source.non_optional()) {
            Type::List(element) => (*element, Type::Number),
            Type::Map(element) => (*element, Type::Text),
            _ => (Type::Any, Type::Any),
        }
    }

    // ---- Things --------------------------------------------------------------

    /// `parent` (05 §6.2): `thing?` on an independent ordinary or screen root.
    /// A template root reads its instance's parent.
    pub fn parent_type(&self, cx: &Cx) -> Type {
        let independent = cx.site.and_then(|s| {
            let tree = self.model?.tree(s.tree)?;
            Some(tree.kind != FileKind::Template && tree.root() == s.thing)
        });
        if independent == Some(true) { Type::optional(Type::Thing) } else { Type::Thing }
    }

    /// `@name[k…]` (05 §6.3, §6.4).
    pub fn thing_named(&mut self, at: &Value, name: &str, keys: &[Value], cx: &Cx) -> Type {
        for key in keys {
            self.expr(key, None, cx);
        }
        // `check-value` does not resolve `@name` (05 §15.9).
        if self.loose {
            self.note_unresolved();
            return Type::Any;
        }
        let Some(site) = cx.site else { return Type::optional(Type::Thing) };
        let Some(model) = self.model else { return Type::optional(Type::Thing) };
        let Some(tree) = model.tree(site.tree) else { return Type::Any };
        let Some(target) = self.resolve_thing(at, tree, site.thing, name) else { return Type::Any };
        if cx.limits.mounted && tree.is_ancestor_or_self(site.thing, target) {
            self.report(
                "D3004",
                format!(
                    "`existence.mounted` is computed before the thing exists, so it cannot read `@{name}`."
                ),
                At::Value(at),
            );
        }
        // The repeated things crossed on the way down to the target.
        let crossed = crossed_repetitions(tree, site.thing, target);
        if crossed != 0 && keys.is_empty() {
            self.report(
                "D1003",
                format!(
                    "`@{name}` is inside a repeated thing; name the copy with keys, like `@{name}[key]`."
                ),
                At::Value(at),
            );
            return Type::optional(Type::Thing);
        }
        if !keys.is_empty() {
            if keys.len() != crossed {
                self.report(
                    "D1605",
                    format!("`@{name}` crosses {} repeated things but has {} keys.", crossed, keys.len()),
                    At::Value(at),
                );
            }
            return Type::optional(Type::Thing);
        }
        if self.always_mounted(tree, site.thing, target) { Type::Thing } else { Type::optional(Type::Thing) }
    }

    /// The native key arity of one named-thing lookup (05 §6.4). The
    /// constructor reuses an argument pack; keys remain ordinary expressions.
    pub(super) fn named_thing_signature(
        &mut self,
        at: &Value,
        name: &str,
        cx: &Cx,
    ) -> Option<super::sig::Overload> {
        let (Some(site), Some(model)) = (cx.site, self.model) else { return None };
        let tree = model.tree(site.tree)?;
        let target = self.resolve_thing(at, tree, site.thing, name)?;
        let count = crossed_repetitions(tree, site.thing, target);
        Some(super::sig::Overload {
            params: (0..count)
                .map(|i| super::sig::SigParam {
                    name: format!("key{}", i + 1).into(),
                    ty: super::sig::SigType::Plain(Type::Any),
                    default: None,
                })
                .collect(),
            variadic: false,
            result: Type::optional(Type::Thing),
            bounds: Vec::new(),
        })
    }

    /// Resolves `@name` from `from` (05 §6.3 item 1).
    pub fn resolve_thing(&mut self, at: &Value, tree: &TreeDoc<'_>, from: u32, name: &str) -> Option<u32> {
        let root = tree.root();
        if tree.kind == FileKind::Template && tree.name == name {
            return Some(root);
        }
        for ancestor in tree.chain(from) {
            // The ancestor itself, then its subtree breadth-first.
            let mut level = vec![ancestor];
            while !level.is_empty() {
                let found: Vec<u32> = level
                    .iter()
                    .copied()
                    .filter(|&id| tree.info(id).is_some_and(|t| t.thing.name == name))
                    .collect();
                match found.as_slice() {
                    [one] => return Some(*one),
                    [_, ..] => {
                        self.report(
                            "D1002",
                            format!("`@{name}` names two things at the same distance; use `@{{id}}` with an `identity.id`."),
                            At::Value(at),
                        );
                        return None;
                    }
                    [] => {}
                }
                level = level
                    .iter()
                    .filter_map(|&id| tree.info(id))
                    .flat_map(|t| t.thing.children.iter().map(|c| c.0))
                    .collect();
            }
        }
        self.report("D1007", format!("`@{name}` names no thing in this file."), At::Value(at));
        None
    }

    /// Whether `target` is mounted whenever `from` is (05 §6.3 item 5).
    fn always_mounted(&self, tree: &TreeDoc<'_>, from: u32, target: u32) -> bool {
        let up = tree.chain(from);
        for id in tree.chain(target) {
            if up.contains(&id) {
                return true;
            }
            let Some(info) = tree.info(id) else { return false };
            if !mounted_literally(self, info) {
                return false;
            }
        }
        true
    }

    /// `var(c.e)` (05 §6.8).
    pub fn variable(&mut self, at: &Value, collection: &str, entry: &str) -> Type {
        if self.loose {
            self.note_unresolved();
            return Type::Any;
        }
        let Some(model) = self.model else { return Type::Any };
        let Some(found) = model.collection(collection) else {
            self.report("D1104", format!("`{collection}` is not a variables collection."), At::Value(at));
            return Type::Any;
        };
        if !found.entries.iter().any(|e| e.name == entry) {
            self.report(
                "D1104",
                format!("The collection `{collection}` has no entry `{entry}`."),
                At::Value(at),
            );
            return Type::Any;
        }
        let ty = found.ty.clone();
        self.quiet += 1;
        let t = self.written_type(&ty, Place::Local);
        self.quiet -= 1;
        t
    }

    /// `@name.$x` (05 §6.6).
    pub fn state_of(&mut self, at: &Value, target: &Value, name: &str, cx: &Cx) -> Type {
        let receiver = self.expr(target, None, cx);
        if self.loose {
            self.note_unresolved();
            return Type::Any;
        }
        let Some(Node::Thing { name: thing, .. }) = target.as_node() else {
            if receiver == Type::Any {
                self.report("D2505", format!("`.${name}` cannot be read on `any`."), At::Value(at));
            } else {
                self.report(
                    "D1101",
                    format!("`.${name}` is read only through an `@name` of this file."),
                    At::Value(at),
                );
            }
            return Type::Any;
        };
        let (Some(site), Some(model)) = (cx.site, self.model) else { return Type::Any };
        let Some(tree) = model.tree(site.tree) else { return Type::Any };
        self.quiet += 1;
        let resolved = self.resolve_thing(at, tree, site.thing, thing);
        self.quiet -= 1;
        let Some(id) = resolved else { return Type::Any };
        let Some(info) = tree.info(id) else { return Type::Any };
        let Some(index) = info.decls.iter().position(|d| &*d.name == name) else {
            self.report("D1102", format!("`@{thing}` declares no `${name}` in this file."), At::Value(at));
            return Type::Any;
        };
        let site = Site { tree: site.tree, thing: id };
        let kind = info.decls[index].kind;
        self.record_binding(at, Some(&Binding::Decl { site, index, kind, bind: false }));
        let ty = self.decl_type(site, index);
        if receiver.is_optional() { Type::optional(ty) } else { ty }
    }

    // ---- Custom events -----------------------------------------------------------

    /// The custom events a thing declares, with its template's interface.
    fn own_events(&self, site: Site) -> Vec<(Site, &'a EventDecl)> {
        let Some(model) = self.model else { return Vec::new() };
        let Some(info) = model.thing(site.tree, site.thing) else { return Vec::new() };
        let mut out: Vec<(Site, &'a EventDecl)> = info.events.iter().map(|e| (site, *e)).collect();
        if let Some(name) = &info.instance
            && let Some(index) = model.template(name)
            && let Some(root) = model.root(index)
            && let Some(events) = model.root_events(index)
        {
            let root = Site { tree: index, thing: root };
            out.extend(events.iter().map(|e| (root, *e)));
        }
        out
    }

    /// Resolves a custom event name from a line of `site` (06 §4.8).
    /// `handler` allows descendants; `None` after reporting.
    pub fn custom_event(&mut self, site: Site, name: &str, handler: bool, at: At<'_>) -> Option<CustomEvent> {
        let model = self.model?;
        let tree = model.tree(site.tree)?;
        let found = |events: Vec<(Site, &EventDecl)>| {
            events
                .into_iter()
                .find(|(_, e)| &*e.name == name)
                .map(|(s, e)| CustomEvent { site: s, payload: e.payload.clone() })
        };
        if let Some(event) = found(self.own_events(site)) {
            return Some(event);
        }
        for ancestor in tree.chain(site.thing).into_iter().skip(1) {
            if let Some(event) = found(self.own_events(Site { tree: site.tree, thing: ancestor })) {
                return Some(event);
            }
        }
        if handler {
            let mut hits: Vec<CustomEvent> = Vec::new();
            let mut stack: Vec<u32> = tree
                .info(site.thing)
                .map(|t| t.thing.children.iter().map(|c| c.0).collect())
                .unwrap_or_default();
            let mut guard = 0;
            while let Some(id) = stack.pop() {
                guard += 1;
                if guard > 100_000 {
                    break;
                }
                let here = Site { tree: site.tree, thing: id };
                if let Some(event) = found(self.own_events(here))
                    && !hits.iter().any(|h| h.site == event.site)
                {
                    hits.push(event);
                }
                if let Some(info) = tree.info(id) {
                    stack.extend(info.thing.children.iter().map(|c| c.0));
                }
            }
            match hits.len() {
                1 => return hits.pop(),
                0 => {}
                _ => {
                    self.report(
                        "D1602",
                        format!(
                            "`{name}` is declared by more than one descendant; the handler cannot tell which."
                        ),
                        at,
                    );
                    return None;
                }
            }
            if !self.unknown_interface(site, true) {
                self.report(
                    "D1601",
                    format!("No custom event `{name}` is declared on this thing, its template, its ancestors or its descendants."),
                    at,
                );
            }
        } else if !self.unknown_interface(site, false) {
            self.report(
                "D1603",
                format!("`emit {name}`: no custom event `{name}` is declared on this thing or an ancestor in this file."),
                at,
            );
        }
        None
    }

    /// Whether a thing the resolution searches is an instance of a template
    /// that does not resolve: its interface is unknown (10 §2.5 item 4).
    fn unknown_interface(&self, site: Site, descendants: bool) -> bool {
        let Some(model) = self.model else { return true };
        let Some(tree) = model.tree(site.tree) else { return true };
        let unresolved = |id: u32| {
            tree.info(id).is_some_and(|t| {
                t.instance.as_ref().is_some_and(|n| t.qualified_instance || model.template(n).is_none())
            })
        };
        if tree.chain(site.thing).into_iter().any(unresolved) {
            return true;
        }
        if descendants {
            let mut stack: Vec<u32> = tree
                .info(site.thing)
                .map(|t| t.thing.children.iter().map(|c| c.0).collect())
                .unwrap_or_default();
            let mut guard = 0;
            while let Some(id) = stack.pop() {
                guard += 1;
                if guard > 100_000 || unresolved(id) {
                    return true;
                }
                if let Some(info) = tree.info(id) {
                    stack.extend(info.thing.children.iter().map(|c| c.0));
                }
            }
        }
        false
    }

    /// The payload type of a resolved custom event.
    pub fn event_payload(&mut self, event: &CustomEvent) -> Option<Type> {
        let payload = event.payload.as_ref()?;
        self.quiet += 1;
        let ty = self.written_type(payload, Place::Payload);
        self.quiet -= 1;
        Some(ty)
    }
}

/// Whether a thing's `existence.mounted` is unwritten or literally `true`
/// in every source, template layer included.
pub(crate) fn mounted_literally(checker: &Checker<'_>, info: &ThingInfo<'_>) -> bool {
    let literal = |v: Option<&Value>| matches!(v, None | Some(Value::Boolean(true)));
    if !literal(info.thing.property("existence.mounted").map(|m| &m.value)) {
        return false;
    }
    if let Some(name) = &info.instance
        && let Some(model) = checker.model
        && let Some(template) = model.template(name)
    {
        return literal(model.root_line(template, "existence.mounted").map(|m| &m.value));
    }
    true
}

/// The type of a scalar literal default (04 §2.1 item 2).
pub(crate) fn scalar_literal_type(value: &Value) -> Option<Type> {
    Some(match value {
        Value::Number(_) => Type::Number,
        Value::Length { .. } => Type::Length,
        Value::Duration(_) => Type::Duration,
        Value::Angle(_) => Type::Angle,
        Value::Color(_) => Type::Color,
        Value::Text(_) => Type::Text,
        Value::Boolean(_) => Type::Boolean,
        _ => return None,
    })
}

/// The same crossing count drives diagnostics and constructor key slots.
fn crossed_repetitions(tree: &TreeDoc<'_>, from: u32, target: u32) -> usize {
    tree.chain(target)
        .into_iter()
        .filter(|&id| {
            tree.info(id).is_some_and(|thing| thing.each.is_some()) && !tree.is_ancestor_or_self(id, from)
        })
        .count()
}
