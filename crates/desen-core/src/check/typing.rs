//! What the runtime takes from the checker's static types:
//!
//! - the default key of every `structure.each` line that writes no `key`
//!   (03 §8.3 item 1, 05 §3.3 item 4: it comes from the static element
//!   type);
//! - the facts the evaluator needs about expression nodes
//!   (`eval::statics`), such as a test position of type `any` (05 §8.4
//!   item 2, §12 item 2), the type `a ?? b` casts an `any` left side to
//!   (§12 item 3) or the overload a call takes and its result type
//!   (§14.2 item 3);
//! - the condition of every `logic.when` key as the checker parsed it from
//!   the key, so the program runs the nodes the facts are about.
//!
//! Every walk of the checker records the facts, since its own constant
//! calls read them; `type_package` walks a package the way `check` does, on
//! the package as given (no normal form), and keeps them with the rest.
//! Lines are recorded by their thing's source identity. Independent roots
//! on one page may reuse arena indices. Nodes are recorded by address: the package's nodes are shared
//! through `Rc` by every clone of it, so a program lowered from the same
//! package finds a node again, and the table holds each node's value so
//! the address stays that node's.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::{Checker, Site};
use crate::eval::{CallStatics, Statics};
use crate::types::Type;
use crate::value::Value;

/// The default key of a `structure.each` line that writes no `key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EachKey {
    /// The `key f` field of the named element type.
    Field(Rc<str>),
    /// The item itself (a scalar or symbol element), or a map's key.
    Item,
    /// The element type gives no default key: `any`, or a type that
    /// needs a written `key` (D3302).
    None,
}

/// What a walk records for the runtime, one record at a time: a node's
/// fact, added when `insert` says so or changed only where the node has
/// facts; an `each` line's default key; a `logic.when` condition.
#[derive(Debug, Clone)]
pub(crate) enum Write {
    Fact(Value, bool, Fact),
    Each(String, EachKey),
    Condition((String, String), Value),
    Binding(Value, Option<String>),
    ExampleState((String, String), Option<String>),
    Key((String, String), Vec<Value>),
}

/// One of a node's facts (`NodeStatics`).
#[derive(Debug, Clone)]
pub(crate) enum Fact {
    AnyTest(bool),
    Coalesce(Option<Type>),
    Call(Option<CallStatics>),
    CopyHandle(bool),
}

/// The static facts `type_package` records.
#[derive(Debug, Clone, Default)]
pub struct Typing {
    each: BTreeMap<String, EachKey>,
    parameters: BTreeMap<(String, Rc<str>), Type>,
    /// The conditions of `logic.when` keys: source identity and key.
    conditions: BTreeMap<(String, String), Value>,
    statics: Statics,
    bindings: BTreeMap<usize, (Value, BTreeSet<Option<String>>)>,
    keys: BTreeMap<(String, String), Vec<Value>>,
    example_states: BTreeMap<(String, String), Option<String>>,
}

impl Typing {
    pub(crate) fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        use std::mem::size_of;
        let Self { each, parameters, conditions, statics, bindings, keys, example_states } = self;
        let mut total = statics.heap_bytes(seen, count)
            + count.map(each.len(), size_of::<String>(), size_of::<EachKey>())
            + count.map(parameters.len(), size_of::<(String, Rc<str>)>(), size_of::<Type>())
            + count.map(conditions.len(), size_of::<(String, String)>(), size_of::<Value>())
            + count.map(bindings.len(), size_of::<usize>(), size_of::<(Value, BTreeSet<Option<String>>)>())
            + count.map(keys.len(), size_of::<(String, String)>(), size_of::<Vec<Value>>())
            + count.map(example_states.len(), size_of::<(String, String)>(), size_of::<Option<String>>());
        for (name, key) in each {
            total += name.capacity();
            if let EachKey::Field(field) = key {
                total += count.text(field, seen);
            }
        }
        for ((identity, name), ty) in parameters {
            total += identity.capacity() + count.text(name, seen) + ty.heap_bytes(seen, count);
        }
        for ((identity, key), value) in conditions {
            total += identity.capacity() + key.capacity() + value.bytes(seen, count);
        }
        for (value, owners) in bindings.values() {
            total += value.bytes(seen, count)
                + count.set(owners.len(), size_of::<Option<String>>())
                + owners.iter().flatten().map(String::capacity).sum::<usize>();
        }
        for ((identity, key), values) in keys {
            total += identity.capacity()
                + key.capacity()
                + values.capacity() * size_of::<Value>()
                + values.iter().map(|value| value.bytes(seen, count)).sum::<usize>();
        }
        for ((identity, key), target) in example_states {
            total += identity.capacity() + key.capacity() + target.as_ref().map_or(0, String::capacity);
        }
        total
    }

    pub(crate) fn parameter_type(&self, identity: &str, name: &Rc<str>) -> Option<&Type> {
        self.parameters.get(&(identity.to_string(), name.clone()))
    }

    /// The native checker's target for an example's local-state override.
    pub(crate) fn example_state_target(&self, owner: &str, key: &str) -> Option<&str> {
        self.example_states.get(&(owner.to_string(), key.to_string())).and_then(Option::as_deref)
    }

    pub(crate) fn binding_targets(&self, at: &Value) -> Option<&BTreeSet<Option<String>>> {
        let Value::Expr(node) = at else { return None };
        self.bindings
            .get(&crate::syntax::span_addr::<crate::syntax::node::Node>(node))
            .map(|(_, targets)| targets)
    }

    pub(crate) fn key_values(&self, owner: &str, key: &str) -> Option<&[Value]> {
        self.keys.get(&(owner.to_string(), key.to_string())).map(Vec::as_slice)
    }

    pub(crate) fn statics(&self) -> &Statics {
        &self.statics
    }

    /// Whether `other`, recorded by a check of `other_normal`, holds what
    /// this one recorded for `normal`, occurrence by occurrence: the nodes
    /// of the two normal forms and of their conditions are paired by their
    /// places, and every fact must sit on a node of its own check.
    #[cfg(test)]
    pub(crate) fn same_occurrences(
        &self,
        normal: &crate::syntax::document::Package,
        other: &Typing,
        other_normal: &crate::syntax::document::Package,
    ) -> Result<(), String> {
        if self.example_states != other.example_states {
            return Err("the example state targets differ".to_string());
        }
        if self.each != other.each {
            return Err("the each keys differ".to_string());
        }
        let mut pairs = BTreeMap::new();
        let (ours, theirs) = (package_values(normal), package_values(other_normal));
        if ours.len() != theirs.len() {
            return Err("the normal forms hold different values".to_string());
        }
        for (a, b) in ours.into_iter().zip(theirs) {
            pair(a, b, &mut pairs)?;
        }
        if !self.conditions.keys().eq(other.conditions.keys()) {
            return Err("the conditions differ".to_string());
        }
        for (a, b) in self.conditions.values().zip(other.conditions.values()) {
            pair(a, b, &mut pairs)?;
        }
        if self.statics.addresses().count() != other.statics.addresses().count() {
            return Err("the checks record facts on different numbers of nodes".to_string());
        }
        for (address, facts) in self.statics.addresses() {
            let Some(&paired) = pairs.get(&address) else {
                return Err(format!("a fact {facts:?} sits on a node of no part of its check"));
            };
            if other.statics.at(paired) != Some(facts) {
                return Err(format!("{facts:?} and {:?} differ at one occurrence", other.statics.at(paired)));
            }
        }
        Ok(())
    }

    /// The default key of the `structure.each` line of a thing, by its
    /// canonical source identity.
    pub fn each_key(&self, identity: &str) -> Option<&EachKey> {
        self.each.get(identity)
    }

    /// The condition of the `logic.when` key `key` of a thing, as the
    /// checker parsed and typed it.
    pub fn condition(&self, identity: &str, key: &str) -> Option<&Value> {
        self.conditions.get(&(identity.to_string(), key.to_string()))
    }

    /// The facts about the package's expression nodes.
    pub fn into_statics(self) -> Statics {
        self.statics
    }
}

impl Checker<'_> {
    /// The source identity of a site.
    fn site_path(&self, site: Site) -> Option<String> {
        Some(self.model?.thing(site.tree, site.thing)?.identity.clone())
    }

    /// Records the default key of the `structure.each` line of `site`.
    pub(crate) fn record_each_key(&mut self, site: Site, key: EachKey) {
        if self.typing.is_none() {
            return;
        }
        let Some(path) = self.site_path(site) else { return };
        self.write(Write::Each(path, key));
    }

    /// Records whether a test position has the type `any`. A node typed
    /// again, quietly or not, is typed in the same context, so the last
    /// record stands.
    pub(crate) fn record_test(&mut self, test: &Value, any: bool) {
        self.write(Write::Fact(test.clone(), any, Fact::AnyTest(any)));
    }

    /// Records the type a present left side of `a ?? b` is cast to, when
    /// `a` has type `any` (05 §12 item 3): `b`'s, unless it is `any` too.
    pub(crate) fn record_coalesce(&mut self, at: &Value, cast: Option<Type>) {
        let insert = cast.is_some();
        self.write(Write::Fact(at.clone(), insert, Fact::Coalesce(cast)));
    }

    /// Records the form a function call takes and its result type, or that
    /// no form takes it.
    pub(crate) fn record_call(&mut self, at: &Value, call: Option<CallStatics>) {
        let insert = call.is_some();
        self.write(Write::Fact(at.clone(), insert, Fact::Call(call)));
    }

    /// Persist the result of the existing example path resolver, including an
    /// inactive/unresolved path. Incremental checks replay the same provenance.
    pub(crate) fn record_example_state(&mut self, owner: Site, key: &str, target: Option<(Site, usize)>) {
        if !self.collect_bindings {
            return;
        }
        let Some(owner) = self.site_path(owner) else {
            return;
        };
        let target = target.and_then(|(site, index)| {
            let info = self.model?.thing(site.tree, site.thing)?;
            let entry = info.decls.get(index)?;
            let owner = self.site_path(site)?;
            Some(crate::syntax::identity::entry_identity(
                &crate::syntax::identity::member_identity(&owner, "state.local"),
                &entry.name,
                true,
            ))
        });
        self.write(Write::ExampleState((owner, key.to_string()), target));
    }

    /// Records whether a `copy` operand may be a handle (deferred copy).
    pub(crate) fn record_copy(&mut self, at: &Value, deferred: bool) {
        self.write(Write::Fact(at.clone(), true, Fact::CopyHandle(deferred)));
    }

    /// Records the condition of the `logic.when` key `key` of `site`.
    pub(crate) fn record_condition(&mut self, site: Site, key: &str, condition: &Value) {
        if self.typing.is_none() {
            return;
        }
        let Some(identity) = self.site_path(site) else { return };
        self.write(Write::Condition((identity, key.to_string()), condition.clone()));
    }

    /// Records `write`, and keeps it while a file's walk is recorded.
    fn write(&mut self, write: Write) {
        #[cfg(test)]
        if let Write::Fact(at, _, fact) = &write {
            set_directly(&mut self.direct, at, fact);
        }
        self.replay(std::slice::from_ref(&write));
        if let Some(writes) = &mut self.writes {
            writes.push(write);
        }
    }

    pub(crate) fn record_binding(&mut self, at: &Value, binding: Option<&super::names::Binding>) {
        if !self.collect_bindings {
            return;
        }
        use super::names::Binding;
        let target = match binding {
            Some(Binding::Decl { site, index, .. }) => {
                self.model.and_then(|m| m.thing(site.tree, site.thing)).and_then(|info| {
                    let declaration = info.decls.get(*index)?;
                    let key = match declaration.kind {
                        super::model::DeclKind::Local => "state.local",
                        super::model::DeclKind::Derived => "state.derived",
                        super::model::DeclKind::Source => "data.binding",
                        super::model::DeclKind::Parameter => "structure.parameters",
                    };
                    Some(crate::syntax::identity::entry_identity(
                        &crate::syntax::identity::member_identity(&info.identity, key),
                        &declaration.name,
                        true,
                    ))
                })
            }
            Some(Binding::Alias { site, item }) => {
                self.site_path(*site).map(|path| format!("alias:{path}:{item}"))
            }
            Some(Binding::Local { kind, index }) => Some(format!("local:{kind:?}:{index}")),
            None => None,
        };
        self.write(Write::Binding(at.clone(), target));
    }

    pub(crate) fn record_key_bindings(&mut self, site: Option<Site>, key: &str, form: &super::keys::KeyForm) {
        if !self.collect_bindings {
            return;
        }
        use super::keys::{EventRef, KeyForm};
        let Some(owner) = site.and_then(|site| self.site_path(site)) else { return };
        let args = match form {
            KeyForm::When { condition, changes } => {
                let mut args = vec![condition.clone()];
                if *changes {
                    args.push(Value::symbol("changes"));
                }
                args
            }
            KeyForm::Handle { var, .. } => vec![var.clone()],
            KeyForm::Event { args, .. }
            | KeyForm::Capture(EventRef::Ontology { args, .. })
            | KeyForm::Listen { event: EventRef::Ontology { args, .. }, .. } => args.clone(),
            _ => return,
        };
        self.write(Write::Key((owner, key.into()), args));
    }

    /// Records what a walk recorded, in its order.
    pub(crate) fn replay(&mut self, writes: &[Write]) {
        for write in writes {
            match write {
                Write::ExampleState(key, target) => {
                    if let Some(typing) = &mut self.typing {
                        typing.example_states.insert(key.clone(), target.clone());
                    }
                }
                Write::Binding(at, target) => {
                    if let Some(typing) = &mut self.typing
                        && let Value::Expr(node) = at
                    {
                        let address = crate::syntax::span_addr::<crate::syntax::node::Node>(node);
                        typing
                            .bindings
                            .entry(address)
                            .or_insert_with(|| (at.clone(), BTreeSet::new()))
                            .1
                            .insert(target.clone());
                    }
                }
                Write::Key(key, values) => {
                    if let Some(typing) = &mut self.typing {
                        typing.keys.insert(key.clone(), values.clone());
                    }
                }
                Write::Each(path, key) => {
                    if let Some(typing) = &mut self.typing {
                        typing.each.insert(path.clone(), key.clone());
                    }
                }
                Write::Condition(at, condition) => {
                    if let Some(typing) = &mut self.typing {
                        typing.conditions.insert(at.clone(), condition.clone());
                    }
                }
                Write::Fact(at, insert, fact) => {
                    let statics = if *insert { self.statics.entry(at) } else { self.statics.recorded(at) };
                    if let Some(statics) = statics {
                        match fact {
                            Fact::AnyTest(any) => statics.any_test = *any,
                            Fact::Coalesce(cast) => statics.coalesce = cast.clone(),
                            Fact::Call(call) => statics.call = call.clone(),
                            Fact::CopyHandle(deferred) => statics.copy_handle = *deferred,
                        }
                    }
                }
            }
        }
    }

    /// The typing of a finished walk, with the facts it recorded.
    pub(crate) fn take_typing(&mut self) -> Typing {
        let tracked = self.typing.is_some();
        let mut typing = self.typing.take().unwrap_or_default();
        if tracked {
            let parameters = self
                .model
                .map(|model| {
                    model
                        .trees
                        .iter()
                        .enumerate()
                        .flat_map(|(tree, doc)| {
                            let root = super::Site { tree, thing: doc.root() };
                            model.root_params(tree).unwrap_or(&[]).iter().enumerate().map(
                                move |(index, declaration)| {
                                    (
                                        root,
                                        index,
                                        declaration.name.clone(),
                                        doc.info(doc.root()).map(|info| info.identity.clone()),
                                    )
                                },
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            for (site, index, name, identity) in parameters {
                if let Some(identity) = identity {
                    typing.parameters.insert((identity, name), self.decl_type(site, index));
                }
            }
        }
        typing.statics = std::mem::take(&mut self.statics);
        typing
    }
}

/// Sets a fact the way the checker set each one before walks were kept:
/// a test of type `any`, a cast, a call form and a `copy` operand add the
/// node's facts; the others change only facts the node already has.
#[cfg(test)]
fn set_directly(statics: &mut Statics, at: &Value, fact: &Fact) {
    match fact {
        Fact::AnyTest(true) => statics.entry(at).into_iter().for_each(|s| s.any_test = true),
        Fact::AnyTest(false) => statics.recorded(at).into_iter().for_each(|s| s.any_test = false),
        Fact::Coalesce(Some(ty)) => statics.entry(at).into_iter().for_each(|s| s.coalesce = Some(ty.clone())),
        Fact::Coalesce(None) => statics.recorded(at).into_iter().for_each(|s| s.coalesce = None),
        Fact::Call(Some(call)) => statics.entry(at).into_iter().for_each(|s| s.call = Some(call.clone())),
        Fact::Call(None) => statics.recorded(at).into_iter().for_each(|s| s.call = None),
        Fact::CopyHandle(deferred) => statics.entry(at).into_iter().for_each(|s| s.copy_handle = *deferred),
    }
}

/// The values of `package`'s files, file by file in the package's order.
#[cfg(test)]
fn package_values(package: &crate::syntax::document::Package) -> Vec<&Value> {
    use crate::syntax::source::SourceValues;
    let mut out = Vec::new();
    package.manifest.values(&mut out);
    if let Some(contract) = &package.contract {
        contract.values(&mut out);
    }
    if let Some(types) = &package.types {
        types.values(&mut out);
    }
    package.variables.values().for_each(|collection| collection.values(&mut out));
    package.pages.values().for_each(|page| page.values(&mut out));
    package.templates.values().for_each(|tree| tree.values(&mut out));
    package.samples.values().for_each(|sample| sample.values(&mut out));
    out
}

/// Pairs the nodes of `a` with those at the same places in `b`, by address.
#[cfg(test)]
fn pair(a: &Value, b: &Value, pairs: &mut BTreeMap<usize, usize>) -> Result<(), String> {
    use crate::syntax::span_addr;
    match (a, b) {
        (Value::Expr(x), Value::Expr(y)) => {
            pairs
                .insert(span_addr::<crate::syntax::node::Node>(x), span_addr::<crate::syntax::node::Node>(y));
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            crate::syntax::normal::for_each_child(x, &mut |v| xs.push(v.clone()));
            crate::syntax::normal::for_each_child(y, &mut |v| ys.push(v.clone()));
            if xs.len() != ys.len() {
                return Err(format!("the nodes {a:?} and {b:?} differ"));
            }
            xs.iter().zip(&ys).try_for_each(|(x, y)| pair(x, y, pairs))
        }
        (Value::List(x), Value::List(y)) if x.len() == y.len() => {
            x.iter().zip(y.iter()).try_for_each(|(x, y)| pair(x, y, pairs))
        }
        (Value::Record(x), Value::Record(y)) if x.len() == y.len() => {
            x.iter().zip(y.iter()).try_for_each(|((_, x), (_, y))| pair(x, y, pairs))
        }
        _ if std::mem::discriminant(a) == std::mem::discriminant(b)
            && !matches!(a, Value::List(_) | Value::Record(_)) =>
        {
            Ok(())
        }
        _ => Err(format!("the values {a:?} and {b:?} differ")),
    }
}
