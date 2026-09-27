//! The layout input tree: an arena of nodes addressed by caller-chosen `u32`
//! ids (the runtime uses its thing indices), so per-node layout state
//! survives from one layout to the next.

use super::style::Style;

pub type NodeId = u32;

/// The largest id the arena accepts; ids index flat arrays.
pub const MAX_NODE_ID: NodeId = (1 << 24) - 1;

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
}

#[derive(Debug, Clone)]
struct NodeData {
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    style: Style,
    /// Changes whenever the slot is filled again, so layout state of a
    /// removed thing never leaks to a new one with the same id.
    generation: u32,
}

/// A forest: screen and layer roots, each laid out in the viewport (L13).
/// Insertion only ever attaches a new id, so the structure is always a
/// forest without cycles.
#[derive(Debug, Clone, Default)]
pub struct LayoutTree {
    slots: Vec<Option<NodeData>>,
    roots: Vec<NodeId>,
    next_generation: u32,
}

impl LayoutTree {
    pub fn new() -> Self {
        LayoutTree::default()
    }

    /// Adds a root after the existing ones.
    pub fn insert_root(&mut self, id: NodeId, style: Style) -> Result<(), TreeError> {
        self.fill(id, None, style)?;
        self.roots.push(id);
        Ok(())
    }

    /// Adds `id` as the last child of `parent`.
    pub fn insert_child(&mut self, parent: NodeId, id: NodeId, style: Style) -> Result<(), TreeError> {
        if !self.contains(parent) {
            return Err(TreeError::Missing(parent));
        }
        self.fill(id, Some(parent), style)?;
        if let Some(Some(data)) = self.slots.get_mut(parent as usize) {
            data.children.push(id);
        }
        Ok(())
    }

    fn fill(&mut self, id: NodeId, parent: Option<NodeId>, style: Style) -> Result<(), TreeError> {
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
        self.next_generation = self.next_generation.wrapping_add(1);
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = Some(NodeData { parent, children: Vec::new(), style, generation: self.next_generation });
        }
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
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            if let Some(slot) = self.slots.get_mut(next as usize)
                && let Some(data) = slot.take()
            {
                stack.extend(data.children);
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
        Ok(())
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.node(id).is_some()
    }

    pub fn style(&self, id: NodeId) -> Option<&Style> {
        self.node(id).map(|n| &n.style)
    }

    pub fn style_mut(&mut self, id: NodeId) -> Option<&mut Style> {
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
    fn rejects_huge_ids() {
        let mut tree = LayoutTree::new();
        assert_eq!(tree.insert_root(u32::MAX, Style::default()), Err(TreeError::IdTooLarge(u32::MAX)));
    }
}
