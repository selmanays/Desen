//! What the solver computes for a node under a key, kept until the layout
//! ends, so no input is solved twice however many inputs a node sees.

use super::tree::NodeId;
use crate::base::hash::WordHasher;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash};

/// The values a node keeps in place; most nodes need no more.
const SLOTS: usize = 4;

/// Values by node and key for one layout. A node's first values sit in its
/// slots and the rest spill into a map. Nothing is evicted: a bounded store
/// would drop some inputs and solve their subtrees again, and that
/// compounds with depth.
#[derive(Debug)]
pub(super) struct Memo<K, V> {
    /// The dense arena stores only an optional pointer. Slot payloads are
    /// allocated when an input is actually memoized, never on tree growth.
    nodes: Vec<Option<Box<Slots<K, V>>>>,
    active: Vec<NodeId>,
    spilled: HashMap<(NodeId, u32, K), V, BuildHasherDefault<WordHasher>>,
    /// The current layout's stamp; slots with another one are empty. 0 is
    /// never current.
    stamp: u32,
    /// Holds nothing, so every input is solved again: the plain reference
    /// the tests compare the solver with.
    #[cfg(test)]
    pub bypass: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Slots<K, V> {
    stamp: u32,
    /// Moves on when the node's values are forgotten, so the values it
    /// spilled no longer match.
    epoch: u32,
    len: u8,
    keys: [K; SLOTS],
    values: [V; SLOTS],
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo {
            nodes: Vec::new(),
            active: Vec::new(),
            spilled: HashMap::default(),
            stamp: 0,
            #[cfg(test)]
            bypass: false,
        }
    }
}

impl<K: Hash + Eq + Copy + Default, V: Copy + Default> Memo<K, V> {
    /// Forgets every value, for a tree whose ids are below `capacity`.
    pub fn reset(&mut self, capacity: usize) {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            // Stamps start over, so no slot may keep an old one.
            for &id in &self.active {
                if let Some(node) = self.nodes.get_mut(id as usize).and_then(Option::as_deref_mut) {
                    node.stamp = 0;
                }
            }
            self.stamp = 1;
        }
        if self.nodes.len() < capacity {
            self.nodes.resize_with(capacity, || None);
        }
        self.spilled.clear();
    }

    pub fn get(&self, id: NodeId, key: K) -> Option<V> {
        #[cfg(test)]
        if self.bypass {
            return None;
        }
        let node = self.nodes.get(id as usize)?.as_deref().filter(|n| n.stamp == self.stamp)?;
        let len = usize::from(node.len);
        match node.keys.iter().take(len).position(|k| *k == key) {
            Some(index) => node.values.get(index).copied(),
            None if len < SLOTS => None,
            None => self.spilled.get(&(id, node.epoch, key)).copied(),
        }
    }

    pub fn put(&mut self, id: NodeId, key: K, value: V) {
        #[cfg(test)]
        if self.bypass {
            return;
        }
        let stamp = self.stamp;
        let Some(slot) = self.nodes.get_mut(id as usize) else { return };
        if slot.is_none() {
            *slot = Some(Box::new(Slots::default()));
            self.active.push(id);
        }
        let Some(node) = slot.as_deref_mut() else { return };
        if node.stamp != stamp {
            node.stamp = stamp;
            node.len = 0;
        }
        let len = usize::from(node.len);
        match (node.keys.get_mut(len), node.values.get_mut(len)) {
            (Some(k), Some(v)) => {
                *k = key;
                *v = value;
                node.len += 1;
            }
            _ => {
                self.spilled.insert((id, node.epoch, key), value);
            }
        }
    }

    /// Drops payloads not used by this completed solve. Current payloads
    /// remain reusable until the next solve; no input is evicted while a
    /// solve could ask for it again.
    pub fn finish(&mut self) {
        let nodes = &mut self.nodes;
        let stamp = self.stamp;
        self.active.retain(|&id| {
            let Some(slot) = nodes.get_mut(id as usize) else { return false };
            if slot.as_ref().is_some_and(|node| node.stamp == stamp) {
                true
            } else {
                *slot = None;
                false
            }
        });
    }

    /// Forgets the values of `id`.
    pub fn forget(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id as usize).and_then(Option::as_deref_mut) {
            node.stamp = 0;
            node.epoch = node.epoch.wrapping_add(1);
        }
    }
}

#[cfg(test)]
impl<K, V> Memo<K, V> {
    pub(super) fn active_owner_count(&self) -> usize {
        self.active.len()
    }

    pub(super) fn materialized_slots(&self) -> usize {
        self.nodes.iter().filter(|slot| slot.is_some()).count()
    }

    pub(super) fn retained_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        let Memo { nodes, active, spilled, stamp: _, bypass: _ } = self;
        nodes.capacity() * std::mem::size_of::<Option<Box<Slots<K, V>>>>()
            + nodes.iter().filter(|slot| slot.is_some()).count() * std::mem::size_of::<Slots<K, V>>()
            + active.capacity() * std::mem::size_of::<NodeId>()
            + count.table(spilled.capacity(), std::mem::size_of::<((NodeId, u32, K), V)>())
    }
}
