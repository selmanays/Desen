//! The layout input tree: an arena of nodes addressed by caller-chosen `u32`
//! ids (the runtime uses its thing indices), so per-node layout state
//! survives from one layout to the next.

use std::sync::Arc;

use super::index::RevisionIndex;
use super::style::Style;

pub type NodeId = u32;

/// The largest id the arena accepts; ids index flat arrays.
pub const MAX_NODE_ID: NodeId = (1 << 24) - 1;

/// The deepest a node can be: a root is at depth 0 and a child one deeper
/// than its parent. The solver recurses once per level, with up to about
/// 2.5 KiB of stack each in a debug build, so a tree this deep lays out on
/// a 1 MiB WebAssembly stack. It is THING_DEPTH (spec 07 §8.7, §16), so
/// every thing tree fits.
pub const MAX_DEPTH: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeError {
    /// The id is above [`MAX_NODE_ID`].
    IdTooLarge(NodeId),
    /// The id is already in the tree.
    Occupied(NodeId),
    /// The id is not in the tree.
    Missing(NodeId),
    /// A reorder list is not a permutation of the current children.
    NotAPermutation,
    /// The move would put this node beneath itself.
    Cycle(NodeId),
    /// The id would be deeper than [`MAX_DEPTH`].
    TooDeep(NodeId),
}

#[derive(Debug, Clone)]
struct NodeData {
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    style: Style,
    /// 0 for a root; maintained when a subtree moves.
    depth: u32,
    /// Changes whenever the slot is filled again, so layout state of a
    /// removed thing never leaks to a new one with the same id.
    generation: u32,
    revision: u64,
    children_revision: u64,
    order_revision: u64,
    projected_order: bool,
}

/// A forest: screen and layer roots, each laid out in the viewport (L13).
/// Insertions and structural moves validate cycles and [`MAX_DEPTH`]
/// before changing the forest.
#[derive(Debug, Default)]
pub struct LayoutTree {
    slots: Vec<Option<NodeData>>,
    roots: Vec<NodeId>,
    next_generation: u32,
    revision: u64,
    /// A real ownership token: independent trees and diverging clones
    /// cannot reuse another tree's synchronization mark.
    identity: Arc<()>,
    changes: RevisionIndex,
}

impl Clone for LayoutTree {
    fn clone(&self) -> Self {
        LayoutTree {
            slots: self.slots.clone(),
            roots: self.roots.clone(),
            next_generation: self.next_generation,
            revision: self.revision,
            identity: Arc::new(()),
            changes: self.changes.clone(),
        }
    }
}

impl LayoutTree {
    /// Heap capacities owned by the layout input tree. Shared tracking
    /// tokens use native Count bounds with the caller's deduplication set.
    #[cfg(test)]
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        let LayoutTree { slots, roots, next_generation: _, revision: _, identity, changes } = self;
        let nodes = slots
            .iter()
            .flatten()
            .map(|node| {
                let NodeData {
                    parent: _,
                    children,
                    style,
                    depth: _,
                    generation: _,
                    revision: _,
                    children_revision: _,
                    order_revision: _,
                    projected_order: _,
                } = node;
                children.capacity() * std::mem::size_of::<NodeId>() + style.retained_heap_bytes()
            })
            .sum::<usize>();
        // BASE has no shared tracking token; the parameters are genuine
        // observer inputs and unused there, rather than fabricated bytes.
        let _ = (count, &seen);
        slots.capacity() * std::mem::size_of::<Option<NodeData>>()
            + roots.capacity() * std::mem::size_of::<NodeId>()
            + nodes
            + changes.retained_heap_bytes()
            + count
                .shared(
                    std::sync::Arc::as_ptr(identity) as usize,
                    std::sync::Arc::strong_count(identity),
                    2 * std::mem::size_of::<usize>(),
                    seen,
                )
                .unwrap_or(0)
    }

    pub fn new() -> Self {
        LayoutTree::default()
    }

    /// Adds a root after the existing ones.
    pub fn insert_root(&mut self, id: NodeId, style: Style) -> Result<(), TreeError> {
        self.fill(id, None, 0, style)?;
        self.roots.push(id);
        Ok(())
    }

    /// Adds `id` as the last child of `parent`.
    pub fn insert_child(&mut self, parent: NodeId, id: NodeId, style: Style) -> Result<(), TreeError> {
        let Some(depth) = self.node(parent).map(|n| n.depth + 1) else {
            return Err(TreeError::Missing(parent));
        };
        if depth > MAX_DEPTH {
            return Err(TreeError::TooDeep(id));
        }
        self.fill(id, Some(parent), depth, style)?;
        if let Some(Some(data)) = self.slots.get_mut(parent as usize) {
            data.children.push(id);
        }
        self.invalidate_measurement(parent);
        if let Some(Some(node)) = self.slots.get_mut(parent as usize) {
            node.order_revision = self.revision;
        }
        Ok(())
    }

    fn fill(
        &mut self,
        id: NodeId,
        parent: Option<NodeId>,
        depth: u32,
        style: Style,
    ) -> Result<(), TreeError> {
        if id > MAX_NODE_ID {
            return Err(TreeError::IdTooLarge(id));
        }
        if self.contains(id) {
            return Err(TreeError::Occupied(id));
        }
        let index = id as usize;
        if self.slots.len() <= index {
            self.slots.resize_with(index + 1, || None);
        }
        self.changes.reserve(self.slots.len());
        self.next_generation = self.next_generation.wrapping_add(1);
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = Some(NodeData {
                parent,
                children: Vec::new(),
                style,
                depth,
                generation: self.next_generation,
                revision: self.revision.wrapping_add(1),
                children_revision: self.revision.wrapping_add(1),
                order_revision: self.revision.wrapping_add(1),
                projected_order: false,
            });
        }
        self.invalidate_measurement(id);
        Ok(())
    }

    /// Removes `id` and its whole subtree.
    pub fn remove(&mut self, id: NodeId) -> Result<(), TreeError> {
        let Some(parent) = self.node(id).map(|n| n.parent) else { return Err(TreeError::Missing(id)) };
        match parent {
            Some(p) => {
                if let Some(Some(data)) = self.slots.get_mut(p as usize) {
                    data.children.retain(|c| *c != id);
                }
            }
            None => self.roots.retain(|r| *r != id),
        }
        if let Some(parent) = parent {
            self.invalidate_measurement(parent);
            if let Some(Some(node)) = self.slots.get_mut(parent as usize) {
                node.children_revision = self.revision;
                node.order_revision = self.revision;
            }
        } else {
            self.advance_revision();
        }
        let revision = self.revision;
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            if let Some(slot) = self.slots.get_mut(next as usize)
                && let Some(data) = slot.take()
            {
                stack.extend(data.children);
                self.changes.set(next, revision);
            }
        }
        Ok(())
    }

    /// Replaces the child order of `parent`; `order` must hold exactly the
    /// current children.
    pub fn reorder_children(&mut self, parent: NodeId, order: &[NodeId]) -> Result<(), TreeError> {
        let Some(Some(data)) = self.slots.get_mut(parent as usize) else {
            return Err(TreeError::Missing(parent));
        };
        let mut current = data.children.clone();
        let mut wanted = order.to_vec();
        current.sort_unstable();
        wanted.sort_unstable();
        if current != wanted {
            return Err(TreeError::NotAPermutation);
        }
        data.children = order.to_vec();
        self.invalidate_measurement(parent);
        if let Some(Some(node)) = self.slots.get_mut(parent as usize) {
            node.children_revision = self.revision;
            node.order_revision = self.revision;
        }
        Ok(())
    }

    /// Interaction-owned physical order, without changing any authored style.
    pub(crate) fn project_children(&mut self, parent: NodeId, order: &[NodeId]) -> Result<(), TreeError> {
        if self.children(parent) != order {
            self.reorder_children(parent, order)?;
        }
        let Some(Some(node)) = self.slots.get_mut(parent as usize) else {
            return Err(TreeError::Missing(parent));
        };
        let changed = !node.projected_order;
        node.projected_order = true;
        if changed {
            self.invalidate_measurement(parent);
        }
        Ok(())
    }

    pub(crate) fn clear_projected_order(&mut self, parent: NodeId) {
        let changed = self
            .slots
            .get_mut(parent as usize)
            .and_then(Option::as_mut)
            .is_some_and(|node| std::mem::replace(&mut node.projected_order, false));
        if changed {
            self.invalidate_measurement(parent);
        }
    }

    pub(crate) fn projected_order(&self, parent: NodeId) -> bool {
        self.node(parent).is_some_and(|node| node.projected_order)
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.node(id).is_some()
    }

    pub fn style(&self, id: NodeId) -> Option<&Style> {
        self.node(id).map(|n| &n.style)
    }

    pub fn style_mut(&mut self, id: NodeId) -> Option<&mut Style> {
        self.invalidate_measurement(id);
        self.slots.get_mut(id as usize).and_then(|s| s.as_mut()).map(|n| &mut n.style)
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(|n| n.parent)
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        self.node(id).map_or(&[], |n| n.children.as_slice())
    }

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    /// One more than the largest id slot in use.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn generation(&self, id: NodeId) -> Option<u32> {
        self.node(id).map(|n| n.generation)
    }

    /// Content measurement changed independently of the node's style.
    pub fn invalidate_measurement(&mut self, id: NodeId) {
        self.advance_revision();
        let mut at = Some(id);
        let mut descendant_changed = false;
        while let Some(node) = at {
            let Some(Some(data)) = self.slots.get_mut(node as usize) else { break };
            data.revision = self.revision;
            if descendant_changed {
                data.children_revision = self.revision;
            }
            at = data.parent;
            descendant_changed = true;
            self.changes.set(node, self.revision);
        }
    }

    fn advance_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        if self.revision != 0 {
            return;
        }
        // A wrapped clock starts a new tracking epoch. Every old reader
        // must see every allocated slot, including removed ones.
        self.identity = Arc::new(());
        self.revision = 1;
        self.changes.clear();
        for index in 0..self.slots.len() {
            self.changes.set(index as NodeId, self.revision);
        }
    }

    pub(super) fn identity(&self) -> &Arc<()> {
        &self.identity
    }

    pub(super) fn change_mark(&self) -> u64 {
        self.revision
    }

    pub(super) fn changed_after(&self, mark: u64, visit: impl FnMut(NodeId)) {
        self.changes.after(mark, visit);
    }

    pub(super) fn children_revision(&self, id: NodeId) -> u64 {
        self.node(id).map_or(0, |node| node.children_revision)
    }

    pub(super) fn order_revision(&self, id: NodeId) -> u64 {
        self.node(id).map_or(0, |node| node.order_revision)
    }

    pub(crate) fn revision(&self, id: NodeId) -> u64 {
        self.node(id).map_or(0, |node| node.revision)
    }

    fn node(&self, id: NodeId) -> Option<&NodeData> {
        self.slots.get(id as usize).and_then(|s| s.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_removes_subtrees() {
        let mut tree = LayoutTree::new();
        tree.insert_root(0, Style::default()).unwrap();
        tree.insert_child(0, 1, Style::default()).unwrap();
        tree.insert_child(1, 2, Style::default()).unwrap();
        tree.insert_child(0, 3, Style::default()).unwrap();
        assert_eq!(tree.children(0), &[1, 3]);
        assert_eq!(tree.insert_child(0, 2, Style::default()), Err(TreeError::Occupied(2)));
        assert_eq!(tree.insert_child(9, 4, Style::default()), Err(TreeError::Missing(9)));
        tree.remove(1).unwrap();
        assert_eq!(tree.children(0), &[3]);
        assert!(!tree.contains(2));
        assert_eq!(tree.remove(2), Err(TreeError::Missing(2)));
    }

    #[test]
    fn reuse_of_an_id_changes_its_generation() {
        let mut tree = LayoutTree::new();
        tree.insert_root(5, Style::default()).unwrap();
        let first = tree.generation(5);
        tree.remove(5).unwrap();
        tree.insert_root(5, Style::default()).unwrap();
        assert_ne!(first, tree.generation(5));
        assert_eq!(tree.roots(), &[5]);
    }

    #[test]
    fn reorder_requires_a_permutation() {
        let mut tree = LayoutTree::new();
        tree.insert_root(0, Style::default()).unwrap();
        tree.insert_child(0, 1, Style::default()).unwrap();
        tree.insert_child(0, 2, Style::default()).unwrap();
        assert_eq!(tree.reorder_children(0, &[1]), Err(TreeError::NotAPermutation));
        tree.reorder_children(0, &[2, 1]).unwrap();
        assert_eq!(tree.children(0), &[2, 1]);
    }

    #[test]
    fn rejects_nodes_deeper_than_the_limit() {
        let mut tree = LayoutTree::new();
        tree.insert_root(0, Style::default()).unwrap();
        for id in 1..=MAX_DEPTH {
            tree.insert_child(id - 1, id, Style::default()).unwrap();
        }
        let deeper = MAX_DEPTH + 1;
        assert_eq!(tree.insert_child(MAX_DEPTH, deeper, Style::default()), Err(TreeError::TooDeep(deeper)));
        assert!(!tree.contains(deeper));
        assert!(tree.children(MAX_DEPTH).is_empty());
        // A sibling at the limit still enters.
        tree.insert_child(MAX_DEPTH - 1, deeper, Style::default()).unwrap();
        assert_eq!(tree.parent(deeper), Some(MAX_DEPTH - 1));
    }

    #[test]
    fn rejects_huge_ids() {
        let mut tree = LayoutTree::new();
        assert_eq!(tree.insert_root(u32::MAX, Style::default()), Err(TreeError::IdTooLarge(u32::MAX)));
    }
}

impl LayoutTree {
    /// Moves an existing subtree without replacing node identities or styles.
    /// Validation finishes before either ancestry path changes.
    pub fn reparent(&mut self, id: NodeId, parent: Option<NodeId>) -> Result<(), TreeError> {
        let Some(original) = self.node(id) else {
            return Err(TreeError::Missing(id));
        };
        let old_parent = original.parent;
        let old_depth = original.depth;
        if parent == old_parent {
            return Ok(());
        }
        let depth = match parent {
            Some(parent) => self.node(parent).ok_or(TreeError::Missing(parent))?.depth + 1,
            None => 0,
        };
        let mut ancestor = parent;
        while let Some(at) = ancestor {
            if at == id {
                return Err(TreeError::Cycle(id));
            }
            ancestor = self.node(at).ok_or(TreeError::Missing(at))?.parent;
        }
        let mut stack = vec![id];
        let mut moved = Vec::new();
        while let Some(at) = stack.pop() {
            let node = self.node(at).ok_or(TreeError::Missing(at))?;
            let next = depth + (node.depth - old_depth);
            if next > MAX_DEPTH {
                return Err(TreeError::TooDeep(at));
            }
            moved.push((at, next));
            stack.extend(node.children.iter().copied());
        }
        match old_parent {
            Some(parent) => {
                if let Some(Some(data)) = self.slots.get_mut(parent as usize) {
                    data.children.retain(|child| *child != id);
                }
            }
            None => self.roots.retain(|root| *root != id),
        }
        match parent {
            Some(parent) => {
                if let Some(Some(data)) = self.slots.get_mut(parent as usize) {
                    data.children.push(id);
                }
            }
            None => self.roots.push(id),
        }
        if let Some(Some(node)) = self.slots.get_mut(id as usize) {
            node.parent = parent;
        }
        for (at, depth) in moved {
            if let Some(Some(node)) = self.slots.get_mut(at as usize) {
                node.depth = depth;
            }
        }
        // Relative descendant geometry and styles are unchanged. Dirty the
        // moved root and the two actual containing paths, never all slots.
        if let Some(parent) = old_parent {
            self.invalidate_measurement(parent);
            if let Some(Some(node)) = self.slots.get_mut(parent as usize) {
                node.children_revision = self.revision;
                node.order_revision = self.revision;
            }
        }
        self.invalidate_measurement(id);
        if let Some(parent) = parent
            && let Some(Some(node)) = self.slots.get_mut(parent as usize)
        {
            node.order_revision = self.revision;
        }
        Ok(())
    }
}

// These inspect the new low-level capability only after the production prefix.
// The old-API Engine motion_slots regressions supply authentic BASE behavior RED.
#[cfg(test)]
mod reparent_tests {
    use super::*;
    #[test]
    fn subtree_moves_keep_generations_and_descendants() {
        let mut tree = LayoutTree::new();
        tree.insert_root(0, Style::default()).unwrap();
        tree.insert_root(1, Style::default()).unwrap();
        tree.insert_child(0, 2, Style::default()).unwrap();
        tree.insert_child(2, 3, Style::default()).unwrap();
        let generations = (tree.generation(2), tree.generation(3));
        tree.reparent(2, Some(1)).unwrap();
        assert_eq!(tree.children(0), []);
        assert_eq!(tree.children(1), [2]);
        assert_eq!(tree.parent(2), Some(1));
        assert_eq!(tree.parent(3), Some(2));
        assert_eq!((tree.generation(2), tree.generation(3)), generations);
        tree.reparent(2, None).unwrap();
        assert_eq!(tree.roots(), [0, 1, 2]);
        assert_eq!(tree.parent(3), Some(2));
        assert_eq!((tree.generation(2), tree.generation(3)), generations);
    }
    #[test]
    fn rejected_cycle_or_depth_does_not_mutate_the_forest() {
        let mut tree = LayoutTree::new();
        tree.insert_root(0, Style::default()).unwrap();
        for id in 1..=MAX_DEPTH {
            tree.insert_child(id - 1, id, Style::default()).unwrap();
        }
        tree.insert_root(1000, Style::default()).unwrap();
        tree.insert_child(1000, 1001, Style::default()).unwrap();
        let roots = tree.roots().to_vec();
        let generations = (tree.generation(0), tree.generation(1000), tree.generation(1001));
        assert_eq!(tree.reparent(0, Some(MAX_DEPTH)), Err(TreeError::Cycle(0)));
        assert_eq!(tree.reparent(1000, Some(MAX_DEPTH)), Err(TreeError::TooDeep(1000)));
        assert_eq!(tree.roots(), roots);
        assert_eq!(tree.parent(1000), None);
        assert_eq!(tree.children(1000), [1001]);
        assert_eq!((tree.generation(0), tree.generation(1000), tree.generation(1001)), generations);
    }
}
