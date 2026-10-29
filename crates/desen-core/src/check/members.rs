//! Property lines (spec 03, 04 §1, 06 §3, schema/00): the value of each
//! key form, declaration entries, `structure.each`, static leaves, spread
//! maps, handler values and D2108 formats. `check_value` uses the same
//! checks with no site.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::keys::{EventRef, KeyForm, classify, is_literal_constant};
use super::model::DeclKind;
use super::names::scalar_literal_type;
use super::sig;
use super::types::Place;
use super::{At, Checker, Cx, EventTy, Site, Slot};
use crate::schema::{self, Bind, Class, SchemaEntry};
use crate::syntax::document::{FileKind, Member};
use crate::syntax::node::{DeclEntry, Node};
use crate::types::{Type, TypeName};
use crate::value::Value;

/// Engine events whose handlers see a payload (schema payload column).
pub(crate) fn payload_of(entry: &SchemaEntry) -> EventTy {
    match entry.payload.and_then(|p| sig::payload(entry.path, p)) {
        Some(fields) => EventTy::Fields(fields.into()),
        None => EventTy::Missing,
    }
}

/// Whether a value is a constant (05 §5.9): literals, names, `var()`,
/// constant lists and records, and calls of constants.
pub(crate) fn is_constant(value: &Value, calls: bool) -> bool {
    match value {
        Value::List(items) => items.iter().all(|i| is_constant(i, calls)),
        Value::Record(record) => record.iter().all(|(_, v)| is_constant(v, calls)),
        Value::Thing(_) => false,
        Value::Expr(node) => match &**node {
            Node::Qualified { .. } | Node::Variable { .. } => true,
            Node::VariablePart { variable, path } => {
                matches!(variable.as_node(), Some(Node::Variable { .. }))
                    && crate::syntax::node::variable_path(path)
            }
            Node::List { items } => items.iter().all(|i| is_constant(i, calls)),
            Node::Record { entries } => entries.iter().all(|(_, v)| is_constant(v, calls)),
            Node::Call { function, args } => {
                calls
                    && !matches!(&**function, "now" | "uid")
                    && schema::function(function).is_some_and(|f| !f.env)
                    && args.iter().all(|a| is_constant(a, calls) && !has_variable(a))
            }
            _ => false,
        },
        _ => true,
    }
}

pub(crate) fn has_variable(value: &Value) -> bool {
    match value {
        Value::Expr(node) => match &**node {
            Node::Variable { .. } | Node::VariablePart { .. } => true,
            Node::List { items } => items.iter().any(has_variable),
            Node::Record { entries } => entries.iter().any(|(_, v)| has_variable(v)),
            Node::Call { args, .. } => args.iter().any(has_variable),
            _ => false,
        },
        Value::List(items) => items.iter().any(has_variable),
        Value::Record(record) => record.iter().any(|(_, v)| has_variable(v)),
        _ => false,
    }
}

/// The value type a plain key takes (05 §5.1): a leaf's type, a group's
/// shorthand or composite type, a mode group's union.
pub(crate) fn plain_type(entry: &SchemaEntry) -> Option<Type> {
    match entry.class {
        Class::Leaf | Class::ModeGroup => entry.ty.and_then(sig::plain_type),
        Class::Alias => entry.shorthand.and_then(sig::plain_type),
        Class::Group => {
            if let Some(shorthand) = entry.shorthand {
                return sig::plain_type(shorthand);
            }
            // A composite type: an optional field per child (schema/00 §7.3).
            let fields: Vec<(Rc<str>, Type)> = entry
                .composite
                .iter()
                .map(|child| {
                    let path = format!("{}.{child}", entry.path);
                    let ty = schema::entry(&path).and_then(plain_type).unwrap_or(Type::Any);
                    (Rc::from(*child), Type::optional(ty))
                })
                .collect();
            Some(Type::record(fields))
        }
        _ => None,
    }
}

/// Whether a line's value is a declaration value (01 §7.4): declaration
/// entries, event declarations or a `structure.each` repeat.
pub(crate) fn is_declaration_value(value: &Value) -> bool {
    matches!(
        value.as_node(),
        Some(Node::Declarations { .. } | Node::EventDeclarations { .. } | Node::Repeat { .. })
    )
}

/// The leaves a line or spread key of `entry` sets (schema/00 §7.4).
fn leaves_of(entry: &'static SchemaEntry) -> &'static [&'static str] {
    if entry.covers.is_empty() { std::slice::from_ref(&entry.path) } else { entry.covers }
}

fn is_record_literal(value: &Value) -> bool {
    matches!(value, Value::Record(_)) || matches!(value.as_node(), Some(Node::Record { .. }))
}

fn record_keys(value: &Value) -> Vec<Rc<str>> {
    match value {
        Value::Record(record) => record.iter().map(|(k, _)| k.clone()).collect(),
        Value::Expr(node) => match &**node {
            Node::Record { entries } => entries.iter().map(|(k, _)| k.clone()).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

impl Checker<'_> {
    pub(crate) fn property_type(&mut self, entry: &SchemaEntry, site: Option<Site>) -> Option<Type> {
        if entry.path == "structure.example"
            && let Some(fields) = self.example_fields(site)
        {
            return Type::union([
                Type::record(fields),
                Type::list(Type::Named(crate::types::TypeName::engine("Example"))),
            ])
            .ok();
        }
        let screen_root = site
            .and_then(|site| self.model?.tree(site.tree).map(|tree| (site, tree)))
            .is_some_and(|(site, tree)| tree.kind == FileKind::Screen && site.thing == tree.root());
        if screen_root && let Some(ty) = super::screen_size_type(entry.path) {
            return Some(ty);
        }
        plain_type(entry)
    }

    /// Checks one property line; returns its form when the key is valid.
    pub fn property(&mut self, key: &str, member: &Member, site: Option<Site>) -> Option<KeyForm> {
        let form = match classify(key) {
            Ok(form) => form,
            Err(e) => {
                self.report(e.code, e.message, At::Key(member));
                return None;
            }
        };
        self.record_key_bindings(site, key, &form);
        let value = &member.value;
        if self.whole_none(value, "line") {
            return Some(form);
        }
        match &form {
            KeyForm::Plain(entry) => self.plain(entry, member, site),
            KeyForm::Event { entry, args } => {
                self.filters(entry, args, member);
                let cx = Cx::new(site, if self.loose { EventTy::Any } else { payload_of(entry) });
                let slot = Slot { stop: entry.bubbles, prevent: !entry.builtins.is_empty(), deferred: false };
                self.action_value(value, slot, &cx);
            }
            KeyForm::On(name) => {
                let event = self.custom_payload(site, name, member);
                let cx = Cx::new(site, event);
                self.action_value(value, Slot { stop: true, prevent: false, deferred: false }, &cx);
            }
            KeyForm::Capture(target) => {
                let (event, slot) = match target {
                    EventRef::Custom(name) => (
                        self.custom_payload(site, name, member),
                        Slot { stop: true, prevent: false, deferred: false },
                    ),
                    EventRef::Ontology { entry, args } => {
                        self.filters(entry, args, member);
                        if !entry.bubbles {
                            self.report(
                                "D3703",
                                format!("`{}` does not bubble, so it has no capture phase.", entry.path),
                                At::Key(member),
                            );
                        }
                        let event = if self.loose { EventTy::Any } else { payload_of(entry) };
                        (event, Slot { stop: true, prevent: !entry.builtins.is_empty(), deferred: false })
                    }
                };
                self.action_value(value, slot, &Cx::new(site, event));
            }
            KeyForm::Listen { thing, event } => {
                let listened = self.listened(site, thing, member);
                let (event_ty, slot) = match event {
                    EventRef::Custom(name) => {
                        let ty = match (listened, self.loose) {
                            (Some(t), false) => self.custom_payload(Some(t), name, member),
                            _ => EventTy::Any,
                        };
                        (ty, Slot { stop: true, prevent: false, deferred: false })
                    }
                    EventRef::Ontology { entry, args } => {
                        self.filters(entry, args, member);
                        let ty = if self.loose { EventTy::Any } else { payload_of(entry) };
                        (
                            ty,
                            Slot {
                                stop: entry.bubbles,
                                prevent: !entry.builtins.is_empty(),
                                deferred: false,
                            },
                        )
                    }
                };
                self.action_value(value, slot, &Cx::new(site, event_ty));
            }
            KeyForm::When { condition, changes } => {
                // The condition is parsed from the key; the program runs
                // this parse of it, so its nodes' facts are found.
                if let Some(site) = site {
                    self.record_condition(site, key, condition);
                }
                let key_cx = Cx::new(site, EventTy::Missing).reactive(true);
                let event = if *changes {
                    let ty = self.expr(condition, None, &key_cx);
                    EventTy::Record(Type::record([
                        (Rc::from("value"), ty.clone()),
                        (Rc::from("previous"), ty),
                    ]))
                } else {
                    self.test(condition, &key_cx);
                    EventTy::Missing
                };
                let event = if self.loose && *changes { EventTy::Any } else { event };
                self.action_value(value, Slot::default(), &Cx::new(site, event));
            }
            KeyForm::Handle { entry, var } => {
                let event = self.handle_key(entry, var, site, member);
                self.action_value(value, Slot::default(), &Cx::new(site, event));
            }
        }
        Some(form)
    }

    /// D2112: `none` is never the whole value of a property or argument
    /// line (schema/00 §6.1 item 3). `line` names what to delete.
    pub fn whole_none(&mut self, value: &Value, line: &str) -> bool {
        if !value.is_none() {
            return false;
        }
        self.report(
            "D2112",
            format!("`none` is never the whole value of a line; delete the {line} to leave it unset."),
            At::Value(value),
        );
        true
    }

    /// The payload of a custom event a handler key selects.
    fn custom_payload(&mut self, site: Option<Site>, name: &str, member: &Member) -> EventTy {
        let Some(site) = site.filter(|_| !self.loose) else { return EventTy::Any };
        match self.custom_event(site, name, true, At::Key(member)) {
            Some(event) => match self.event_payload(&event) {
                Some(ty) => EventTy::Record(ty),
                None => EventTy::Missing,
            },
            None => EventTy::Any,
        }
    }

    /// The thing an `events.listen` key names (06 §4.7).
    fn listened(&mut self, site: Option<Site>, name: &str, member: &Member) -> Option<Site> {
        let site = site.filter(|_| !self.loose)?;
        let model = self.model?;
        let tree = model.tree(site.tree)?;
        let at = &member.value;
        let target = self.resolve_thing(at, tree, site.thing, name)?;
        let crossed = tree.chain(target).into_iter().any(|id| {
            tree.info(id).is_some_and(|t| t.each.is_some()) && !tree.is_ancestor_or_self(id, site.thing)
        });
        if crossed {
            self.report(
                "D1003",
                format!("`{name}` is inside a repeated thing; a listener cannot name one copy of it."),
                At::Key(member),
            );
        }
        Some(Site { tree: site.tree, thing: target })
    }

    fn handle_key(
        &mut self,
        entry: &SchemaEntry,
        var: &Value,
        site: Option<Site>,
        member: &Member,
    ) -> EventTy {
        let Some(Node::Var { name }) = var.as_node() else {
            self.report("D3602", format!("`{}` takes a `$name` of a handle.", entry.path), At::Key(member));
            return EventTy::Any;
        };
        if self.loose {
            return EventTy::Any;
        }
        let cx = Cx::new(site, EventTy::Missing);
        if self.lookup(name, &cx).is_none() {
            self.report("D3602", format!("`${name}` is not visible here."), At::Key(member));
            return EventTy::Any;
        }
        self.quiet += 1;
        let ty = self.expr(var, None, &cx);
        self.quiet -= 1;
        let handle = match self.expand(&ty.non_optional()) {
            Type::Handle(inner) => *inner,
            Type::Any => return EventTy::Any,
            other => {
                self.report("D3602", format!("`${name}` holds a `{other}`, not a handle."), At::Key(member));
                return EventTy::Any;
            }
        };
        if entry.path == "network.stream" {
            return match handle {
                Type::Stream(chunk) => EventTy::Record(*chunk),
                _ => {
                    self.report("D3704", format!("`${name}` is not a stream handle."), At::Key(member));
                    EventTy::Any
                }
            };
        }
        let result = match handle {
            Type::Stream(_) => Type::None,
            other => other,
        };
        EventTy::Record(Type::record([
            (Rc::from("status"), Type::symbols(["success", "error", "cancelled"])),
            (Rc::from("result"), Type::optional(result)),
            (Rc::from("error"), Type::optional(Type::Named(TypeName::engine("Error")))),
        ]))
    }

    /// Filter arguments of an event key (06 §3.2).
    fn filters(&mut self, entry: &SchemaEntry, args: &[Value], member: &Member) {
        if args.len() > entry.arguments.len() {
            let n = entry.arguments.len();
            let message = if n == 0 {
                format!("`{}` takes no filter arguments.", entry.path)
            } else {
                format!("`{}` takes at most {n} filter arguments.", entry.path)
            };
            self.report("D2701", message, At::Key(member));
            return;
        }
        for (i, schema_arg) in entry.arguments.iter().enumerate() {
            let Some(arg) = args.get(i) else {
                if schema_arg.required {
                    self.report(
                        "D2701",
                        format!(
                            "`{}` needs its `{}` argument: `{}(…)`.",
                            entry.path, schema_arg.name, entry.path
                        ),
                        At::Key(member),
                    );
                }
                continue;
            };
            if !is_literal_constant(arg) {
                self.report(
                    "D2701",
                    format!(
                        "The `{}` filter of `{}` is a literal, not an expression.",
                        schema_arg.name, entry.path
                    ),
                    At::Key(member),
                );
                continue;
            }
            let Some(ty) = sig::plain_type(schema_arg.ty) else { continue };
            let cx = Cx::new(None, EventTy::Missing);
            if !self.fits(arg, &ty, &cx) {
                self.report(
                    "D2701",
                    format!("The `{}` filter of `{}` is a `{}`.", schema_arg.name, entry.path, schema_arg.ty),
                    At::Key(member),
                );
                continue;
            }
            if let Value::Text(text) = arg {
                let problem = match (entry.path, schema_arg.name) {
                    ("interaction.keyboard.key", "name") => super::formats::key_name_error(text),
                    ("interaction.keyboard.shortcut", "chord") => super::formats::chord_error(text),
                    _ => None,
                };
                if let Some(problem) = problem {
                    self.report("D2108", format!("`{text}` is not valid here: {problem}."), At::Key(member));
                }
            }
        }
        // A trailing argument equal to its default (06 §3.2 item 7).
        if let (Some(last), Some(schema_arg)) = (args.last(), entry.arguments.get(args.len().wrapping_sub(1)))
            && !schema_arg.required
            && crate::syntax::parse_expr(schema_arg.default).ok().as_ref() == Some(last)
        {
            self.report(
                "D3706",
                format!("`{}` is the default of `{}`; leave it out.", schema_arg.default, schema_arg.name),
                At::Key(member),
            );
        }
    }

    /// A plain key: a value line, a declaration or `structure.each`.
    fn plain(&mut self, entry: &'static SchemaEntry, member: &Member, site: Option<Site>) {
        let value = &member.value;
        if entry.class == Class::Declaration {
            self.declaration(entry, member, site);
            return;
        }
        if entry.path == "structure.each" {
            self.repeat(member, site);
            return;
        }
        if entry.path == "data.pagination.source" {
            self.pagination_source(value, site);
        }
        if is_declaration_value(value) {
            self.report(
                "D2406",
                format!("A declaration value belongs to a declaration key, not `{}`.", entry.path),
                At::Value(value),
            );
            return;
        }
        if entry.class == Class::Group && entry.shorthand.is_none() && is_record_literal(value) {
            self.report(
                "D2101",
                format!("A composite group takes a token or a record-typed value, not a literal; write `{}.<field>` lines.", entry.path),
                At::Value(value),
            );
            return;
        }
        if matches!(entry.class, Class::Group | Class::Alias)
            && entry.shorthand.is_some()
            && is_record_literal(value)
        {
            self.report(
                "D2101",
                format!(
                    "`{}` takes one value for all its leaves, not a record; write a line per leaf.",
                    entry.path
                ),
                At::Value(value),
            );
            return;
        }
        if entry.is_static || entry.path == "structure.slot" {
            let expected = self.property_type(entry, site);
            self.observe_scope(value, expected.as_ref(), &Cx::new(site, EventTy::Missing), None);
            self.static_leaf(entry, member, site);
            return;
        }
        let Some(ty) = self.property_type(entry, site) else { return };
        if is_record_literal(value) && self.record_fields(&ty).is_none() && self.map_or_any(&ty) {
            // map-typed leaves take records: `identity.metadata`, spread.
        } else if is_record_literal(value) && self.record_fields(&ty).is_none() {
            let siblings = entry
                .parent()
                .map(|p| record_keys(value).iter().any(|k| schema::entry(&format!("{p}.{k}")).is_some()));
            if siblings == Some(true) {
                self.report(
                    "D2111",
                    format!(
                        "`{}` is not a record; its sibling leaves are written as their own lines.",
                        entry.path
                    ),
                    At::Value(value),
                );
                return;
            }
        }
        let mut cx = Cx::new(site, EventTy::Missing).reactive(true);
        cx.limits.own_leaf = Some(entry.path);
        if entry.path == "existence.mounted"
            && let Some(site) = site
        {
            cx.limits.own = Some((site, "`existence.mounted`"));
            cx.limits.mounted = true;
        }
        if entry.path == "structure.spread" {
            self.spread(value, &cx);
            return;
        }
        // A non-optional line also takes `T?`: `none` leaves it unset (05 §8.3).
        let expected = Type::optional(ty.clone());
        if entry.bind != Bind::No && is_lvalue(value) && !self.loose {
            self.quiet += 1;
            let got = self.expr(value, None, &cx);
            self.quiet -= 1;
            if got != Type::Any && !crate::types::equivalent(&got, &ty, self.types) {
                self.report(
                    "D2107",
                    format!("`{}` binds two ways to a `{ty}`; this lvalue is a `{got}`.", entry.path),
                    At::Value(value),
                );
                return;
            }
        }
        self.expr(value, Some(&expected), &cx);
        self.strict(entry.path, value, site);
        self.formats(entry, &ty, value);
        if entry.path == "state.mode" {
            self.state_modes(value);
        }
    }

    fn map_or_any(&self, ty: &Type) -> bool {
        matches!(self.expand(&ty.non_optional()), Type::Map(_) | Type::Any)
    }

    /// D2108 formats and ranges of a constant line value of type `ty`.
    fn formats(&mut self, entry: &SchemaEntry, ty: &Type, value: &Value) {
        // A group or alias value meets the range of every leaf it covers.
        let mut ranges: Vec<(&str, &str)> = entry.range.map(|r| (entry.path, r)).into_iter().collect();
        for leaf in entry.covers.iter().filter_map(|c| schema::entry(c)) {
            if let Some(r) = leaf.range {
                ranges.push((leaf.path, r));
            }
        }
        // A `var()` meets the ranges in every mode of its collection
        // (schema/00 §13.2 item 2).
        if matches!(value.as_node(), Some(Node::Variable { .. } | Node::VariablePart { .. })) {
            if ranges.is_empty() {
                return;
            }
            let values = match self.token_values(value) {
                Ok(values) => values,
                Err(problem) => {
                    if problem.invalid_source {
                        return;
                    }
                    let reason = problem.message;
                    self.report(
                        "D2108",
                        format!("The token range cannot be verified: {reason}"),
                        At::Value(value),
                    );
                    return;
                }
            };
            for (path, text) in ranges {
                if let Some(range) = super::formats::parse_range(text)
                    && let Some(problem) =
                        values.iter().find_map(|v| super::formats::range_error(&range, text, v))
                {
                    self.report(
                        "D2108",
                        format!("`{path}`: the token value in some mode: {problem}."),
                        At::Value(value),
                    );
                    break;
                }
            }
            return;
        }
        for (path, text) in ranges {
            if let Some(range) = super::formats::parse_range(text)
                && let Some(problem) = super::formats::range_error(&range, text, value)
            {
                self.report("D2108", format!("`{path}`: {problem}."), At::Value(value));
                break;
            }
        }
        self.engine_ranges(ty, None, value, 0);
        let Value::Text(text) = value else {
            if entry.path == "motion.keyframes" {
                self.keyframes(value);
            }
            return;
        };
        let problem = match entry.path {
            "accessibility.semantics.shortcut" => super::formats::chord_error(text),
            "input.formatting.mask" => super::formats::mask_error(text),
            "content.vector.path" => super::formats::svg_path_error(text),
            "content.image.source"
            | "appearance.fill.image.source"
            | "content.video.source"
            | "content.audio.source"
            | "content.embedded.source"
            | "content.image"
            | "content.video"
            | "content.audio"
            | "content.embedded"
            | "appearance.fill.image" => super::formats::https_error(text),
            _ => None,
        };
        if let Some(problem) = problem {
            self.report("D2108", format!("`{text}` is not valid here: {problem}."), At::Value(value));
        }
    }

    /// Literal keyframes are in non-decreasing order of `at`; an `at`
    /// outside `0..1` is reported by `engine_ranges`.
    fn keyframes(&mut self, value: &Value) {
        let mut last = f64::NEG_INFINITY;
        for item in literal_items(value) {
            let Some(entries) = literal_entries(item) else { continue };
            let Some((_, Value::Number(at))) = entries.iter().find(|(k, _)| &**k == "at") else { continue };
            if !(0.0..=1.0).contains(at) {
                continue;
            }
            if *at < last {
                self.report("D2108", "Literal keyframes are written in order of `at`.", At::Value(item));
            }
            last = last.max(*at);
        }
    }

    /// D2108 for the literal fields of engine records in a line value of
    /// type `ty` (schema/00 §13.2 items 2 and 4), through literal lists,
    /// optionals, unions and nested records. `owner` is the engine type
    /// whose record `ty` is.
    fn engine_ranges(&mut self, ty: &Type, owner: Option<&str>, value: &Value, depth: u32) {
        if depth > 32 {
            return;
        }
        match ty {
            Type::Named(name) => {
                let owner = name.is_engine().then_some(&*name.name);
                self.engine_ranges(&self.expand(ty), owner, value, depth + 1);
            }
            Type::Optional(inner) => self.engine_ranges(inner, owner, value, depth + 1),
            Type::Union(members) => {
                // A record literal meets the union's one record member.
                if literal_entries(value).is_none() {
                    return;
                }
                let record = members.iter().find(|m| matches!(self.expand(m), Type::Record(_)));
                if let Some(member) = record {
                    self.engine_ranges(member, owner, value, depth + 1);
                }
            }
            Type::List(element) => {
                for item in literal_items(value) {
                    self.engine_ranges(element, None, item, depth + 1);
                }
            }
            Type::Record(fields) => {
                let Some(entries) = literal_entries(value) else { return };
                let kind = entries.iter().find_map(|(k, v)| match v {
                    Value::Symbol(s) if &**k == "kind" => Some(&**s),
                    _ => None,
                });
                for (key, v) in entries {
                    if let Some(owner) = owner
                        && let Some(text) = super::formats::engine_field_range(owner, key, kind)
                        && let Some(range) = super::formats::parse_range(text)
                        && let Some(problem) = super::formats::range_error(&range, text, v)
                    {
                        self.report("D2108", format!("`{owner}.{key}`: {problem}."), At::Value(v));
                    }
                    if let Some(field) = fields.iter().find(|f| f.name == *key) {
                        self.engine_ranges(&field.ty, None, v, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }

    /// A literal `structure.spread` map, or an expression (03 §9).
    fn spread(&mut self, value: &Value, cx: &Cx) {
        // The entries themselves, not copies: a diagnostic finds a value's
        // printed text by its address.
        let entries: &[(Rc<str>, Value)] = match value {
            Value::Record(record) => record.entries(),
            Value::Expr(node) => match &**node {
                Node::Record { entries } => entries,
                _ => {
                    self.expr(value, Some(&Type::optional(Type::map(Type::Any))), cx);
                    return;
                }
            },
            _ => {
                self.expr(value, Some(&Type::optional(Type::map(Type::Any))), cx);
                return;
            }
        };
        let mut covered: Vec<(&'static str, usize, Rc<str>)> = Vec::new();
        // The keys that apply, with the leaves each one sets.
        let mut keys: Vec<(&Rc<str>, &Value, &'static [&'static str])> = Vec::new();
        for (key, v) in entries {
            let Some(entry) = schema::entry(key) else {
                self.report("D2106", format!("`{key}` is not a path of `data.schema`."), At::Value(v));
                continue;
            };
            if entry.is_static {
                self.report(
                    "D2110",
                    format!("The static leaf `{key}` cannot come from `structure.spread`."),
                    At::Value(v),
                );
                continue;
            }
            let allowed = match entry.class {
                Class::Leaf => entry.path != "existence.mounted" && !entry.path.starts_with("structure."),
                Class::Group => entry.shorthand.is_some(),
                Class::Alias | Class::ModeGroup => true,
                _ => false,
            };
            if !allowed {
                self.report("D2106", format!("`{key}` cannot be a key of `structure.spread`."), At::Value(v));
                continue;
            }
            let Some(ty) = self.property_type(entry, cx.site) else { continue };
            let before = self.out.len();
            self.expr(v, Some(&Type::optional(ty)), cx);
            // A value that does not fit its key is D2106 in a spread map.
            for d in self.out.iter_mut().skip(before) {
                if matches!(d.code, "D2406" | "D2301") {
                    d.code = "D2106";
                    d.severity = crate::diag::Severity::Error;
                }
            }
            let leaves = leaves_of(entry);
            for &leaf in leaves {
                let coverage = entry.covers.len().max(1);
                if let Some((_, _, other)) = covered.iter().find(|(l, c, _)| *l == leaf && *c == coverage) {
                    self.report(
                        "D2103",
                        format!("`{key}` and `{other}` both set `{leaf}` with the same coverage."),
                        At::Value(v),
                    );
                }
                covered.push((leaf, coverage, key.clone()));
            }
            keys.push((key, v, leaves));
        }
        // Spread is for values that come from data; constants alone are
        // property lines written as data (03 §9 item 9).
        if !entries.is_empty() && entries.iter().all(|(_, v)| is_constant(v, true)) {
            self.report(
                "D2113",
                "Every value of this `structure.spread` map is a constant, so its entries are property lines written as data; write them as lines of the thing.",
                At::Value(value),
            );
        }
        self.overridden_keys(&keys, cx.site);
    }

    /// D2114: a literal spread key whose every leaf the lines of its thing
    /// always set never applies, since a thing's lines are stronger than
    /// its spread (03 §9 item 10, §11.1).
    fn overridden_keys(&mut self, keys: &[(&Rc<str>, &Value, &'static [&'static str])], site: Option<Site>) {
        let Some(site) = site.filter(|_| !self.loose && !keys.is_empty()) else { return };
        let Some(info) = self.model.and_then(|m| m.thing(site.tree, site.thing)) else { return };
        // The lines that set leaves of the keys, whatever they evaluate to.
        let mut lines: Vec<(&str, &'static [&'static str])> = Vec::new();
        for (line, member) in &info.thing.properties {
            let Some(entry) = schema::entry(line) else { continue };
            let sets = match entry.class {
                Class::Leaf | Class::ModeGroup => true,
                Class::Group | Class::Alias => entry.shorthand.is_some(),
                _ => false,
            };
            let leaves = leaves_of(entry);
            if sets
                && keys.iter().any(|(_, _, of)| of.iter().any(|leaf| leaves.contains(leaf)))
                && self.never_none(&member.value)
            {
                lines.push((line.as_str(), leaves));
            }
        }
        for (key, v, of) in keys {
            if !of.iter().all(|leaf| lines.iter().any(|(_, leaves)| leaves.contains(leaf))) {
                continue;
            }
            let by: Vec<String> = lines
                .iter()
                .filter(|(_, leaves)| of.iter().any(|leaf| leaves.contains(leaf)))
                .map(|(line, _)| format!("`{line}`"))
                .collect();
            let (noun, verb) = if by.len() == 1 { ("line", "sets") } else { ("lines", "set") };
            self.report(
                "D2114",
                format!(
                    "`{key}` never applies: the {noun} {} of this thing always {verb} it, and a thing's lines are stronger than its spread.",
                    by.join(", ")
                ),
                At::Value(v),
            );
        }
    }

    /// Whether a line's value is never `none` (03 §9 item 10): a literal
    /// other than `none`, a name, a list or record literal, or a `var()` of
    /// a collection whose type is not optional.
    fn never_none(&mut self, value: &Value) -> bool {
        match value {
            Value::None => false,
            Value::Expr(node) => match &**node {
                Node::List { .. } | Node::Record { .. } | Node::Qualified { .. } => true,
                Node::Variable { collection, entry } => {
                    self.quiet += 1;
                    let ty = self.variable(value, collection, entry);
                    self.quiet -= 1;
                    !self.expand(&ty).is_optional()
                }
                _ => false,
            },
            _ => true,
        }
    }

    /// A static leaf (schema/00 §12).
    fn static_leaf(&mut self, entry: &'static SchemaEntry, member: &Member, site: Option<Site>) {
        let value = &member.value;
        match entry.path {
            "structure.screen" | "structure.template" => {
                if !matches!(value, Value::Boolean(_)) {
                    self.report(
                        "D2110",
                        format!("`{}` is the literal `true` or `false`.", entry.path),
                        At::Value(value),
                    );
                }
            }
            "structure.instance" => match value {
                Value::Symbol(name) => {
                    if !self.loose && site.is_some() && self.model.and_then(|m| m.template(name)).is_none() {
                        let unparsed = self.model.is_some_and(|m| m.template_may_be_unparsed(name));
                        let screen = self.model.and_then(|m| m.screen(name)).is_some();
                        if screen {
                            self.report(
                                "D3014",
                                format!("`{name}` is a screen; only templates are instanced."),
                                At::Value(value),
                            );
                        } else if !unparsed {
                            self.report(
                                "D3014",
                                format!("`{name}` is not a template of this package."),
                                At::Value(value),
                            );
                        }
                    }
                }
                v if matches!(v.as_node(), Some(Node::Qualified { .. })) => {
                    self.expr(v, None, &Cx::new(site, EventTy::Missing));
                }
                _ => self.report(
                    "D2110",
                    "`structure.instance` names a template: `name` or `alias::name`.",
                    At::Value(value),
                ),
            },
            "structure.slot" | "structure.slot.placeholder" | "structure.slot.fill" => {
                if !matches!(value, Value::Symbol(_)) {
                    self.report("D2110", format!("`{}` is a symbol literal.", entry.path), At::Value(value));
                } else if entry.path == "structure.slot.fill"
                    && matches!(value, Value::Symbol(s) if &**s == "default")
                {
                    self.report(
                        "D3309",
                        "`structure.slot.fill: default` is the same as leaving it out.",
                        At::Value(value),
                    );
                }
            }
            "navigation.route" => {
                if !matches!(value, Value::Text(_)) {
                    self.report(
                        "D3404",
                        "`navigation.route` is a text literal without interpolation.",
                        At::Value(value),
                    );
                }
            }
            "structure.example" => {
                if !is_constant(value, true) {
                    self.report("D2110", "`structure.example` holds constants only.", At::Value(value));
                    return;
                }
                self.example(value, site);
            }
            _ => {
                if !is_constant(value, false) {
                    self.report(
                        "D2110",
                        format!("The static leaf `{}` takes a constant.", entry.path),
                        At::Value(value),
                    );
                }
            }
        }
    }

    /// `structure.example` (03 §6): a record of the root's parameter values,
    /// or a list of named `desen::Example` records.
    ///
    /// Without a site (`check_value`) the checks that need the root's
    /// parameters and page file are left out.
    fn example(&mut self, value: &Value, site: Option<Site>) {
        let cx = Cx::new(site, EventTy::Missing);
        let site = site.filter(|_| !self.loose);
        let Some(items) = list_items_ref(value) else {
            match record_entries_ref(value) {
                Some(entries) => self.example_arguments(entries, site, &cx),
                None => self.report(
                    "D2406",
                    "`structure.example` is a record of parameter values or a list of examples.",
                    At::Value(value),
                ),
            }
            return;
        };
        let mut names: Vec<Rc<str>> = Vec::new();
        for item in items {
            let Some(fields) = record_entries_ref(item) else {
                self.report("D2406", "An example is a `desen::Example` record.", At::Value(item));
                continue;
            };
            if !fields.iter().any(|(k, _)| &**k == "name") {
                self.report("D2406", "An example has a `name`.", At::Value(item));
            }
            for (field, v) in fields {
                match &**field {
                    "name" => match v {
                        Value::Symbol(name) if names.contains(name) => self.report(
                            "D3805",
                            format!("Another example of this root is named `{name}`."),
                            At::Value(v),
                        ),
                        Value::Symbol(name) => names.push(name.clone()),
                        _ => self.report("D2406", "An example's `name` is a name.", At::Value(v)),
                    },
                    "arguments" if v.is_none() => {}
                    "arguments" => match record_entries_ref(v) {
                        Some(entries) => self.example_arguments(entries, site, &cx),
                        None => self.report(
                            "D2406",
                            "An example's `arguments` is a record of parameter values.",
                            At::Value(v),
                        ),
                    },
                    "states" if v.is_none() => {}
                    "states" => match record_entries_ref(v) {
                        Some(entries) => self.example_states(entries, site, &cx),
                        None => {
                            self.report("D2406", "An example's `states` is a map of states.", At::Value(v))
                        }
                    },
                    "forced" if v.is_none() => {}
                    "forced" => match record_entries_ref(v) {
                        Some(entries) => self.example_forced(entries, site, &cx),
                        None => {
                            self.report("D2406", "An example's `forced` is a map of readouts.", At::Value(v))
                        }
                    },
                    _ => {
                        self.report(
                            "D2401",
                            format!("`desen::Example` has no field `{field}`."),
                            At::Value(v),
                        );
                        self.expr(v, None, &cx);
                    }
                }
            }
        }
    }

    fn example_fields(&mut self, site: Option<Site>) -> Option<Vec<(Rc<str>, Type)>> {
        let site = site?;
        let info = self.model?.thing(site.tree, site.thing)?;
        let mut fields = Vec::new();
        for (index, decl) in info.decls.iter().enumerate() {
            if decl.kind == DeclKind::Parameter {
                fields.push((decl.name.clone(), Type::optional(self.decl_type(site, index))));
            }
        }
        Some(fields)
    }

    /// The fields of a record-form example or of an example's `arguments`
    /// against the root's parameters (03 §6 item 3).
    fn example_arguments(&mut self, entries: &[(Rc<str>, Value)], site: Option<Site>, cx: &Cx) {
        let Some(fields) = self.example_fields(site) else {
            for (_, v) in entries {
                self.expr(v, None, cx);
            }
            return;
        };
        for (name, v) in entries {
            match fields.iter().find(|(n, _)| n == name) {
                Some((_, ty)) => {
                    self.expr(v, Some(ty), cx);
                }
                None => {
                    self.report("D2401", format!("`${name}` is not a parameter of this root."), At::Value(v));
                    self.expr(v, None, cx);
                }
            }
        }
    }

    /// An example's `states`: `"<path>@state.local:$x"` keys, each value of
    /// its entry's type (03 §6 items 6–7). A key naming no `state.local`
    /// entry written on a thing of the page file is D3806.
    fn example_states(&mut self, entries: &[(Rc<str>, Value)], site: Option<Site>, cx: &Cx) {
        for (key, v) in entries {
            let Some(site) = site else {
                self.expr(v, None, cx);
                continue;
            };
            let local = key.split_once('@').and_then(|(path, member)| {
                let name = crate::syntax::identity::unescape(member.strip_prefix("state.local:$")?)?;
                let thing = self.example_thing(site, path)?;
                let info = self.model?.thing(site.tree, thing)?;
                let index = info.decls.iter().position(|d| d.kind == DeclKind::Local && *d.name == *name)?;
                Some(Site { tree: site.tree, thing }).zip(Some(index))
            });
            self.record_example_state(site, key, local);
            match local {
                Some((at, index)) => {
                    let ty = self.decl_type(at, index);
                    self.expr(v, Some(&ty), cx);
                }
                None => {
                    self.report(
                        "D3806",
                        format!("`{key}` names no `state.local` entry written in this page; the canvas ignores it."),
                        At::Value(v),
                    );
                    self.expr(v, None, cx);
                }
            }
        }
    }

    /// An example's `forced`: `"<path>"` or `"*"` keys, each a map of
    /// readout paths to values of the readout's type (03 §6 items 6–7).
    fn example_forced(&mut self, entries: &[(Rc<str>, Value)], site: Option<Site>, cx: &Cx) {
        for (key, readouts) in entries {
            if let Some(site) = site
                && &**key != "*"
                && self.example_thing(site, key).is_none()
            {
                self.report(
                    "D3806",
                    format!("`{key}` names no thing written in this page; the canvas ignores it."),
                    At::Value(readouts),
                );
            }
            let Some(readouts) = record_entries_ref(readouts) else {
                self.report(
                    "D2406",
                    "A forced entry is a map of readout paths to values.",
                    At::Value(readouts),
                );
                continue;
            };
            for (path, v) in readouts {
                let ty = match schema::entry(path) {
                    None => {
                        self.report("D2102", format!("There is no path `{path}`."), At::Value(v));
                        None
                    }
                    Some(entry) if entry.class != Class::Readout => {
                        self.report(
                            "D2104",
                            format!(
                                "Only readouts are forced; `{path}` is a {}.",
                                super::keys::class_word(entry.class)
                            ),
                            At::Value(v),
                        );
                        None
                    }
                    Some(entry) => entry.ty.and_then(readout_type),
                };
                self.expr(v, ty.as_ref(), cx);
            }
        }
    }

    /// The thing of the page file an example path names (03 §6 item 6):
    /// the root's name, then child names. A step carries a copy key exactly
    /// when its thing has `structure.each`; the key itself depends on data
    /// and is not checked.
    fn example_thing(&self, site: Site, path: &str) -> Option<u32> {
        let tree = self.model?.tree(site.tree)?;
        let mut at: Option<u32> = None;
        for step in path.split('/') {
            let (name, keyed) = step.split_once('[').map_or((step, false), |(name, _)| (name, true));
            let named = |id: &u32| tree.info(*id).is_some_and(|i| i.thing.name == name);
            let found = match at {
                None => Some(site.thing).filter(named)?,
                Some(parent) => tree.info(parent)?.thing.children.iter().map(|c| c.0).find(named)?,
            };
            if tree.info(found)?.each.is_some() != keyed {
                return None;
            }
            at = Some(found);
        }
        at
    }

    // ---- Declarations ------------------------------------------------------

    fn declaration(&mut self, entry: &'static SchemaEntry, member: &Member, site: Option<Site>) {
        let value = &member.value;
        let key = entry.path;
        if key == "events.custom" {
            match value.as_node() {
                Some(Node::EventDeclarations { entries }) => {
                    let member_identity = self.identity.clone();
                    for event in entries {
                        self.identity = member_identity
                            .as_ref()
                            .map(|id| super::locate::entry_identity(id, &event.name, false));
                        if &*event.name == "else" {
                            self.report("D1005", "A custom event cannot be named `else`.", At::Event(event));
                        }
                        if let Some(payload) = &event.payload {
                            let ty = self.written_type(payload, Place::Payload);
                            if ty != Type::Any && self.record_fields(&ty).is_none() {
                                self.report(
                                    "D3601",
                                    format!("A custom event payload is a record type, not `{ty}`."),
                                    At::Value(payload),
                                );
                            }
                        }
                    }
                    self.identity = member_identity;
                }
                _ if is_empty(value) => {
                    self.report("D3306", "An empty `events.custom` declares nothing.", At::Value(value))
                }
                _ => self.report(
                    "D2406",
                    "`events.custom` takes a list of events: `[press, choose: { id: text }]`.",
                    At::Value(value),
                ),
            }
            return;
        }
        let Some(Node::Declarations { entries }) = value.as_node() else {
            if is_empty(value) {
                self.report("D3306", format!("An empty `{key}` declares nothing."), At::Value(value));
            } else {
                self.report(
                    "D2406",
                    format!("`{key}` takes a declaration value: `{{ $name … }}`."),
                    At::Value(value),
                );
            }
            return;
        };
        let names: Vec<Rc<str>> = entries.iter().map(|e| e.name.clone()).collect();
        let member_identity = self.identity.clone();
        for (index, decl) in entries.iter().enumerate() {
            // An entry has its own identity: `…@state.local:$name` (08 §6.1).
            self.identity =
                member_identity.as_ref().map(|id| super::locate::entry_identity(id, &decl.name, true));
            self.decl_entry(key, decl, index, &names, site);
        }
        self.identity = member_identity;
    }

    fn decl_entry(
        &mut self,
        key: &'static str,
        decl: &DeclEntry,
        index: usize,
        names: &[Rc<str>],
        site: Option<Site>,
    ) {
        let name = &*decl.name;
        let at = At::Entry(decl);
        let defines =
            matches!(key, "structure.parameters" | "state.local" | "state.derived" | "data.binding");
        if defines {
            if name == "item" || name == "index" {
                self.report(
                    "D1005",
                    format!("`${name}` is only the alias of a `structure.each`; choose another name."),
                    at,
                );
            } else if let Some(site) = site {
                self.shadowing(name, site, at);
            }
        }
        let parts = |ty: bool, value: bool, k: bool| {
            (decl.ty.is_some() && !ty) || (decl.value.is_some() && !value) || (decl.key.is_some() && !k)
        };
        if decl.range.is_some() && key != "structure.parameters" {
            self.report("D3110", "Only a `structure.parameters` entry has a `range`.", at);
        }
        match key {
            "structure.parameters" => {
                if parts(true, true, false) {
                    self.report("D3110", "A parameter entry is `$name: T [= constant]`.", at);
                }
                let Some(ty_node) = &decl.ty else {
                    self.report("D3010", format!("The parameter `${name}` needs a type."), at);
                    if let Some(v) = &decl.value {
                        self.expr(v, None, &Cx::new(site, EventTy::Missing));
                    }
                    return;
                };
                let bind = matches!(ty_node.as_node(), Some(Node::TBind { .. }));
                let ty = self.written_type(ty_node, Place::Parameter);
                if let Some(range) = &decl.range
                    && (super::variables::parameter_range(range).is_none()
                        || !super::types::is_numeric(&ty.non_optional()))
                {
                    self.report(
                        "D3017",
                        format!("`{range}` is not a clamping range of a numeric parameter: write `a..b`, `≥ a`, `≤ b`, `integer …` or `px`."),
                        at,
                    );
                }
                if bind {
                    let screen = site
                        .and_then(|s| self.model?.tree(s.tree))
                        .is_some_and(|t| t.kind == FileKind::Screen);
                    if screen {
                        self.report(
                            "D3011",
                            "A screen parameter cannot be `bind`: a screen has no calling cell.",
                            at,
                        );
                    }
                    if !bind_allowed(self, &ty, 0) {
                        self.report("D2410", format!("`bind` cannot wrap `{ty}`."), At::Value(ty_node));
                    }
                }
                if let Some(v) = &decl.value {
                    if written_optional(ty_node, &ty) {
                        self.report(
                            "D3010",
                            format!("The optional parameter `${name}` has no default; it starts as `none`."),
                            at,
                        );
                    } else if !is_constant(v, true) {
                        self.report(
                            "D3010",
                            format!("The default of `${name}` is a constant."),
                            At::Value(v),
                        );
                    }
                    self.expr(v, Some(&ty), &Cx::new(site, EventTy::Missing));
                    self.parameter_value(decl, v, site);
                }
            }
            "state.local" => {
                if parts(true, true, false) {
                    self.report("D3110", "A `state.local` entry is `$name [: T] [= value]`.", at);
                }
                let written = decl.ty.as_ref().map(|t| self.written_type(t, Place::Local));
                if let Some(ty) = &written
                    && !local_type_ok(self, ty, true, 0)
                {
                    self.report(
                        "D2410",
                        format!("A `state.local` cannot hold `{ty}`."),
                        At::Value(decl.ty.as_ref().unwrap_or(&Value::None)),
                    );
                }
                match (&decl.value, &written) {
                    (None, Some(ty)) if !ty.is_optional_in(self.types) => {
                        self.report(
                            "D3104",
                            format!("`${name}` has no default, so its type must be optional: `{ty}?`."),
                            at,
                        );
                    }
                    (None, None) => {
                        self.report("D3104", format!("`${name}` needs a type or a default."), at);
                    }
                    (Some(v), None) if scalar_literal_type(v).is_none() => {
                        self.report(
                            "D2411",
                            format!("`${name}` needs a written type: its default is not a number, length, text, color or boolean literal."),
                            at,
                        );
                        self.local_default(v, None, index, names, site);
                    }
                    (Some(v), ty) => self.local_default(v, ty.as_ref(), index, names, site),
                    _ => {}
                }
            }
            "state.derived" => {
                if parts(true, true, false) {
                    self.report("D3110", "A `state.derived` entry is `$name [: T] = expression`.", at);
                }
                let written = decl.ty.as_ref().map(|t| self.written_type(t, Place::Derived));
                let Some(v) = &decl.value else {
                    self.report("D3105", format!("`${name}` is derived, so it needs `= expression`."), at);
                    return;
                };
                if let Some(site) = site {
                    let index_in_thing = self.decl_index(site, DeclKind::Derived, name);
                    if let Some(i) = index_in_thing {
                        self.decl_type(site, i);
                        if self.cycles.contains(&(site, i)) {
                            self.report("D2503", format!("`${name}` depends on itself."), at);
                        }
                    }
                }
                let cx = Cx::new(site, EventTy::Missing).reactive(true);
                self.expr(v, written.as_ref(), &cx);
            }
            "state.persistence" => {
                if parts(false, false, true) {
                    self.report("D3110", "A `state.persistence` entry is `$name key \"key\"`.", at);
                }
                match &decl.key {
                    None => self.report(
                        "D3103",
                        format!("`${name}` needs a persistence key: `${name} key \"…\"`."),
                        at,
                    ),
                    Some(k) if !persistence_key_ok(k) => self.report(
                        "D3103",
                        format!("`{k}` is not a persistence key: 1 to 64 of `A–Z a–z 0–9 . _ -`."),
                        at,
                    ),
                    _ => {}
                }
                self.names_local(key, name, site, at, "D3102");
            }
            "state.history" => {
                if parts(false, false, false) {
                    self.report("D3110", "A `state.history` entry is just `$name`.", at);
                }
                self.names_local(key, name, site, at, "D3101");
            }
            "data.binding" => {
                if let Some(v) = &decl.value
                    && let Some(Node::MemberCall { member, args }) = v.as_node()
                {
                    let cx = Cx::new(site, EventTy::Missing).reactive(true);
                    self.contract_call(v, member, args, true, &cx);
                }
            }
            _ => {}
        }
    }

    fn decl_index(&self, site: Site, kind: DeclKind, name: &str) -> Option<usize> {
        let info = self.model?.thing(site.tree, site.thing)?;
        info.decls.iter().position(|d| d.kind == kind && &*d.name == name)
    }

    fn local_default(
        &mut self,
        value: &Value,
        ty: Option<&Type>,
        index: usize,
        names: &[Rc<str>],
        site: Option<Site>,
    ) {
        let mut cx = Cx::new(site, EventTy::Missing);
        if let Some(site) = site {
            let later: Rc<[Rc<str>]> = names.iter().skip(index).cloned().collect::<Vec<_>>().into();
            cx.limits.later = Some((site, later));
        }
        self.expr(value, ty, &cx);
    }

    /// `state.persistence` and `state.history` entries name a `state.local`
    /// of the same thing; history additionally retains immutable files.
    fn names_local(&mut self, key: &str, name: &str, site: Option<Site>, at: At<'_>, code: &'static str) {
        let Some(site) = site.filter(|_| !self.loose) else { return };
        let Some(index) = self.decl_index(site, DeclKind::Local, name) else {
            self.report(
                code,
                format!("`{key}` names `${name}`, which is not a `state.local` of this thing."),
                at,
            );
            return;
        };
        // `var(c)` reads as c's type, so only the written type shows the
        // limit that is not storable (05 §3.4).
        let limited = key == "state.persistence"
            && self
                .model
                .and_then(|model| model.thing(site.tree, site.thing))
                .and_then(|info| info.decls.get(index))
                .and_then(|decl| decl.entry.ty.as_ref())
                .is_some_and(|ty| super::tokens::has_limit(ty, 0));
        if limited {
            self.report(
                "D2410",
                format!("`${name}` takes a collection's tokens (`var(c)`), which cannot be stored."),
                at,
            );
            return;
        }
        let ty = self.decl_type(site, index);
        let allowed = if key == "state.history" {
            super::types::history_type(self, &ty, 0)
        } else {
            super::types::storable(self, &ty, 0)
        };
        if !allowed {
            self.report("D2410", format!("`${name}` is a `{ty}`, which cannot be stored."), at);
        }
    }

    /// D1001: a declaration that reuses a name visible at its thing.
    fn shadowing(&mut self, name: &str, site: Site, at: At<'_>) {
        let Some(model) = self.model else { return };
        let Some(tree) = model.tree(site.tree) else { return };
        for ancestor in tree.chain(site.thing).into_iter().skip(1) {
            let Some(info) = tree.info(ancestor) else { continue };
            let declared = info.decls.iter().any(|d| &*d.name == name);
            let aliased = info
                .each
                .as_ref()
                .is_some_and(|e| e.item.as_deref() == Some(name) || e.index.as_deref() == Some(name));
            if declared || aliased {
                self.report(
                    "D1001",
                    format!("`${name}` is already declared by an ancestor; choose another name."),
                    at,
                );
                return;
            }
        }
        if let Some(each) = tree.info(site.thing).and_then(|t| t.each.as_ref())
            && (each.item.as_deref() == Some(name) || each.index.as_deref() == Some(name))
        {
            self.report("D1001", format!("`${name}` is already this thing's `structure.each` alias."), at);
        }
    }

    // ---- structure.each ----------------------------------------------------

    fn repeat(&mut self, member: &Member, site: Option<Site>) {
        let value = &member.value;
        let Some(Node::Repeat { source, item, index, key }) = value.as_node() else {
            self.report("D2406", "`structure.each` takes `source [as $x[, $i]] [key e]`.", At::Value(value));
            return;
        };
        let mut cx = Cx::new(site, EventTy::Missing).reactive(true);
        if let Some(site) = site {
            cx.limits.hide_each = Some(site);
        }
        let ty = self.expr(source, None, &cx);
        let (element, _) = match self.expand(&ty.non_optional()) {
            Type::List(_) | Type::Map(_) => self.element_types(&ty),
            Type::Any => (Type::Any, Type::Any),
            other => {
                self.report(
                    "D2406",
                    format!("`structure.each` repeats a list or a map, not a `{other}`."),
                    At::Value(source),
                );
                (Type::Any, Type::Any)
            }
        };
        let is_map = matches!(self.expand(&ty.non_optional()), Type::Map(_));
        // Aliases (03 §8.2 items 4–5).
        let aliases = [(item.as_deref(), "item"), (index.as_deref(), "index")];
        for (i, (name, role)) in aliases.iter().enumerate() {
            let Some(name) = name else { continue };
            if (*name == "item" && *role != "item") || (*name == "index" && *role != "index") {
                self.report(
                    "D1005",
                    format!("`${name}` is only written as the {role} alias."),
                    At::Value(value),
                );
            }
            if let Some(site) = site {
                let shadow = self.alias_shadows(name, site);
                if shadow {
                    self.report(
                        "D1001",
                        format!("`${name}` is already visible here; choose another alias."),
                        At::Value(value),
                    );
                }
            }
            let _ = i;
        }
        if item.is_none()
            && index.is_none()
            && let Some(site) = site
            && self.alias_shadows("item", site)
        {
            self.report(
                "D1001",
                "An enclosing `structure.each` already defines `$item`; name this one with `as`.",
                At::Value(value),
            );
        }
        let default_key = self.default_key(&element, is_map);
        if key.is_none()
            && let Some(site) = site
        {
            let each_key = match default_key.as_deref() {
                Some("") => super::EachKey::Item,
                Some(field) => super::EachKey::Field(Rc::from(field)),
                None => super::EachKey::None,
            };
            self.record_each_key(site, each_key);
        }
        match key {
            Some(k) => {
                let mut key_cx = Cx::new(site, EventTy::Missing).reactive(true);
                key_cx.limits = Default::default();
                let kt = self.expr(k, None, &key_cx);
                let ok = kt == Type::Any
                    || self.assignable(&kt, &Type::Text)
                    || self.assignable(&kt, &Type::Number)
                    || self.assignable(&kt, &Type::Symbol);
                if !ok {
                    self.report(
                        "D2406",
                        format!("A `structure.each` key is text, a number or a symbol, not `{kt}`."),
                        At::Value(k),
                    );
                }
                if let Some(default) = &default_key
                    && key_is(k, default, item.as_deref().unwrap_or("item"))
                {
                    self.report("D3304", "This key is the default key; leave it out.", At::Value(k));
                }
            }
            None => {
                // An `any` element needs a key too, unless the whole source is
                // unknown (a consequence of another error, or check-value).
                let known = element != Type::Any
                    || (!self.loose && matches!(self.expand(&ty.non_optional()), Type::List(_)));
                if default_key.is_none() && known {
                    self.report(
                        "D3302",
                        format!("A `{element}` has no default key; add `key` with a text, number or symbol."),
                        At::Value(value),
                    );
                }
            }
        }
    }

    fn alias_shadows(&self, name: &str, site: Site) -> bool {
        let Some(tree) = self.model.and_then(|m| m.tree(site.tree)) else { return false };
        for id in tree.chain(site.thing) {
            let Some(info) = tree.info(id) else { continue };
            if info.decls.iter().any(|d| &*d.name == name) {
                return true;
            }
            if id != site.thing
                && info
                    .each
                    .as_ref()
                    .is_some_and(|e| e.item.as_deref() == Some(name) || e.index.as_deref() == Some(name))
            {
                return true;
            }
        }
        false
    }

    /// The default key of an element type (03 §8.3): `Some("")` for the
    /// element itself, `Some(field)` for a keyed type.
    fn default_key(&self, element: &Type, is_map: bool) -> Option<String> {
        if is_map {
            return Some(String::new());
        }
        if let Type::Named(name) = element
            && let Some(def) = crate::types::TypeEnv::named(self.types, name)
            && let Some(key) = &def.key
        {
            return Some(key.to_string());
        }
        match element {
            Type::Text | Type::Number | Type::Boolean | Type::Color | Type::Symbol | Type::Symbols(_) => {
                Some(String::new())
            }
            Type::Named(_) => match self.expand(element) {
                Type::Symbols(_) => Some(String::new()),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Whether an explicit key is the default key.
fn key_is(key: &Value, default: &str, item: &str) -> bool {
    match key.as_node() {
        Some(Node::Var { name }) => default.is_empty() && &**name == item,
        Some(Node::Member { target, name }) => {
            !default.is_empty()
                && &**name == default
                && matches!(target.as_node(), Some(Node::Var { name }) if &**name == item)
        }
        _ => false,
    }
}

/// The items of a list literal.
pub(crate) fn list_items(value: &Value) -> Option<Vec<Value>> {
    list_items_ref(value).map(<[Value]>::to_vec)
}

fn list_items_ref(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List(items) => Some(items),
        Value::Expr(node) => match &**node {
            Node::List { items } => Some(items),
            _ => None,
        },
        _ => None,
    }
}

/// The fields of a record literal.
pub(crate) fn record_entries(value: &Value) -> Option<Vec<(Rc<str>, Value)>> {
    record_entries_ref(value).map(<[(Rc<str>, Value)]>::to_vec)
}

fn record_entries_ref(value: &Value) -> Option<&[(Rc<str>, Value)]> {
    match value {
        Value::Record(record) => Some(record.entries()),
        Value::Expr(node) => match &**node {
            Node::Record { entries } => Some(entries),
            _ => None,
        },
        _ => None,
    }
}

/// The value type of a readout: its type, or the result of a
/// parameterized readout's only signature.
fn readout_type(text: &str) -> Option<Type> {
    if !sig::is_signature(text) {
        return sig::plain_type(text);
    }
    match sig::signatures(text)?.as_slice() {
        [overload] => Some(overload.result.clone()),
        _ => None,
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::List(items) => items.is_empty(),
        Value::Record(record) => record.is_empty(),
        _ => false,
    }
}

pub(super) fn is_lvalue(value: &Value) -> bool {
    match value.as_node() {
        Some(Node::Var { .. }) => true,
        Some(Node::Member { target, .. } | Node::Index { target, .. } | Node::Select { target, .. }) => {
            is_lvalue(target)
        }
        _ => false,
    }
}

/// A persistence key: 1–64 of `[A-Za-z0-9._-]` (04 §3.1).
pub(crate) fn persistence_key_ok(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The items of a list literal, plain or with expression items.
fn literal_items(value: &Value) -> &[Value] {
    match value {
        Value::List(items) => items,
        Value::Expr(node) => match &**node {
            Node::List { items } => items,
            _ => &[],
        },
        _ => &[],
    }
}

/// The entries of a record literal, plain or with expression values.
fn literal_entries(value: &Value) -> Option<&[(Rc<str>, Value)]> {
    match value {
        Value::Record(record) => Some(record.entries()),
        Value::Expr(node) => match &**node {
            Node::Record { entries } => Some(entries),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a parameter's written type is optional (03 §4.1 item 5): `T?`,
/// `any`, or a type that lowers to an optional one. A type that lowers to
/// `any` only because a name in it is not resolved is not known to be
/// optional (05 §15.9, 10 §2.5 item 4).
fn written_optional(node: &Value, ty: &Type) -> bool {
    let node = match node.as_node() {
        Some(Node::TBind { ty }) => ty,
        _ => node,
    };
    match node.as_node() {
        Some(Node::TOptional { .. }) => true,
        Some(Node::TBuiltin { name, args }) if &**name == "any" && args.is_empty() => true,
        _ => ty.is_optional() && *ty != Type::Any,
    }
}

/// `bind` wraps no `thing`, `source`, `handle`, `file` or `expr` (03 §4.3).
fn bind_allowed(checker: &Checker<'_>, ty: &Type, depth: u32) -> bool {
    if depth > 32 {
        return true;
    }
    match ty {
        Type::Thing | Type::Source(_) | Type::Handle(_) | Type::File | Type::Expr => false,
        Type::List(i) | Type::Map(i) | Type::Optional(i) => bind_allowed(checker, i, depth + 1),
        Type::Record(fields) => fields.iter().all(|f| bind_allowed(checker, &f.ty, depth + 1)),
        Type::Union(members) => members.iter().all(|m| bind_allowed(checker, m, depth + 1)),
        Type::Named(_) => bind_allowed(checker, &checker.expand(ty), depth + 1),
        _ => true,
    }
}

#[cfg(test)]
thread_local! {
    static LOCAL_TYPE_EXPANSIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A `state.local` type holds no `source` and no non-optional `thing`
/// anywhere (05 §3.4).
fn local_type_ok(checker: &Checker<'_>, ty: &Type, _top: bool, depth: u32) -> bool {
    fn walk(
        checker: &Checker<'_>,
        ty: &Type,
        depth: u32,
        memo: &mut BTreeMap<(TypeName, u32), bool>,
    ) -> bool {
        if depth > 32 {
            return true;
        }
        match ty {
            Type::Source(_) | Type::Thing => false,
            Type::Optional(inner) if **inner == Type::Thing => true,
            Type::List(i) | Type::Map(i) | Type::Optional(i) => walk(checker, i, depth + 1, memo),
            Type::Record(fields) => fields.iter().all(|f| walk(checker, &f.ty, depth + 1, memo)),
            Type::Union(members) => members.iter().all(|m| walk(checker, m, depth + 1, memo)),
            Type::Named(name) => {
                // Keep the depth in the key: recursive types use the same
                // depth bound, but shared branches need not repeat the walk.
                let key = (name.clone(), depth);
                if let Some(found) = memo.get(&key) {
                    return *found;
                }
                #[cfg(test)]
                LOCAL_TYPE_EXPANSIONS.with(|n| n.set(n.get() + 1));
                let found = walk(checker, &checker.expand(ty), depth + 1, memo);
                memo.insert(key, found);
                found
            }
            _ => true,
        }
    }
    walk(checker, ty, depth, &mut BTreeMap::new())
}

#[cfg(test)]
#[test]
fn shared_local_types_are_checked_once_at_each_depth() {
    let mut types = super::env::PackageTypes::new();
    let mut ty = Type::Number;
    for index in 0..9 {
        let name = format!("Layer{index}");
        types.insert_local(&name, None, Type::record([("a".into(), ty.clone()), ("b".into(), ty)]));
        ty = Type::Named(TypeName::local(&name));
    }
    let text = super::locate::TextMap::empty();
    let checker = Checker::new(None, &types, &text);
    LOCAL_TYPE_EXPANSIONS.with(|n| n.set(0));
    assert!(local_type_ok(&checker, &ty, true, 0));
    assert_eq!(LOCAL_TYPE_EXPANSIONS.with(std::cell::Cell::get), 9);
    assert!(!local_type_ok(&checker, &Type::Source(Box::new(Type::Number)), true, 0));
    assert!(!local_type_ok(&checker, &Type::Thing, true, 0));
    assert!(local_type_ok(&checker, &Type::optional(Type::Thing), true, 0));
}
