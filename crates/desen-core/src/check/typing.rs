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

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{Checker, Site};
use crate::eval::{CallStatics, Statics};
use crate::syntax::span_addr;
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

/// The static facts `type_package` records.
#[derive(Debug, Default)]
pub struct Typing {
    each: BTreeMap<String, EachKey>,
    /// The conditions of `logic.when` keys: source identity and key.
    conditions: BTreeMap<(String, String), Value>,
    /// Capability readouts resolved through thing receivers, by node address.
    readouts: BTreeMap<usize, (Value, Vec<&'static str>)>,
    statics: Statics,
    source_writes: BTreeMap<usize, Value>,
}

impl Typing {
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

    pub(crate) fn readouts(&self, value: &Value) -> &[&'static str] {
        value
            .as_node()
            .and_then(|node| self.readouts.get(&span_addr(node)))
            .map_or(&[], |(_, paths)| paths.as_slice())
    }

    pub(crate) fn source_write(&self, value: &Value) -> bool {
        value.as_node().is_some_and(|node| self.source_writes.contains_key(&span_addr(node)))
    }

    /// The facts about the package's expression nodes.
    pub fn into_statics(self) -> Statics {
        self.statics
    }
}

impl Checker<'_> {
    pub(crate) fn record_source_write(&mut self, value: &Value) {
        if let Some(typing) = &mut self.typing
            && let Some(node) = value.as_node()
        {
            typing.source_writes.insert(span_addr(node), value.clone());
        }
    }

    pub(crate) fn record_readout(&mut self, value: &Value, path: &'static str) {
        let Some(typing) = &mut self.typing else { return };
        let Some(node) = value.as_node() else { return };
        let (_, paths) =
            typing.readouts.entry(span_addr(node)).or_insert_with(|| (value.clone(), Vec::new()));
        if !paths.contains(&path) {
            paths.push(path);
        }
    }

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
        if let Some(typing) = &mut self.typing {
            typing.each.insert(path, key);
        }
    }

    /// Records whether a test position has the type `any`. A node typed
    /// again, quietly or not, is typed in the same context, so the last
    /// record stands.
    pub(crate) fn record_test(&mut self, test: &Value, any: bool) {
        if any {
            if let Some(statics) = self.statics.entry(test) {
                statics.any_test = true;
            }
        } else if let Some(statics) = self.statics.recorded(test) {
            statics.any_test = false;
        }
    }

    /// Records the type a present left side of `a ?? b` is cast to, when
    /// `a` has type `any` (05 §12 item 3): `b`'s, unless it is `any` too.
    pub(crate) fn record_coalesce(&mut self, at: &Value, cast: Option<Type>) {
        match cast {
            Some(ty) => {
                if let Some(statics) = self.statics.entry(at) {
                    statics.coalesce = Some(ty);
                }
            }
            None => {
                if let Some(statics) = self.statics.recorded(at) {
                    statics.coalesce = None;
                }
            }
        }
    }

    /// Records the form a function call takes and its result type, or that
    /// no form takes it.
    pub(crate) fn record_call(&mut self, at: &Value, call: Option<CallStatics>) {
        match call {
            Some(call) => {
                if let Some(statics) = self.statics.entry(at) {
                    statics.call = Some(call);
                }
            }
            None => {
                if let Some(statics) = self.statics.recorded(at) {
                    statics.call = None;
                }
            }
        }
    }

    /// Records the condition of the `logic.when` key `key` of `site`.
    pub(crate) fn record_condition(&mut self, site: Site, key: &str, condition: &Value) {
        if self.typing.is_none() {
            return;
        }
        let Some(identity) = self.site_path(site) else { return };
        if let Some(typing) = &mut self.typing {
            typing.conditions.insert((identity, key.to_string()), condition.clone());
        }
    }

    /// The typing of a finished walk, with the facts it recorded.
    pub(crate) fn take_typing(&mut self) -> Typing {
        let mut typing = self.typing.take().unwrap_or_default();
        typing.statics = std::mem::take(&mut self.statics);
        typing
    }
}
