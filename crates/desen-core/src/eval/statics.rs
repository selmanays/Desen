//! What the evaluator takes from the checker's static types.
//!
//! A runtime value does not carry its static type, and a few meanings
//! depend on it: a test of type `any` casts its value to boolean (05 §8.4
//! item 2, §12 item 2), `a ?? b` with `a: any` casts a present `a` to the
//! type of `b` (§12 item 3), a call runs the overload the checker chose
//! (§14.2 item 3), `sum` of an empty list is the zero value of its `N`
//! (§15.4), and `put`, `merge` and `delete-at` walk the record type of
//! their value (§15.8). The checker records such facts by the address of
//! the node they belong to (`Statics`), the compiled program carries its
//! package's table and the runtime hands it to the evaluator through
//! `Env::statics`. The checker's own constant calls read the table it is
//! filling.
//!
//! A value no checker typed has no facts: its tests test presence, its
//! `??` keeps a present left side as it is, each overloaded function takes
//! the first form its runtime arguments fit and `put`, `merge` and
//! `delete-at` treat records as maps.

use std::collections::BTreeMap;

use crate::syntax::node::Node;
use crate::syntax::span_addr;
use crate::types::Type;
use crate::value::Value;

/// The static facts of one expression node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeStatics {
    /// `copy` whose operand may be a handle, requiring deferred shell copy.
    pub copy_handle: bool,
    /// A test position (05 §8.4) whose type is `any`.
    pub any_test: bool,
    /// For `a ?? b` with `a: any` and `b` of another type: the type of
    /// `b`, which a present `a` is cast to (05 §12 item 3).
    pub coalesce: Option<Type>,
    /// For a function call: the form the checker chose and its result.
    pub call: Option<CallStatics>,
}

impl NodeStatics {
    /// About how many heap bytes the facts hold below themselves: the
    /// types they keep.
    fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        let NodeStatics { copy_handle: _, any_test: _, coalesce, call } = self;
        coalesce.as_ref().map_or(0, |ty| ty.heap_bytes(seen, count))
            + call.as_ref().map_or(0, |call| call.result.heap_bytes(seen, count))
    }
}

/// What the checker chose for a function call.
#[derive(Debug, Clone, PartialEq)]
pub struct CallStatics {
    /// The index of the chosen overload in the function's signature
    /// (05 §14.2 item 3).
    pub form: usize,
    /// The call's result type with the form's type variables bound; `any`
    /// for one no argument bound.
    pub result: Type,
}

/// Static facts by the address of their node. Each entry holds its node's
/// value, so an address stays that node's for as long as the table lives.
#[derive(Debug, Clone, Default)]
pub struct Statics {
    nodes: BTreeMap<usize, (Value, NodeStatics)>,
}

impl Statics {
    /// About how many heap bytes the facts hold, each shared part once in
    /// `seen`.
    pub(crate) fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        count.map(self.nodes.len(), std::mem::size_of::<usize>(), std::mem::size_of::<(Value, NodeStatics)>())
            + self
                .nodes
                .values()
                .map(|(node, statics)| node.bytes(seen, count) + statics.heap_bytes(seen, count))
                .sum::<usize>()
    }

    /// Each fact with the address of its node.
    #[cfg(test)]
    pub(crate) fn addresses(&self) -> impl Iterator<Item = (usize, &NodeStatics)> {
        self.nodes.iter().map(|(address, (_, statics))| (*address, statics))
    }

    /// The facts of the node at `address`.
    #[cfg(test)]
    pub(crate) fn at(&self, address: usize) -> Option<&NodeStatics> {
        self.nodes.get(&address).map(|(_, statics)| statics)
    }

    /// Whether both tables hold the same facts on the same nodes.
    #[cfg(test)]
    pub(crate) fn same_facts(&self, other: &Statics) -> bool {
        self.nodes.len() == other.nodes.len()
            && self.addresses().all(|(address, facts)| other.at(address) == Some(facts))
    }

    /// The facts of `node`.
    pub fn get(&self, node: &Node) -> Option<&NodeStatics> {
        self.nodes.get(&span_addr(node)).map(|(_, statics)| statics)
    }

    /// The facts of the node `value` holds, added when it has none yet;
    /// `None` for a plain value.
    pub fn entry(&mut self, value: &Value) -> Option<&mut NodeStatics> {
        let node = value.as_node()?;
        let (_, statics) =
            self.nodes.entry(span_addr(node)).or_insert_with(|| (value.clone(), NodeStatics::default()));
        Some(statics)
    }

    /// Adds another table's facts: those of another package's nodes.
    pub fn extend(&mut self, other: Statics) {
        self.nodes.extend(other.nodes);
    }

    /// The facts already recorded for the node `value` holds.
    pub fn recorded(&mut self, value: &Value) -> Option<&mut NodeStatics> {
        let node = value.as_node()?;
        self.nodes.get_mut(&span_addr(node)).map(|(_, statics)| statics)
    }
}
