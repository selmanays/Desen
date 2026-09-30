//! Expressions (spec 05 §5–§12): expected types, literals, names, member
//! access and capability reads, indexing, operators, narrowing, `match`
//! and interpolation.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::sig::{Overload, PayloadField};
use super::types::is_numeric;
use super::{At, Checker, Cx, EventTy, MAX_DEPTH, Narrow};
use crate::schema::{self, Class};
use crate::syntax::node::{BinaryOp, MatchArm, MatchSubject, Node, UnaryOp};
use crate::types::{Field, Type};
use crate::value::Value;

/// A read that is not called yet: a parameterized readout or payload field.
pub(crate) enum Read {
    Value(Type),
    Call { overloads: Vec<Overload>, optional: bool, what: String },
}

/// The primitive types accepted in an interpolation (05 §11). The value
/// builder uses the same set for a part's expected type.
pub(super) const INTERPOLATION_TYPES: &[Type] =
    &[Type::Text, Type::Number, Type::Path, Type::Color, Type::Symbol];

/// A condition's facts (05 §8.5 item 2).
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts2 {
    pub pos: Vec<(String, Narrow)>,
    pub neg: Vec<(String, Narrow)>,
}

impl Facts2 {
    fn swap(self) -> Facts2 {
        Facts2 { pos: self.neg, neg: self.pos }
    }
}

fn intersect(a: &[(String, Narrow)], b: &[(String, Narrow)]) -> Vec<(String, Narrow)> {
    a.iter().filter(|(p, n)| b.iter().any(|(q, m)| p == q && n == m)).cloned().collect()
}

fn union(a: &[(String, Narrow)], b: &[(String, Narrow)]) -> Vec<(String, Narrow)> {
    let mut out = a.to_vec();
    for fact in b {
        if !out.contains(fact) {
            out.push(fact.clone());
        }
    }
    out
}

/// The narrowable path an expression names (05 §8.5 item 1).
pub(crate) fn narrow_path(value: &Value) -> Option<String> {
    match value.as_node()? {
        Node::Var { name } => Some(format!("${name}")),
        Node::Event => Some("event".to_string()),
        Node::Member { target, name } => narrow_path(target).map(|p| format!("{p}.{name}")),
        _ => None,
    }
}

/// Whether a value is written as `none`.
pub(crate) fn is_none_literal(value: &Value) -> bool {
    matches!(value, Value::None)
}

/// The names of a `Member` chain and its base.
fn member_chain(value: &Value) -> (&Value, Vec<Rc<str>>) {
    let mut names = Vec::new();
    let mut at = value;
    while let Some(Node::Member { target, name }) = at.as_node() {
        names.push(name.clone());
        at = target;
    }
    names.reverse();
    (at, names)
}

impl Checker<'_> {
    /// Checks `value` against `expected`, or synthesizes its type. Reports
    /// a value that does not fit (D2406, D2301) and returns its type.
    pub fn expr(&mut self, value: &Value, expected: Option<&Type>, cx: &Cx) -> Type {
        self.depth += 1;
        let ty = if self.depth > MAX_DEPTH {
            Type::Any
        } else {
            let (ty, fitted) = self.synth(value, expected, cx);
            match expected {
                Some(e) if !fitted => self.fit(&ty, e, value),
                _ => ty,
            }
        };
        self.depth -= 1;
        ty
    }

    /// Reports `got` where `expected` is required; returns the type the
    /// value has at that position.
    pub fn fit(&mut self, got: &Type, expected: &Type, at: &Value) -> Type {
        if self.result_kind_probe
            && let (Some(got), Some(expected)) =
                (got.non_optional().kind_class(self.types), expected.kind_class(self.types))
            && got != expected
        {
            self.result_kind_conflict = true;
        }
        if self.assignable(got, expected) {
            return got.clone();
        }
        if got.is_optional() && *got != Type::Any && self.assignable(&got.non_optional(), expected) {
            self.report(
                "D2301",
                format!("This value can be `none`, but `{expected}` is required here; give a default with `??` or test it first."),
                At::Value(at),
            );
        } else {
            self.report("D2406", format!("Expected `{expected}`, found `{got}`."), At::Value(at));
        }
        Type::Any
    }

    /// The type of a value, checked against `expected` where the value
    /// itself carries the expected type inward. The flag says the result
    /// is already fitted.
    fn synth(&mut self, value: &Value, expected: Option<&Type>, cx: &Cx) -> (Type, bool) {
        match value {
            Value::None => (Type::None, false),
            Value::Boolean(_) => (Type::Boolean, false),
            Value::Number(x) => {
                // Literal `0` is also `0ms` (05 §5.2).
                if *x == 0.0 && expected.is_some_and(|e| self.has_member(e, &Type::Duration)) {
                    return (Type::Duration, false);
                }
                (Type::Number, false)
            }
            Value::Length { .. } => (Type::Length, false),
            Value::Flex(_) => (Type::Flex, false),
            Value::Duration(_) => (Type::Duration, false),
            Value::Angle(_) => (Type::Angle, false),
            Value::Color(_) => (Type::Color, false),
            Value::Text(_) => (Type::Text, false),
            Value::Symbol(name) => (self.bare_name(value, name, expected), true),
            Value::Path(path) => (self.path_value(value, path), false),
            Value::List(items) => (self.list_literal(value, items, expected, cx), true),
            Value::Record(record) => (self.record_literal(value, record.entries(), expected, cx), true),
            Value::Thing(_) => (Type::Thing, false),
            Value::Time(_) => (Type::Time, false),
            Value::File(_) => (Type::File, false),
            Value::Handle(handle) => (Type::Handle(Box::new((*handle.result).clone())), false),
            Value::Source(source) => (Type::Source(Box::new((*source.result).clone())), false),
            Value::Expr(node) => self.node(value, node, expected, cx),
        }
    }

    fn node(&mut self, value: &Value, node: &Node, expected: Option<&Type>, cx: &Cx) -> (Type, bool) {
        match node {
            Node::Var { name } => (self.var(value, name, cx), false),
            Node::Thing { name, keys } => (self.thing_named(value, name, keys, cx), false),
            Node::ThingId { id } => {
                self.expr(id, Some(&Type::optional(Type::Text)), cx);
                // `check-value` does not resolve `@{…}` (05 §15.9).
                if self.loose {
                    self.note_unresolved();
                    return (Type::Any, false);
                }
                (Type::optional(Type::Thing), false)
            }
            Node::SelfRef => {
                if cx.limits.mounted {
                    self.report(
                        "D3004",
                        "`existence.mounted` is computed before the thing exists, so it cannot read `self`.",
                        At::Value(value),
                    );
                }
                (Type::Thing, false)
            }
            Node::Parent => (self.parent_type(cx), false),
            Node::Event => (self.event_value(value, cx), false),
            Node::Variable { collection, entry } => (self.variable(value, collection, entry), false),
            Node::Qualified { package, .. } => {
                if !self.loose && !self.uses_alias(package) {
                    self.report(
                        "D1106",
                        format!("`{package}::` names no dependency in `uses`."),
                        At::Value(value),
                    );
                }
                // A dependency's names are not part of this document.
                self.note_unresolved();
                (Type::Any, false)
            }
            Node::Call { function, args } => (self.call(value, function, args, expected, cx), false),
            Node::MemberCall { .. } => {
                // A contract member's result is typed only by `invoke` and
                // `data.binding` (05 §15.9).
                self.note_unresolved();
                (Type::Any, false)
            }
            Node::Member { .. } => match self.read(value, cx) {
                Read::Value(ty) => (ty, false),
                Read::Call { what, .. } => {
                    self.report(
                        "D2505",
                        format!("`{what}` takes arguments; call it, like `{what}(viewport)`."),
                        At::Value(value),
                    );
                    (Type::Any, false)
                }
            },
            Node::StateOf { target, name } => (self.state_of(value, target, name, cx), false),
            Node::Apply { target, args } => (self.apply(value, target, args, cx), false),
            Node::Index { target, index } => (self.index(value, target, index, cx), false),
            Node::Select { target, field, value: v, tree } => {
                (self.select(value, target, field, v, *tree, cx), false)
            }
            Node::Unary { operator, operand } => (self.unary(value, *operator, operand, cx), false),
            Node::Binary { operator, left, right } => {
                self.binary(value, *operator, left, right, expected, cx)
            }
            Node::Cond { test, then, otherwise } => {
                (self.cond(value, test, then, otherwise, expected, cx), true)
            }
            Node::Match { subject, arms } => (self.match_expr(value, subject, arms, expected, cx), true),
            Node::List { items } => (self.list_literal(value, items, expected, cx), true),
            Node::Record { entries } => (self.record_literal(value, entries, expected, cx), true),
            Node::Text { parts } => (self.interpolation(parts, cx), false),
            Node::Lambda { .. } => {
                self.report("D2604", "A lambda is only an argument of a function call.", At::Value(value));
                (Type::Any, true)
            }
            Node::Hole => {
                self.report("D6203", "Fill the hole `?`.", At::Value(value));
                (expected.cloned().unwrap_or(Type::Any), true)
            }
            Node::Wild | Node::Alt { .. } | Node::Tuple { .. } | Node::TypeTest { .. } => {
                self.report(
                    "D1005",
                    "`_`, `|` and type tests are only written in `match` patterns.",
                    At::Value(value),
                );
                (Type::Any, true)
            }
            Node::Declarations { .. } | Node::EventDeclarations { .. } | Node::Repeat { .. } => {
                self.report(
                    "D2406",
                    "A declaration value is only the whole value of its declaration key.",
                    At::Value(value),
                );
                (Type::Any, true)
            }
            n if n.is_action() => {
                self.report("D2707", "An action cannot stand where a value is required.", At::Value(value));
                (Type::Any, true)
            }
            _ => (Type::Any, true),
        }
    }

    // ---- Names and literals ------------------------------------------------

    /// A bare name in a value position (05 §5.3).
    fn bare_name(&mut self, at: &Value, name: &str, expected: Option<&Type>) -> Type {
        if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            self.report("D2509", format!("`{name}` is a type, not a value."), At::Value(at));
            return Type::Any;
        }
        if self.bad_member_name(name) {
            self.report("D1005", format!("`{name}` cannot be a symbol."), At::Value(at));
            return Type::Any;
        }
        let symbol = Type::symbols([name]);
        let Some(expected) = expected else { return symbol };
        let members = self.members(expected);
        if members.iter().any(|m| match m {
            Type::Any | Type::Symbol => true,
            Type::Symbols(list) => list.iter().any(|s| &**s == name),
            _ => false,
        }) {
            return symbol;
        }
        if members.contains(&Type::Path) {
            return self.path_value(at, name);
        }
        for asset in [Type::Font, Type::Image, Type::Vector] {
            if members.iter().any(|member| self.expand(member) == asset) {
                // Package assets are not part of the document; a bare name in
                // an asset position is an asset candidate (05 §15.9).
                return asset;
            }
        }
        match self.symbol_members(expected) {
            Some(list) if !list.is_empty() => {
                let names: Vec<String> = list.iter().map(|s| format!("`{s}`")).collect();
                self.report("D2406", format!("`{name}` is not one of {}.", names.join(", ")), At::Value(at));
            }
            _ => {
                self.report(
                    "D2406",
                    format!("Expected `{expected}`, found the symbol `{name}`."),
                    At::Value(at),
                );
            }
        }
        Type::Any
    }

    fn path_value(&mut self, at: &Value, path: &str) -> Type {
        match schema::entry(path) {
            Some(entry) if entry.class != Class::Value => Type::Path,
            Some(_) => {
                self.report(
                    "D2102",
                    format!("`{path}` is a value of `data.schema`, not a path."),
                    At::Value(at),
                );
                Type::Any
            }
            None => {
                self.report("D2102", format!("`{path}` is not a path of `data.schema`."), At::Value(at));
                Type::Any
            }
        }
    }

    /// The single member of `expected` of the kind a literal needs.
    fn member_of_class(&self, expected: &Type, want: fn(&Type) -> bool) -> Option<Type> {
        self.members(expected).into_iter().find(|m| want(&self.expand(m)))
    }

    fn list_literal(&mut self, at: &Value, items: &[Value], expected: Option<&Type>, cx: &Cx) -> Type {
        let target =
            expected.and_then(|e| self.member_of_class(e, |t| matches!(t, Type::List(_) | Type::Any)));
        if let Some(target) = target {
            let element = match self.expand(&target) {
                Type::List(inner) => *inner,
                _ => Type::Any,
            };
            for item in items {
                self.expr(item, Some(&element), cx);
            }
            return if matches!(target, Type::Any) { Type::list(Type::Any) } else { target };
        }
        let mut joined = Type::Never;
        for item in items {
            let ty = self.expr(item, None, cx);
            match self.join(&joined, &ty) {
                Some(j) => joined = j,
                None => {
                    self.report(
                        "D2403",
                        format!("The items `{joined}` and `{ty}` have no common type; write the type."),
                        At::Value(item),
                    );
                    joined = Type::Any;
                }
            }
        }
        let ty = Type::list(joined);
        match expected {
            Some(e) => self.fit(&ty, e, at),
            None => ty,
        }
    }

    fn record_literal(
        &mut self,
        at: &Value,
        entries: &[(Rc<str>, Value)],
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        let target = expected.and_then(|e| {
            self.members(e)
                .into_iter()
                .find(|m| matches!(self.expand(m), Type::Record(_) | Type::Map(_) | Type::Any))
        });
        let Some(target) = target else {
            let ty = self.synth_record(entries, cx);
            return match expected {
                Some(e) => self.fit(&ty, e, at),
                None => ty,
            };
        };
        let path_map = matches!(&target, Type::Named(n) if n.is_engine() && &*n.name == "PathMap");
        match self.expand(&target) {
            Type::Any => {
                for (_, v) in entries {
                    self.expr(v, None, cx);
                }
                Type::Any
            }
            Type::Map(element) => {
                for (key, v) in entries {
                    if path_map {
                        self.path_map_entry(key, v, cx);
                    } else {
                        self.expr(v, Some(&element), cx);
                    }
                }
                target
            }
            Type::Record(fields) => {
                self.record_fields_check(at, entries, &fields, &target, cx);
                target
            }
            _ => Type::Any,
        }
    }

    fn synth_record(&mut self, entries: &[(Rc<str>, Value)], cx: &Cx) -> Type {
        let names = entries.iter().all(|(k, _)| is_name(k));
        if names {
            let fields: Vec<(Rc<str>, Type)> =
                entries.iter().map(|(k, v)| (k.clone(), self.expr(v, None, cx))).collect();
            return Type::record(fields);
        }
        let mut joined = Type::Never;
        for (_, v) in entries {
            let ty = self.expr(v, None, cx);
            match self.join(&joined, &ty) {
                Some(j) => joined = j,
                None => {
                    self.report(
                        "D2403",
                        format!("The values `{joined}` and `{ty}` have no common type."),
                        At::Value(v),
                    );
                    joined = Type::Any;
                }
            }
        }
        Type::map(joined)
    }

    pub fn record_fields_check(
        &mut self,
        at: &Value,
        entries: &[(Rc<str>, Value)],
        fields: &[Field],
        target: &Type,
        cx: &Cx,
    ) {
        for (key, v) in entries {
            if !is_name(key) {
                self.report(
                    "D2412",
                    format!("A record of `{target}` has name keys; `{key}` is a path or text key."),
                    At::Value(v),
                );
                self.expr(v, None, cx);
                continue;
            }
            match fields.iter().find(|f| f.name == *key) {
                Some(field) => {
                    self.expr(v, Some(&field.ty), cx);
                }
                None => {
                    self.report("D2401", format!("`{target}` has no field `{key}`."), At::Value(v));
                    self.expr(v, None, cx);
                }
            }
        }
        for field in fields {
            if !field.ty.is_optional() && !entries.iter().any(|(k, _)| *k == field.name) {
                self.report(
                    "D2407",
                    format!("The record is missing the field `{}` of `{target}`.", field.name),
                    At::Value(at),
                );
            }
        }
    }

    /// One key of a literal path map (schema/00 §11).
    fn path_map_entry(&mut self, key: &str, value: &Value, cx: &Cx) {
        let Some(ty) = self.path_map_type(key, value) else {
            self.expr(value, None, cx);
            return;
        };
        if !self.fits(value, &ty, cx) {
            self.report("D2106", format!("`{key}` takes `{ty}`; this value does not fit."), At::Value(value));
        }
    }

    /// Whether `value` checks against `ty` without an error; reports nothing.
    pub fn fits(&mut self, value: &Value, ty: &Type, cx: &Cx) -> bool {
        let saved = std::mem::take(&mut self.out);
        let quiet = std::mem::replace(&mut self.quiet, 0);
        let kind_conflict = self.result_kind_conflict;
        self.expr(value, Some(ty), cx);
        let ok = !self.out.iter().any(|d| d.is_error());
        self.out = saved;
        self.quiet = quiet;
        self.result_kind_conflict = kind_conflict;
        ok
    }

    /// The type a path-map key takes, or `None` after reporting D2106.
    pub fn path_map_type(&mut self, key: &str, at: &Value) -> Option<Type> {
        let entry = schema::entry(key);
        let allowed = entry.filter(|e| match e.class {
            Class::Leaf => e.animatable && !e.is_static && e.bind == schema::Bind::No,
            Class::Group | Class::Alias => {
                e.shorthand.is_some()
                    && e.covers.iter().all(|c| schema::entry(c).is_some_and(|l| l.animatable))
            }
            _ => false,
        });
        let Some(entry) = allowed else {
            self.report("D2106", format!("`{key}` cannot be a key of a path map."), At::Value(at));
            return None;
        };
        let text = entry.ty.or(entry.shorthand)?;
        super::sig::plain_type(text)
    }

    // ---- Member access and capability reads ----------------------------------

    fn narrowed(&self, path: &str, ty: Type, cx: &Cx) -> Type {
        match cx.facts.get(path) {
            Some(Narrow::Present) => ty.non_optional(),
            Some(Narrow::To(t)) => t.clone(),
            None => ty,
        }
    }

    /// A member chain: record fields, payload fields and capability reads
    /// (05 §6.9, §9).
    pub fn read(&mut self, value: &Value, cx: &Cx) -> Read {
        let (base, names) = member_chain(value);
        let mut path = narrow_path(base);
        let mut i = 0;
        let mut ty = if let Some(Node::Event) = base.as_node() {
            match &cx.event {
                EventTy::Fields(fields) => {
                    let Some(first) = names.first() else { return Read::Value(self.event_value(base, cx)) };
                    i = 1;
                    let Some((_, field)) = fields.iter().find(|(n, _)| n == first) else {
                        self.report(
                            "D2505",
                            format!("The event's payload has no field `{first}`."),
                            At::Value(value),
                        );
                        return Read::Value(Type::Any);
                    };
                    match field {
                        PayloadField::Value(t) => t.clone(),
                        PayloadField::Call(overloads) => {
                            if names.len() == 1 {
                                return Read::Call {
                                    overloads: overloads.clone(),
                                    optional: false,
                                    what: format!("event.{first}"),
                                };
                            }
                            self.report(
                                "D2505",
                                format!(
                                    "`event.{first}` takes arguments; call it, like `event.{first}(local)`."
                                ),
                                At::Value(value),
                            );
                            return Read::Value(Type::Any);
                        }
                    }
                }
                _ => self.event_value(base, cx),
            }
        } else {
            self.expr(base, None, cx)
        };
        if i == 1
            && let (Some(p), Some(first)) = (&mut path, names.first())
        {
            p.push('.');
            p.push_str(first);
            ty = self.narrowed(p, ty, cx);
        }
        // Whether the receiver is still `self` itself, not a thing reached
        // from it: only a read of that one is a cycle (05 §6.11).
        let mut on_self = matches!(base.as_node(), Some(Node::SelfRef));
        while i < names.len() {
            if matches!(ty, Type::Any) {
                return Read::Value(Type::Any);
            }
            if self.is_thing(&ty) {
                let optional = ty.is_optional();
                let rest: Vec<&str> = names.iter().skip(i).map(|n| &**n).collect();
                // `.parent` is the parent relation, never a path (05 §6.2 item 3).
                if rest.first() == Some(&"parent") {
                    ty = Type::optional(Type::Thing);
                    path = None;
                    on_self = false;
                    i += 1;
                    continue;
                }
                let found = (1..=rest.len()).rev().find_map(|k| {
                    let text = rest.get(..k)?.join(".");
                    schema::entry(&text).map(|entry| (k, entry))
                });
                let Some((k, entry)) = found else {
                    let first = rest.first().copied().unwrap_or("");
                    self.report(
                        "D2102",
                        format!("`{first}` is not a capability of `data.schema`."),
                        At::Value(value),
                    );
                    return Read::Value(Type::Any);
                };
                i += k;
                path = None;
                if cx.limits.own_leaf == Some(entry.path) && on_self && k == rest.len() {
                    self.report(
                        "D2503",
                        format!("This line's value reads `self.{}`, its own leaf.", entry.path),
                        At::Value(value),
                    );
                }
                on_self = false;
                if entry.class == Class::Readout {
                    self.record_readout(value, entry.path);
                }
                let read = self.capability(entry, value);
                match read {
                    Read::Call { overloads, what, .. } => {
                        if i == names.len() {
                            return Read::Call { overloads, optional, what };
                        }
                        self.report("D2505", format!("`{what}` takes arguments; call it."), At::Value(value));
                        return Read::Value(Type::Any);
                    }
                    Read::Value(t) => ty = if optional { Type::optional(t) } else { t },
                }
                continue;
            }
            let Some(name) = names.get(i) else { break };
            ty = self.field(value, &ty, name);
            if let Some(p) = &mut path {
                p.push('.');
                p.push_str(name);
                ty = self.narrowed(p, ty, cx);
            }
            i += 1;
        }
        Read::Value(ty)
    }

    /// What reading `entry` through a thing gives (05 §6.9 item 2–3).
    fn capability(&mut self, entry: &'static schema::SchemaEntry, at: &Value) -> Read {
        let readable = match entry.class {
            Class::Leaf | Class::ModeGroup | Class::Readout => true,
            Class::Construct => entry.ty.is_some_and(|t| t != "repeat"),
            _ => false,
        };
        if !readable {
            self.report(
                "D2104",
                format!("A {} like `{}` cannot be read.", super::keys::class_word(entry.class), entry.path),
                At::Value(at),
            );
            return Read::Value(Type::Any);
        }
        let Some(text) = entry.ty else { return Read::Value(Type::Any) };
        if super::sig::is_signature(text) {
            return match super::sig::signatures(text) {
                Some(overloads) => Read::Call { overloads, optional: false, what: entry.path.to_string() },
                None => Read::Value(Type::Any),
            };
        }
        let ty = super::sig::plain_type(text).unwrap_or(Type::Any);
        Read::Value(if matches!(entry.class, Class::Leaf | Class::ModeGroup) {
            Type::optional(ty)
        } else {
            ty
        })
    }

    /// `.name` on a value of type `ty` (05 §9).
    pub fn field(&mut self, at: &Value, ty: &Type, name: &str) -> Type {
        let optional = ty.is_optional() && *ty != Type::Any;
        let base = self.expand(&ty.non_optional());
        let found = match &base {
            Type::Any => return Type::Any,
            Type::Record(fields) => match fields.iter().find(|f| &*f.name == name) {
                Some(f) => f.ty.clone(),
                None => {
                    self.report(
                        "D2505",
                        format!("`{}` has no field `{name}`.", ty.non_optional()),
                        At::Value(at),
                    );
                    return Type::Any;
                }
            },
            Type::Map(element) => Type::optional((**element).clone()),
            Type::Source(inner) => match name {
                "value" => match self.expand(inner) {
                    Type::List(_) | Type::Map(_) | Type::Optional(_) | Type::Any => (**inner).clone(),
                    _ => Type::optional((**inner).clone()),
                },
                "status" => Type::Named(crate::types::TypeName::engine("LoadStatus")),
                "error" => Type::optional(Type::Named(crate::types::TypeName::engine("Error"))),
                "more" | "reloading" | "paging" => Type::Boolean,
                _ => {
                    self.report("D2505", format!("A source has no field `{name}`."), At::Value(at));
                    return Type::Any;
                }
            },
            Type::Handle(inner) => {
                let stream = matches!(**inner, Type::Stream(_));
                match name {
                    "id" => Type::Text,
                    "status" => Type::Named(crate::types::TypeName::engine("HandleStatus")),
                    "progress" => Type::optional(Type::Number),
                    "result" if stream => Type::None,
                    "result" => Type::optional((**inner).clone()),
                    "last" => match &**inner {
                        Type::Stream(s) => Type::optional((**s).clone()),
                        _ => Type::None,
                    },
                    "error" => Type::optional(Type::Named(crate::types::TypeName::engine("Error"))),
                    _ => {
                        self.report("D2505", format!("A handle has no field `{name}`."), At::Value(at));
                        return Type::Any;
                    }
                }
            }
            Type::File => match name {
                "name" | "type" => Type::Text,
                "size" => Type::Number,
                "image" => Type::optional(Type::Image),
                _ => {
                    self.report("D2505", format!("A file has no field `{name}`."), At::Value(at));
                    return Type::Any;
                }
            },
            Type::Expr => {
                self.report("D2505", "Read the fields of an `expr` with `get`.", At::Value(at));
                return Type::Any;
            }
            Type::Union(_) => {
                self.report(
                    "D2505",
                    format!(
                        "`{}` is a union; narrow it with a type-test `match` before reading `.{name}`.",
                        ty.non_optional()
                    ),
                    At::Value(at),
                );
                return Type::Any;
            }
            other => {
                self.report("D2505", format!("A `{other}` value has no field `{name}`."), At::Value(at));
                return Type::Any;
            }
        };
        if optional { Type::optional(found) } else { found }
    }

    /// `event` itself (05 §6.7).
    pub fn event_value(&mut self, at: &Value, cx: &Cx) -> Type {
        if self.loose {
            self.note_unresolved();
            return Type::Any;
        }
        match &cx.event {
            EventTy::Missing => {
                self.report(
                    "D2309",
                    "There is no event payload here, so `event` cannot be read.",
                    At::Value(at),
                );
                Type::Any
            }
            EventTy::Any => Type::Any,
            EventTy::Record(ty) => self.narrowed("event", ty.clone(), cx),
            EventTy::Fields(fields) => {
                // The payload as a record, for its plain fields.
                let plain: Vec<(Rc<str>, Type)> = fields
                    .iter()
                    .filter_map(|(n, f)| match f {
                        PayloadField::Value(t) => Some((n.clone(), t.clone())),
                        PayloadField::Call(_) => None,
                    })
                    .collect();
                Type::record(plain)
            }
        }
    }

    fn apply(&mut self, at: &Value, target: &Value, args: &[Value], cx: &Cx) -> Type {
        let read = match target.as_node() {
            Some(Node::Member { .. }) => self.read(target, cx),
            _ => Read::Value(self.expr(target, None, cx)),
        };
        match read {
            Read::Call { overloads, optional, what } => {
                let ty = self.overloads(at, &what, &overloads, args, None, cx);
                if optional { Type::optional(ty) } else { ty }
            }
            Read::Value(Type::Any) => {
                for arg in args {
                    self.expr(arg, None, cx);
                }
                Type::Any
            }
            Read::Value(ty) => {
                self.report("D2505", format!("A `{ty}` value cannot be called."), At::Value(at));
                for arg in args {
                    self.expr(arg, None, cx);
                }
                Type::Any
            }
        }
    }

    // ---- Indexing ------------------------------------------------------------

    fn index(&mut self, at: &Value, target: &Value, index: &Value, cx: &Cx) -> Type {
        let ty = self.expr(target, None, cx);
        if let Some((operand, result)) = self.index_types(&ty) {
            if operand == Type::Any {
                self.expr(index, None, cx);
            } else {
                self.index_operand(index, &operand, cx);
            }
            return result;
        }
        match ty.non_optional_in(self.types) {
            Some(Type::Text) => {
                self.report("D2506", "Text cannot be indexed; use `slice(t, i, i + 1)`.", At::Value(at));
            }
            Some(Type::Record(_)) => {
                self.report("D2506", "A record is not indexed; read its field with `.name`.", At::Value(at));
            }
            Some(other) => {
                self.report("D2506", format!("A `{other}` value cannot be indexed."), At::Value(at));
            }
            None => {}
        }
        Type::Any
    }

    /// The index operand and optional result of the actual receiver type.
    pub(super) fn index_types(&self, ty: &Type) -> Option<(Type, Type)> {
        Some(match ty.non_optional_in(self.types) {
            Some(Type::Any) | None => (Type::Any, Type::Any),
            Some(Type::List(element)) => (Type::Number, Type::optional(*element)),
            Some(Type::Map(element)) => (Type::Text, Type::optional(*element)),
            _ => return None,
        })
    }

    fn index_operand(&mut self, index: &Value, want: &Type, cx: &Cx) {
        let ty = self.expr(index, None, cx);
        if ty == Type::Any {
            return;
        }
        if self.assignable(&ty, want) {
            return;
        }
        if self.assignable(&Type::None, &ty)
            && ty.non_optional_in(self.types).is_some_and(|ty| self.assignable(&ty, want))
        {
            self.report("D2301", "An index cannot be `none`; give a default with `??`.", At::Value(index));
            return;
        }
        self.report("D2506", format!("The index must be `{want}`, found `{ty}`."), At::Value(index));
    }

    fn select(
        &mut self,
        at: &Value,
        target: &Value,
        field: &str,
        value: &Value,
        tree: bool,
        cx: &Cx,
    ) -> Type {
        let ty = self.expr(target, None, cx);
        if ty == Type::Any {
            self.expr(value, None, cx);
            return Type::Any;
        }
        if tree {
            let Some(node) = self.tree_node(&ty.non_optional()) else {
                self.report(
                    "D2704",
                    format!("`[tree {field}: …]` needs a tree: a record with `children`; found `{ty}`."),
                    At::Value(at),
                );
                self.expr(value, None, cx);
                return Type::Any;
            };
            return self.select_field(at, &node, field, value, cx);
        }
        match self.expand(&ty.non_optional()) {
            Type::List(element) => self.select_field(at, &element, field, value, cx),
            Type::Map(_) => {
                self.report("D2506", "A map is not selected; index it with `[key]`.", At::Value(at));
                Type::Any
            }
            other => {
                self.report(
                    "D2506",
                    format!("`[{field}: …]` selects from a list, not a `{other}`."),
                    At::Value(at),
                );
                Type::Any
            }
        }
    }

    fn select_field(&mut self, at: &Value, element: &Type, field: &str, value: &Value, cx: &Cx) -> Type {
        let Some(fields) = self.record_fields(element) else {
            self.report("D2506", format!("`{element}` has no fields to select by."), At::Value(at));
            return Type::Any;
        };
        let Some(f) = fields.iter().find(|f| &*f.name == field) else {
            self.report("D2506", format!("`{element}` has no field `{field}`."), At::Value(at));
            return Type::Any;
        };
        let want = Type::optional(f.ty.clone());
        let got = self.expr(value, None, cx);
        if got != Type::Any && !self.overlaps(&got, &want) {
            self.report(
                "D2502",
                format!("`{got}` never equals the field `{field}: {}`.", f.ty),
                At::Value(value),
            );
        }
        Type::optional(element.clone())
    }

    /// The node type N of a tree type (05 §9, §15.8).
    pub fn tree_node(&self, ty: &Type) -> Option<Type> {
        let fields = self.record_fields(ty)?;
        let children = fields.iter().find(|f| &*f.name == "children")?;
        let node = self.list_element(&children.ty.non_optional())?;
        let node_fields = self.record_fields(&node)?;
        let node_children = node_fields.iter().find(|f| &*f.name == "children")?;
        self.list_element(&node_children.ty.non_optional())?;
        Some(node)
    }

    // ---- Operators -------------------------------------------------------------

    /// Whether two types can hold a common value (05 §7.2 item 1).
    pub fn overlaps(&self, a: &Type, b: &Type) -> bool {
        if matches!(a, Type::Any) || matches!(b, Type::Any) {
            return true;
        }
        let (ma, mb) = (self.split(a), self.split(b));
        ma.iter().any(|x| mb.iter().any(|y| self.assignable(x, y) || self.assignable(y, x)))
    }

    /// The members of a type for overlap: optionals add `none`, symbol
    /// unions split per member.
    fn split(&self, ty: &Type) -> Vec<Type> {
        let mut out = Vec::new();
        if ty.is_optional() {
            out.push(Type::None);
        }
        for member in self.members(ty) {
            match member {
                Type::Symbols(list) => out.extend(list.iter().map(|s| Type::symbols([&**s]))),
                other => out.push(other),
            }
        }
        out
    }

    fn not_optional_operand(&mut self, ty: &Type, at: &Value) -> Type {
        if ty.is_optional() && *ty != Type::Any && *ty != Type::None {
            self.report(
                "D2301",
                "This operand can be `none`; give a default with `??` or test it first.",
                At::Value(at),
            );
            return ty.non_optional();
        }
        ty.clone()
    }

    fn unary(&mut self, at: &Value, op: UnaryOp, operand: &Value, cx: &Cx) -> Type {
        match op {
            UnaryOp::Minus => {
                let ty = self.expr(operand, None, cx);
                let ty = self.not_optional_operand(&ty, operand);
                match ty {
                    Type::Any => Type::Any,
                    t if is_numeric(&t) || t == Type::Flex => t,
                    t => {
                        self.report("D2501", format!("`-` does not apply to `{t}`."), At::Value(at));
                        Type::Any
                    }
                }
            }
            UnaryOp::Not => {
                self.logic_operand(operand, cx);
                Type::Boolean
            }
        }
    }

    /// An operand of `and`, `or` or `not` (05 §7.5).
    fn logic_operand(&mut self, operand: &Value, cx: &Cx) {
        let ty = self.expr(operand, None, cx);
        match ty {
            Type::Boolean | Type::Any | Type::Never => {}
            Type::Optional(ref inner) if **inner == Type::Boolean => {
                self.report(
                    "D2303",
                    "`boolean?` is not a test; handle `none` explicitly with a comparison or `??`.",
                    At::Value(operand),
                );
            }
            t if t.is_optional() => {
                self.report(
                    "D2304",
                    "A presence test cannot be an operand of `and`, `or` or `not`; write `!= none`.",
                    At::Value(operand),
                );
            }
            t => {
                self.report("D2303", format!("A test needs a `boolean`, found `{t}`."), At::Value(operand));
            }
        }
    }

    /// A test position (05 §8.4) of a document value; whether it has type
    /// `any` is recorded for the runtime, which then casts it to boolean
    /// (§12 item 2).
    pub fn test(&mut self, value: &Value, cx: &Cx) {
        let any = self.test_type(value, cx) == Type::Any;
        self.record_test(value, any);
    }

    /// Types a test position and checks what it accepts (05 §8.4 items
    /// 2–3); returns its type.
    pub fn test_type(&mut self, value: &Value, cx: &Cx) -> Type {
        let ty = self.expr(value, None, cx);
        if self.completion_probe
            && let Some(results) = self.partial_arithmetic_value_results(value, cx)
            && results.iter().all(|result| Self::test_type_error(result).is_some())
        {
            self.report(
                "D2303",
                "No completion of this arithmetic expression can be a test.",
                At::Value(value),
            );
        } else if let Some(message) = Self::test_type_error(&ty) {
            self.report("D2303", message, At::Value(value));
        }
        ty
    }

    fn test_type_error(ty: &Type) -> Option<String> {
        match ty {
            Type::Boolean | Type::Any | Type::Never => None,
            Type::Optional(inner) if **inner == Type::Boolean => {
                Some("`boolean?` is not a test; handle `none` explicitly with a comparison or `??`.".into())
            }
            Type::None => Some("`none` is not a test.".into()),
            t if t.is_optional() => None,
            t => Some(format!("A test needs a `boolean` or an optional value, found `{t}`.")),
        }
    }

    /// Possible results of a partial arithmetic expression, shared by
    /// probes for tests and equality as well as expected-value checks.
    fn partial_arithmetic_value_results(&mut self, value: &Value, cx: &Cx) -> Option<Vec<Type>> {
        let Node::Binary { operator, left, right } = value.as_node()? else { return None };
        if !matches!(operator, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div) {
            return None;
        }
        let before = self.out.len();
        let unresolved = self.unresolved;
        let incomplete = self.incomplete_call;
        let (a, a_unresolved) = self.operand(left, cx);
        let (b, b_unresolved) = self.operand(right, cx);
        let a = self.not_optional_operand(&a, left);
        let b = self.not_optional_operand(&b, right);
        self.out.truncate(before);
        self.unresolved = unresolved;
        self.incomplete_call = incomplete;
        if a_unresolved == b_unresolved {
            return None;
        }
        let known = if a_unresolved { b } else { a };
        (known != Type::Any).then(|| self.partial_arithmetic_results(*operator, &known, !a_unresolved))
    }

    /// The facts of a condition (05 §8.5 table).
    pub fn facts(&mut self, cond: &Value, cx: &Cx) -> Facts2 {
        self.quiet += 1;
        let facts = self.facts_inner(cond, cx, 0);
        self.quiet -= 1;
        facts
    }

    /// The narrowable path of an expression: every step reads a record,
    /// handle or source field, never a capability (05 §8.5 items 1, 5).
    fn narrowable(&mut self, value: &Value, cx: &Cx) -> Option<String> {
        let path = narrow_path(value)?;
        let mut at = value;
        while let Some(Node::Member { target, .. }) = at.as_node() {
            let ty = self.expr(target, None, cx);
            if self.is_thing(&ty) {
                return None;
            }
            at = target;
        }
        Some(path)
    }

    fn facts_inner(&mut self, cond: &Value, cx: &Cx, depth: u32) -> Facts2 {
        if depth > 64 {
            return Facts2::default();
        }
        let present = |p: String| vec![(p, Narrow::Present)];
        match cond.as_node() {
            Some(Node::Unary { operator: UnaryOp::Not, operand }) => {
                self.facts_inner(operand, cx, depth + 1).swap()
            }
            Some(Node::Binary { operator: BinaryOp::And, left, right }) => {
                let a = self.facts_inner(left, cx, depth + 1);
                let b = self.facts_inner(right, &cx.with_facts(&a.pos), depth + 1);
                Facts2 { pos: union(&a.pos, &b.pos), neg: intersect(&a.neg, &b.neg) }
            }
            Some(Node::Binary { operator: BinaryOp::Or, left, right }) => {
                let a = self.facts_inner(left, cx, depth + 1);
                let b = self.facts_inner(right, &cx.with_facts(&a.neg), depth + 1);
                Facts2 { pos: intersect(&a.pos, &b.pos), neg: union(&a.neg, &b.neg) }
            }
            Some(Node::Binary { operator: op @ (BinaryOp::Eq | BinaryOp::Ne), left, right }) => {
                let (path, other) = match (self.narrowable(left, cx), self.narrowable(right, cx)) {
                    (Some(p), _) if !is_none_literal(left) => (Some(p), right),
                    (_, Some(p)) => (Some(p), left),
                    _ => (None, right),
                };
                let Some(path) = path else { return Facts2::default() };
                if is_none_literal(other) {
                    return if *op == BinaryOp::Ne {
                        Facts2 { pos: present(path), neg: vec![] }
                    } else {
                        Facts2 { pos: vec![], neg: present(path) }
                    };
                }
                let other_ty = self.expr(other, None, cx);
                let optional = other_ty.is_optional();
                match op {
                    BinaryOp::Eq if !optional && other_ty != Type::Any => {
                        Facts2 { pos: present(path), neg: vec![] }
                    }
                    BinaryOp::Ne if !optional && other_ty != Type::Any => {
                        Facts2 { pos: vec![], neg: present(path) }
                    }
                    _ => Facts2::default(),
                }
            }
            Some(Node::Binary { operator: BinaryOp::In, left, right }) => {
                let Some(path) = self.narrowable(left, cx) else { return Facts2::default() };
                let ty = self.expr(right, None, cx);
                match self.list_element(&ty.non_optional()) {
                    Some(element) if !element.is_optional() => Facts2 { pos: present(path), neg: vec![] },
                    _ => Facts2::default(),
                }
            }
            _ => {
                // A presence test: an optional, non-boolean path.
                let Some(path) = self.narrowable(cond, cx) else { return Facts2::default() };
                let ty = self.expr(cond, None, cx);
                if ty.is_optional() && ty != Type::Any && ty.non_optional() != Type::Boolean {
                    Facts2 { pos: present(path), neg: vec![] }
                } else {
                    Facts2::default()
                }
            }
        }
    }

    fn binary(
        &mut self,
        at: &Value,
        op: BinaryOp,
        left: &Value,
        right: &Value,
        expected: Option<&Type>,
        cx: &Cx,
    ) -> (Type, bool) {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.logic_operand(left, cx);
                let facts = self.facts(left, cx);
                let inner =
                    if op == BinaryOp::And { cx.with_facts(&facts.pos) } else { cx.with_facts(&facts.neg) };
                self.logic_operand(right, &inner);
                (Type::Boolean, false)
            }
            BinaryOp::Coalesce => self.coalesce(at, left, right, expected, cx),
            BinaryOp::Eq | BinaryOp::Ne => {
                self.equality(op, left, right, cx);
                (Type::Boolean, false)
            }
            BinaryOp::In | BinaryOp::NotIn => {
                self.membership(at, left, right, cx);
                (Type::Boolean, false)
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let (a, a_unresolved) = self.operand(left, cx);
                let (b, b_unresolved) = self.operand(right, cx);
                let a = self.not_optional_operand(&a, left);
                let b = self.not_optional_operand(&b, right);
                if a == Type::Any || b == Type::Any {
                    if a == Type::Any && b == Type::Any && !a_unresolved && !b_unresolved {
                        self.report(
                            "D2507",
                            "Both operands are `any`; give one a default with `?? value`.",
                            At::Value(at),
                        );
                    }
                    return (Type::Boolean, false);
                }
                let ordered = |t: &Type| is_numeric(t) || matches!(t, Type::Time | Type::Text);
                let same = a == b
                    || matches!(
                        (&a, &b),
                        (Type::Number, Type::Length | Type::Angle)
                            | (Type::Length | Type::Angle, Type::Number)
                    );
                if !(ordered(&a) && ordered(&b) && same) {
                    self.report(
                        "D2501",
                        format!("`{}` does not compare `{a}` with `{b}`.", op.text()),
                        At::Value(at),
                    );
                }
                (Type::Boolean, false)
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                (self.arithmetic(at, op, left, right, expected, cx), false)
            }
        }
    }

    fn arithmetic(
        &mut self,
        at: &Value,
        op: BinaryOp,
        left: &Value,
        right: &Value,
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        let unresolved_before = self.unresolved;
        let (a, a_unresolved) = self.operand(left, cx);
        let (b, b_unresolved) = self.operand(right, cx);
        let a = self.not_optional_operand(&a, left);
        let b = self.not_optional_operand(&b, right);
        if a == Type::Any && b == Type::Any {
            if expected.is_none() && !a_unresolved && !b_unresolved {
                self.report(
                    "D2507",
                    "Both operands are `any`; give one a default with `?? value`.",
                    At::Value(at),
                );
            }
            return expected.cloned().unwrap_or(Type::Any);
        }
        // An operand that may stand for an unresolved node decides the
        // result with its own type (10 §2.5 item 4); the other one is still
        // an error where no type takes it.
        if a_unresolved || b_unresolved {
            let other = if a_unresolved { &b } else { &a };
            if *other != Type::Any && !self.takes_part(op, other) {
                self.report("D2501", format!("`{}` does not apply to `{other}`.", op.text()), At::Value(at));
            } else if self.completion_probe
                && *other != Type::Any
                && !(a_unresolved && b_unresolved)
                && let Some(expected) = expected
                && !self.partial_arithmetic_fits(op, other, !a_unresolved, expected)
            {
                self.report(
                    "D2501",
                    format!("`{}` cannot produce `{expected}` with `{other}`.", op.text()),
                    At::Value(at),
                );
            }
            if self.completion_results.is_some()
                && *other != Type::Any
                && !(a_unresolved && b_unresolved)
                && self.takes_part(op, other)
                && let Some(node) = at.as_node()
            {
                let possible = self.partial_arithmetic_results(op, other, !a_unresolved);
                let address = crate::syntax::span_addr(node);
                let Some(replay) = self.completion_results.as_mut() else { return Type::Any };
                if let Some((_, chosen)) = replay.chosen.get(&address) {
                    let chosen = chosen.clone();
                    if !possible.contains(&chosen) {
                        self.report("D2501", "The partial arithmetic result is incompatible.", At::Value(at));
                    }
                    // The selected result has a concrete private type. Its
                    // operand holes remain diagnostics, but must not erase
                    // that type when the surrounding operation reads it.
                    self.unresolved = unresolved_before;
                    return chosen;
                }
                if replay.pending.is_none() {
                    replay.pending = Some((address, at.clone(), possible));
                }
            }
            return Type::Any;
        }
        if a == Type::Any {
            return self.any_operand(op, &b);
        }
        if b == Type::Any {
            return self.any_operand(op, &a);
        }
        let result = self.arithmetic_result(op, &a, &b);
        match result {
            Some(t) => t,
            None => {
                let hint = if a == Type::Text || b == Type::Text {
                    "; join text with interpolation: \"…{$x}…\""
                } else {
                    ""
                };
                self.report(
                    "D2501",
                    format!("`{}` does not apply to `{a}` and `{b}`{hint}.", op.text()),
                    At::Value(at),
                );
                Type::Any
            }
        }
    }

    /// The concrete arithmetic relation is shared by source checking and
    /// completion probes; no editor-specific operator table is needed.
    fn arithmetic_result(&self, op: BinaryOp, a: &Type, b: &Type) -> Option<Type> {
        let widened = |x: &Type, y: &Type| -> Option<Type> {
            match (x, y) {
                _ if x == y => Some(x.clone()),
                (Type::Number, t) | (t, Type::Number) if matches!(t, Type::Length | Type::Angle) => {
                    Some(t.clone())
                }
                _ => None,
            }
        };
        match op {
            BinaryOp::Add | BinaryOp::Sub => match (a, b) {
                (Type::Time, Type::Duration) => Some(Type::Time),
                (Type::Duration, Type::Time) if op == BinaryOp::Add => Some(Type::Time),
                (Type::Time, Type::Time) if op == BinaryOp::Sub => Some(Type::Duration),
                (Type::Flex, Type::Flex) => Some(Type::Flex),
                (x, y) if is_numeric(x) && is_numeric(y) => widened(x, y),
                _ if op == BinaryOp::Add => match (self.list_element(a), self.list_element(b)) {
                    (Some(x), Some(y)) => self.join(&x, &y).map(Type::list),
                    _ => None,
                },
                _ => None,
            },
            BinaryOp::Mul => match (a, b) {
                (Type::Number, t) | (t, Type::Number) if is_numeric(t) || *t == Type::Flex => Some(t.clone()),
                _ => None,
            },
            _ => match (a, b) {
                (t, Type::Number) if is_numeric(t) => Some(t.clone()),
                (x, y) if is_numeric(x) && x == y => Some(Type::Number),
                _ => None,
            },
        }
    }

    fn partial_arithmetic_fits(&self, op: BinaryOp, known: &Type, known_left: bool, expected: &Type) -> bool {
        self.partial_arithmetic_results(op, known, known_left)
            .iter()
            .any(|result| self.assignable(result, expected))
    }

    fn partial_arithmetic_results(&self, op: BinaryOp, known: &Type, known_left: bool) -> Vec<Type> {
        let mut results = Vec::new();
        for result in super::types::NUMERIC_TYPES
            .into_iter()
            .chain([Type::Time, Type::Flex, Type::list(Type::Any), Type::Any])
            .filter_map(|other| {
                if other == Type::Any {
                    Some(self.any_operand(op, known))
                } else if known_left {
                    self.arithmetic_result(op, known, &other)
                } else {
                    self.arithmetic_result(op, &other, known)
                }
            })
        {
            if !results.contains(&result) {
                results.push(result);
            }
        }
        results
    }

    /// Whether some operand type makes `op` apply to an operand of `ty`.
    fn takes_part(&self, op: BinaryOp, ty: &Type) -> bool {
        match op {
            BinaryOp::Add => {
                is_numeric(ty) || matches!(ty, Type::Time | Type::Flex) || self.list_element(ty).is_some()
            }
            BinaryOp::Sub => is_numeric(ty) || matches!(ty, Type::Time | Type::Flex),
            BinaryOp::Mul => is_numeric(ty) || *ty == Type::Flex,
            _ => is_numeric(ty),
        }
    }

    /// The result of an operator with one `any` operand: the other decides.
    fn any_operand(&self, op: BinaryOp, other: &Type) -> Type {
        match op {
            BinaryOp::Div if is_numeric(other) => Type::Any,
            _ if is_numeric(other) || *other == Type::Time || *other == Type::Flex => other.clone(),
            _ => Type::Any,
        }
    }

    fn equality(&mut self, op: BinaryOp, left: &Value, right: &Value, cx: &Cx) {
        let (first, second) = if matches!(left, Value::Symbol(_)) && !matches!(right, Value::Symbol(_)) {
            (right, left)
        } else {
            (left, right)
        };
        let a = self.expr(first, None, cx);
        if let Value::Symbol(name) = second {
            if a != Type::Any
                && let Some(members) = self.symbol_members(&a)
                && !self.members(&a).iter().any(|m| matches!(m, Type::Path))
            {
                if members.is_empty() {
                    self.report(
                        "D2502",
                        format!("`{a}` is never the symbol `{name}`; this is always {}.", always(op)),
                        At::Value(second),
                    );
                } else if !members.iter().any(|m| **m == **name) {
                    self.report(
                        "D2502",
                        format!("`{name}` is not a member of `{a}`; this is always {}.", always(op)),
                        At::Value(second),
                    );
                }
                return;
            }
            if a != Type::Any && self.members(&a).iter().any(|m| matches!(m, Type::Path)) {
                self.path_value(second, name);
            }
            return;
        }
        let b = self.expr(second, None, cx);
        if is_none_literal(second) || is_none_literal(first) {
            let other = if is_none_literal(second) { &a } else { &b };
            if !other.is_optional() && *other != Type::None {
                self.report(
                    "D2308",
                    format!("`{other}` is never `none`, so this test is always {}.", always(op)),
                    At::Value(if is_none_literal(second) { first } else { second }),
                );
            }
            return;
        }
        if self.completion_probe {
            let first = self.partial_arithmetic_value_results(first, cx);
            let second = self.partial_arithmetic_value_results(second, cx);
            if first.is_some() || second.is_some() {
                let first = first.unwrap_or_else(|| vec![a.clone()]);
                let second = second.unwrap_or_else(|| vec![b.clone()]);
                if !first.iter().any(|a| second.iter().any(|b| self.overlaps(a, b))) {
                    self.report(
                        "D2502",
                        "No completion of these arithmetic expressions can hold the same value.",
                        At::Value(right),
                    );
                    return;
                }
            }
        }
        if !self.overlaps(&a, &b) {
            let hint = if (a.non_optional() == Type::Text
                && matches!(b.non_optional(), Type::Symbols(_) | Type::Symbol))
                || (b.non_optional() == Type::Text
                    && matches!(a.non_optional(), Type::Symbols(_) | Type::Symbol))
            {
                "; compare text with text, like `\"{$s}\" == t`"
            } else {
                ""
            };
            self.report(
                "D2502",
                format!("`{a}` and `{b}` never hold the same value; this is always {}{hint}.", always(op)),
                At::Value(second),
            );
        }
    }

    fn membership(&mut self, at: &Value, left: &Value, right: &Value, cx: &Cx) {
        let a = self.expr(left, None, cx);
        // A list literal on the right is checked against the left's type.
        if let Some(items) = list_items(right) {
            for item in items {
                if let Value::Symbol(name) = item
                    && a != Type::Any
                {
                    if let Some(members) = self.symbol_members(&a)
                        && !self.members(&a).iter().any(|m| matches!(m, Type::Path))
                        && !members.iter().any(|m| m == name)
                    {
                        self.report("D2502", format!("`{name}` is not a member of `{a}`."), At::Value(item));
                    } else if self.members(&a).iter().any(|m| matches!(m, Type::Path)) {
                        self.path_value(item, name);
                    }
                    continue;
                }
                let ty = self.expr(item, None, cx);
                if a != Type::Any && !self.overlaps(&a, &ty) {
                    self.report("D2502", format!("`{ty}` never equals a `{a}`."), At::Value(item));
                }
            }
            return;
        }
        let b = self.expr(right, None, cx);
        if b == Type::Any {
            return;
        }
        if b.is_optional() {
            self.report(
                "D2301",
                "The right side of `in` cannot be `none`; give a default with `??`.",
                At::Value(right),
            );
        }
        match self.expand(&b.non_optional()) {
            Type::List(element) => {
                if a != Type::Any && !self.overlaps(&a, &element) {
                    self.report("D2502", format!("A `{a}` is never in a `{b}`."), At::Value(left));
                }
            }
            Type::Map(_) => {
                if a != Type::Any && !self.assignable(&a, &Type::optional(Type::Text)) {
                    self.report("D2502", format!("A map's keys are text, not `{a}`."), At::Value(left));
                }
            }
            Type::Text => {
                self.report("D2501", "`in` does not search text; use `contains(t, part)`.", At::Value(at));
            }
            other => {
                self.report("D2501", format!("`in` needs a list or a map, found `{other}`."), At::Value(at));
            }
        }
    }

    fn coalesce(
        &mut self,
        at: &Value,
        left: &Value,
        right: &Value,
        expected: Option<&Type>,
        cx: &Cx,
    ) -> (Type, bool) {
        let (a, a_unresolved) = self.operand(left, cx);
        if a == Type::Any {
            let b = self.expr(right, expected, cx);
            // 05 §12 item 3: the result has `b`'s type, so a present `a` is
            // cast to it.
            let cast = (b != Type::Any).then(|| b.clone());
            self.record_coalesce(at, cast);
            // An `a` that may stand for an unresolved node has a type of its
            // own, which the result takes (10 §2.5 item 4).
            if a_unresolved {
                return (Type::Any, true);
            }
            return (if b == Type::Any { expected.cloned().unwrap_or(Type::Any) } else { b }, true);
        }
        if !a.is_optional() {
            self.report(
                "D2308",
                format!("`{a}` is never `none`, so `??` never uses its right side."),
                At::Value(left),
            );
            self.expr(right, None, cx);
            return (a, false);
        }
        let inner = a.non_optional();
        let want = match expected {
            Some(e) if inner == Type::Never => e.clone(),
            _ => inner.clone(),
        };
        let b = self.expr(right, Some(&want), cx);
        if b == Type::Any {
            return (inner, false);
        }
        let joined = self.join(&inner, &b).unwrap_or(Type::Any);
        (joined, false)
    }

    fn cond(
        &mut self,
        at: &Value,
        test: &Value,
        then: &Value,
        otherwise: &Value,
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        self.test(test, cx);
        let facts = self.facts(test, cx);
        let a = self.expr(then, expected, &cx.with_facts(&facts.pos));
        let b = self.expr(otherwise, expected, &cx.with_facts(&facts.neg));
        if let Some(e) = expected {
            let _ = (a, b);
            return e.clone();
        }
        match self.join(&a, &b) {
            Some(t) => t,
            None => {
                self.report(
                    "D2403",
                    format!("The branches `{a}` and `{b}` have no common type; write the type."),
                    At::Value(at),
                );
                Type::Any
            }
        }
    }

    // ---- Interpolation -----------------------------------------------------------

    fn interpolation(&mut self, parts: &[Value], cx: &Cx) -> Type {
        for part in parts {
            if matches!(part, Value::Text(_)) {
                continue;
            }
            let ty = self.expr(part, None, cx);
            let ok = self.members(&ty.non_optional()).iter().all(|m| {
                let member = self.expand(m);
                INTERPOLATION_TYPES.contains(&member)
                    || matches!(member, Type::Symbols(_) | Type::Any | Type::Never)
            });
            if !ok && ty != Type::None {
                let hint = match ty.non_optional() {
                    Type::Boolean => "; choose the words with `? :`",
                    Type::Time => "; format it with `format-time`",
                    Type::Length | Type::Duration | Type::Angle => "; format it with `format-number`",
                    _ => "",
                };
                self.report(
                    "D2504",
                    format!("A `{ty}` value cannot be interpolated{hint}."),
                    At::Value(part),
                );
            }
        }
        Type::Text
    }

    // ---- match -----------------------------------------------------------------

    /// An expression `match` (05 §10).
    fn match_expr(
        &mut self,
        at: &Value,
        subject: &MatchSubject,
        arms: &[MatchArm],
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        let mut joined = Type::Never;
        let arm_cxs = self.match_arms(at, subject, arms, cx, false);
        for (arm, arm_cx) in arms.iter().zip(arm_cxs.iter()) {
            let ty = self.expr(&arm.value, expected, arm_cx);
            if expected.is_none() {
                match self.join(&joined, &ty) {
                    Some(j) => joined = j,
                    None => {
                        self.report(
                            "D2403",
                            format!("The arms `{joined}` and `{ty}` have no common type; write the type."),
                            At::Value(&arm.value),
                        );
                        joined = Type::Any;
                    }
                }
            }
        }
        match expected {
            Some(e) => e.clone(),
            None => joined,
        }
    }

    /// Checks a `match`'s subject and patterns, reports exhaustiveness and
    /// unreachable arms, and returns each arm's context (with its facts).
    pub fn match_arms(
        &mut self,
        at: &Value,
        subject: &MatchSubject,
        arms: &[MatchArm],
        cx: &Cx,
        action: bool,
    ) -> Vec<Cx> {
        match subject {
            MatchSubject::Guard => {
                let mut out = Vec::new();
                let mut negs: Vec<(String, Narrow)> = Vec::new();
                let mut seen_wild = false;
                for (i, arm) in arms.iter().enumerate() {
                    let is_wild = matches!(arm.pattern.as_node(), Some(Node::Wild));
                    if seen_wild {
                        self.report(
                            "D2306",
                            "This arm comes after `_` and is never reached.",
                            At::Value(&arm.pattern),
                        );
                    }
                    if is_wild {
                        seen_wild = true;
                        out.push(cx.with_facts(&negs));
                        continue;
                    }
                    let arm_cx = cx.with_facts(&negs);
                    self.test(&arm.pattern, &arm_cx);
                    let facts = self.facts(&arm.pattern, &arm_cx);
                    out.push(arm_cx.with_facts(&facts.pos));
                    negs = union(&negs, &facts.neg);
                    let _ = i;
                }
                let last_wild = arms.last().is_some_and(|a| matches!(a.pattern.as_node(), Some(Node::Wild)));
                if !last_wild {
                    self.report("D2302", "A guard `match` ends with a `_` arm.", At::Value(at));
                }
                out
            }
            MatchSubject::Subject(s) => {
                let (ty, unresolved) = self.operand(s, cx);
                let path = self.narrowable(s, cx);
                let space = self.pattern_space(&ty);
                let mut covered: Vec<Type> = Vec::new();
                let mut wild = false;
                let mut none_seen = false;
                let mut out = Vec::new();
                for arm in arms {
                    let alts = alternatives(&arm.pattern);
                    let mut arm_covers = Vec::new();
                    let mut arm_wild = false;
                    let mut narrow_to: Option<Type> = None;
                    let mut matches_none = false;
                    for alt in &alts {
                        match self.pattern(alt, &ty) {
                            Pat::Wild => arm_wild = true,
                            Pat::Covers(list) => {
                                if list.contains(&Type::None) {
                                    matches_none = true;
                                }
                                arm_covers.extend(list);
                            }
                            Pat::Test(t) => {
                                narrow_to = Some(t.clone());
                                arm_covers.extend(space.iter().filter(|m| self.assignable(m, &t)).cloned());
                            }
                            Pat::Value => {}
                        }
                    }
                    let left = space.is_empty() || !space.iter().all(|m| covered.contains(m));
                    let reachable = !wild
                        && left
                        && (arm_wild
                            || space.is_empty()
                            || arm_covers.iter().any(|c| !covered.contains(c))
                            || arm_covers.is_empty());
                    if !reachable {
                        self.report("D2306", "No value reaches this arm.", At::Value(&arm.pattern));
                    }
                    // Facts for the arm (05 §8.5 item 3).
                    let mut facts = Vec::new();
                    if let Some(p) = &path {
                        if let Some(t) = narrow_to.filter(|_| alts.len() == 1) {
                            facts.push((p.clone(), Narrow::To(t)));
                        } else if (!matches_none && !arm_wild) || none_seen {
                            facts.push((p.clone(), Narrow::Present));
                        }
                    }
                    if matches_none && alts.len() == 1 {
                        none_seen = true;
                    }
                    out.push(cx.with_facts(&facts));
                    covered.extend(arm_covers);
                    wild |= arm_wild;
                }
                let exhaustive = wild || (!space.is_empty() && space.iter().all(|m| covered.contains(m)));
                if !exhaustive && !unresolved {
                    if action {
                        if !space.is_empty() {
                            self.report(
                                "D2305",
                                format!("This `match` on `{ty}` covers not every value and has no `_`."),
                                At::Value(at),
                            );
                        }
                    } else {
                        self.report(
                            "D2302",
                            format!(
                                "This `match` on `{ty}` covers not every value; add the missing arms or `_`."
                            ),
                            At::Value(at),
                        );
                    }
                }
                out
            }
            MatchSubject::Tuple(items) => {
                let (types, unresolved): (Vec<Type>, Vec<bool>) =
                    items.iter().map(|i| self.operand(i, cx)).unzip();
                let mut wild = false;
                for arm in arms {
                    for alt in alternatives(&arm.pattern) {
                        match alt.as_node() {
                            Some(Node::Wild) => wild = true,
                            Some(Node::Tuple { items: pats }) => {
                                if pats.len() != types.len() {
                                    self.report(
                                        "D2307",
                                        format!(
                                            "This pattern has {} parts; the subject has {}.",
                                            pats.len(),
                                            types.len()
                                        ),
                                        At::Value(alt),
                                    );
                                    continue;
                                }
                                for (p, t) in pats.iter().zip(types.iter()) {
                                    for sub in alternatives(p) {
                                        self.pattern(sub, t);
                                    }
                                }
                            }
                            _ => {
                                self.report(
                                    "D2307",
                                    "A tuple subject takes tuple patterns `(a, b)` or `_`.",
                                    At::Value(alt),
                                );
                            }
                        }
                    }
                }
                if !wild && !unresolved.contains(&true) && !self.tuple_exhaustive(&types, arms) {
                    if action {
                        self.report(
                            "D2305",
                            "This tuple `match` covers not every value and has no `_`.",
                            At::Value(at),
                        );
                    } else {
                        self.report(
                            "D2302",
                            "This tuple `match` covers not every value; add `_`.",
                            At::Value(at),
                        );
                    }
                }
                arms.iter().map(|_| cx.clone()).collect()
            }
        }
    }

    fn tuple_exhaustive(&mut self, types: &[Type], arms: &[MatchArm]) -> bool {
        let spaces: Vec<Vec<Type>> = types.iter().map(|t| self.pattern_space(t)).collect();
        if spaces.iter().any(Vec::is_empty) {
            return false;
        }
        let total: usize = spaces.iter().map(Vec::len).product();
        if total > 256 {
            return false;
        }
        let mut rows: Vec<Vec<Vec<Type>>> = Vec::new();
        self.quiet += 1;
        for arm in arms {
            for alt in alternatives(&arm.pattern) {
                if let Some(Node::Tuple { items }) = alt.as_node() {
                    let mut row = Vec::new();
                    for (p, (t, space)) in items.iter().zip(types.iter().zip(spaces.iter())) {
                        let mut cover = Vec::new();
                        for sub in alternatives(p) {
                            match self.pattern(sub, t) {
                                Pat::Wild => cover.extend(space.iter().cloned()),
                                Pat::Covers(list) => cover.extend(list),
                                Pat::Test(test) => {
                                    cover.extend(space.iter().filter(|m| self.assignable(m, &test)).cloned())
                                }
                                Pat::Value => {}
                            }
                        }
                        row.push(cover);
                    }
                    rows.push(row);
                }
            }
        }
        self.quiet -= 1;
        // Every combination of the finite spaces must meet a row.
        let mut index = vec![0usize; spaces.len()];
        loop {
            let combo: Vec<&Type> = index.iter().zip(spaces.iter()).filter_map(|(i, s)| s.get(*i)).collect();
            if !rows.iter().any(|row| row.iter().zip(combo.iter()).all(|(cover, t)| cover.contains(t))) {
                return false;
            }
            let mut k = 0;
            loop {
                let Some(slot) = index.get_mut(k) else { return true };
                *slot += 1;
                if *slot < spaces.get(k).map_or(0, Vec::len) {
                    break;
                }
                *slot = 0;
                k += 1;
            }
        }
    }

    /// The members a finite subject splits into, or `[]` for an infinite one
    /// (05 §10 item 5).
    pub fn pattern_space(&self, ty: &Type) -> Vec<Type> {
        let mut out = Vec::new();
        let optional = self.expand(ty).is_optional();
        if optional && *ty != Type::Any {
            out.push(Type::None);
        }
        for member in self.members(ty) {
            match self.expand(&member) {
                Type::Symbols(list) => out.extend(list.iter().map(|s| Type::symbols([&**s]))),
                Type::Boolean => {
                    out.push(Type::symbols(["true"]));
                    out.push(Type::symbols(["false"]));
                }
                Type::Any | Type::Symbol | Type::Text | Type::Number | Type::Length | Type::Angle => {
                    return Vec::new();
                }
                _ => {
                    // Kind-disjoint members are covered by type tests.
                    if self.members(ty).len() > 1 || optional {
                        out.push(member);
                    } else {
                        return Vec::new();
                    }
                }
            }
        }
        out
    }

    /// Checks one pattern against the subject type (05 §10 item 3).
    fn pattern(&mut self, pattern: &Value, subject: &Type) -> Pat {
        match pattern {
            Value::Symbol(name) => {
                if *subject == Type::Any {
                    return Pat::Covers(vec![Type::symbols([&**name])]);
                }
                match self.symbol_members(subject) {
                    None => Pat::Covers(vec![Type::symbols([&**name])]),
                    Some(members) if members.iter().any(|m| m == name) => {
                        Pat::Covers(vec![Type::symbols([&**name])])
                    }
                    Some(_) if self.members(subject).contains(&Type::Path) => {
                        self.path_value(pattern, name);
                        Pat::Value
                    }
                    Some(_) => {
                        self.report(
                            "D2307",
                            format!("`{name}` is not a member of `{subject}`."),
                            At::Value(pattern),
                        );
                        Pat::Value
                    }
                }
            }
            Value::Boolean(b) => {
                if !self.overlaps(&Type::Boolean, subject) {
                    self.report("D2307", format!("`{b}` never matches a `{subject}`."), At::Value(pattern));
                }
                Pat::Covers(vec![Type::symbols([if *b { "true" } else { "false" }])])
            }
            Value::None => {
                if !self.expand(subject).is_optional() {
                    self.report("D2307", format!("A `{subject}` is never `none`."), At::Value(pattern));
                }
                Pat::Covers(vec![Type::None])
            }
            Value::Path(p) => {
                self.path_value(pattern, p);
                Pat::Value
            }
            Value::Expr(node) => match &**node {
                Node::Wild => Pat::Wild,
                Node::Hole => {
                    self.report("D6203", "Fill the hole `?`.", At::Value(pattern));
                    Pat::Wild
                }
                Node::TypeTest { ty } => {
                    let t = self.written_type(ty, super::types::Place::Pattern);
                    let t = generic_any(&t);
                    if !self.overlaps(&t, subject) {
                        self.report("D2307", format!("A `{subject}` is never a `{t}`."), At::Value(pattern));
                    }
                    Pat::Test(t)
                }
                Node::Qualified { .. } => Pat::Value,
                _ => {
                    let empty = Cx::new(None, EventTy::Missing);
                    let t = self.expr(pattern, None, &empty);
                    if !self.overlaps(&t, subject) {
                        self.report(
                            "D2307",
                            format!("A `{subject}` is never this `{t}`."),
                            At::Value(pattern),
                        );
                    }
                    Pat::Value
                }
            },
            literal => {
                let empty = Cx::new(None, EventTy::Missing);
                let t = self.expr(literal, None, &empty);
                if !self.overlaps(&t, subject) {
                    self.report("D2307", format!("A `{subject}` is never this `{t}`."), At::Value(pattern));
                }
                Pat::Value
            }
        }
    }
}

/// What one pattern alternative covers.
enum Pat {
    Wild,
    /// Members of the pattern space.
    Covers(Vec<Type>),
    /// A type test.
    Test(Type),
    /// A literal of an infinite type.
    Value,
}

fn always(op: BinaryOp) -> &'static str {
    if op == BinaryOp::Ne { "true" } else { "false" }
}

/// A generic type test (`list`) matches every element type (05 §10 item 2).
fn generic_any(ty: &Type) -> Type {
    match ty {
        Type::List(_) => Type::list(Type::Any),
        Type::Map(_) => Type::map(Type::Any),
        other => other.clone(),
    }
}

fn alternatives(pattern: &Value) -> Vec<&Value> {
    match pattern.as_node() {
        Some(Node::Alt { options }) => options.iter().collect(),
        _ => vec![pattern],
    }
}

/// The items of a list literal.
pub(crate) fn list_items(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List(items) => Some(items),
        Value::Expr(node) => match &**node {
            Node::List { items } => Some(items),
            _ => None,
        },
        _ => None,
    }
}

/// The entries of a record or map literal.
pub(crate) fn record_entries(value: &Value) -> Option<&[(Rc<str>, Value)]> {
    match value {
        Value::Record(record) => Some(record.entries()),
        Value::Expr(node) => match &**node {
            Node::Record { entries } => Some(entries),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a record key is a NAME (01 §4.1).
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    let Some(first) = chars.next() else { return false };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    let mut prev_dash = false;
    for c in chars {
        if c == '-' {
            if prev_dash {
                return false;
            }
            prev_dash = true;
        } else if c.is_ascii_alphanumeric() || c == '_' {
            prev_dash = false;
        } else {
            return false;
        }
    }
    !prev_dash
}

/// A map from names to the facts of a list's items, for invalidation.
pub(crate) fn drop_facts(facts: &super::Facts, written: &str) -> super::Facts {
    let kept: BTreeMap<String, Narrow> = facts
        .iter()
        .filter(|(path, _)| {
            let extends = path.as_str() == written
                || path
                    .strip_prefix(written)
                    .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['));
            !extends
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Rc::new(kept)
}
