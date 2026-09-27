//! What the evaluator takes from the checker's static types.
//!
//! A runtime value does not carry its static type, and a few meanings
//! depend on it: a test of type `any` casts its value to boolean (05 §8.4
//! item 2, §12 item 2), and `a ?? b` with `a: any` casts a present `a` to
//! the type of `b` (§12 item 3). The checker records such facts by the
//! address of the node they belong to (`Statics`), the compiled program
//! carries its package's table and the runtime hands it to the evaluator
//! through `Env::statics`. The checker's own constant calls read the table
//! it is filling. A value no checker typed has no facts: its tests test
//! presence and its `??` keeps a present left side as it is.

use std::collections::BTreeMap;

use crate::syntax::node::Node;
use crate::syntax::span_addr;
use crate::types::Type;
use crate::value::Value;

/// The static facts of one expression node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeStatics {
    /// A test position (05 §8.4) whose type is `any`.
    pub any_test: bool,
    /// For `a ?? b` with `a: any` and `b` of another type: the type of
    /// `b`, which a present `a` is cast to (05 §12 item 3).
    pub coalesce: Option<Type>,
}

/// Static facts by the address of their node. Each entry holds its node's
/// value, so an address stays that node's for as long as the table lives.
#[derive(Debug, Default)]
pub struct Statics {
    nodes: BTreeMap<usize, (Value, NodeStatics)>,
}

impl Statics {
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

    /// The facts already recorded for the node `value` holds.
    pub fn recorded(&mut self, value: &Value) -> Option<&mut NodeStatics> {
        let node = value.as_node()?;
        self.nodes.get_mut(&span_addr(node)).map(|(_, statics)| statics)
    }
}
