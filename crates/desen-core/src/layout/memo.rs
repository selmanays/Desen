//! What the solver computes for a node under a key, kept until the layout
//! ends, so no input is solved twice however many inputs a node sees.

use super::tree::NodeId;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

/// Values by node and key for one layout. Nothing is evicted: a bounded
/// store would drop some inputs and solve their subtrees again, and that
/// compounds with depth.
#[derive(Debug)]
pub(super) struct Memo<K, V> {
    values: HashMap<(NodeId, u32, K), V, BuildHasherDefault<WordHasher>>,
    /// Per node: the epoch its values are stored under; `forget` moves it on
    /// so the earlier values no longer match.
    epochs: Vec<u32>,
    /// Holds nothing, so every input is solved again: the plain reference
    /// the tests compare the solver with.
    #[cfg(test)]
    pub bypass: bool,
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo {
            values: HashMap::default(),
            epochs: Vec::new(),
            #[cfg(test)]
            bypass: false,
        }
    }
}

impl<K: Hash + Eq, V: Copy> Memo<K, V> {
    /// Forgets every value, for a tree whose ids are below `capacity`.
    pub fn reset(&mut self, capacity: usize) {
        self.values.clear();
        self.epochs.clear();
        self.epochs.resize(capacity, 0);
    }

    pub fn get(&self, id: NodeId, key: K) -> Option<V> {
        #[cfg(test)]
        if self.bypass {
            return None;
        }
        let epoch = *self.epochs.get(id as usize)?;
        self.values.get(&(id, epoch, key)).copied()
    }

    pub fn put(&mut self, id: NodeId, key: K, value: V) {
        if let Some(&epoch) = self.epochs.get(id as usize) {
            self.values.insert((id, epoch, key), value);
        }
    }

    /// Forgets the values of `id`.
    pub fn forget(&mut self, id: NodeId) {
        if let Some(epoch) = self.epochs.get_mut(id as usize) {
            *epoch = epoch.wrapping_add(1);
        }
    }
}

/// A fast hash for keys made of whole words, node ids and the bits of
/// sizes: each word is multiplied in and folded, and MurmurHash3's
/// finalizer spreads every bit into the low bits a table indexes by.
#[derive(Debug, Default, Clone, Copy)]
struct WordHasher(u64);

impl WordHasher {
    fn add(&mut self, word: u64) {
        let mixed = (self.0 ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

impl Hasher for WordHasher {
    fn finish(&self) -> u64 {
        let mut h = self.0;
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^= h >> 33;
        h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        h ^ (h >> 33)
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            if let Some(head) = word.get_mut(..chunk.len()) {
                head.copy_from_slice(chunk);
            }
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
}
