//! A bounded index of the latest revision at each layout slot. A branch
//! whose maximum is not newer than a reader's mark is skipped as a whole.

use super::tree::NodeId;

#[derive(Debug, Clone, Default)]
pub(super) struct RevisionIndex {
    leaves: usize,
    maxima: Vec<u64>,
}

impl RevisionIndex {
    #[cfg(test)]
    pub(super) fn retained_heap_bytes(&self) -> usize {
        let RevisionIndex { leaves: _, maxima } = self;
        maxima.capacity() * std::mem::size_of::<u64>()
    }

    pub fn reserve(&mut self, capacity: usize) {
        if capacity <= self.leaves {
            return;
        }
        let leaves = capacity.next_power_of_two();
        let mut maxima = vec![0; leaves * 2];
        if self.leaves != 0 {
            maxima[leaves..leaves + self.leaves].copy_from_slice(&self.maxima[self.leaves..self.leaves * 2]);
        }
        for index in (1..leaves).rev() {
            maxima[index] = maxima[index * 2].max(maxima[index * 2 + 1]);
        }
        self.leaves = leaves;
        self.maxima = maxima;
    }

    pub fn set(&mut self, id: NodeId, revision: u64) {
        let mut at = self.leaves + id as usize;
        let Some(slot) = self.maxima.get_mut(at) else { return };
        *slot = revision;
        while at > 1 {
            at /= 2;
            self.maxima[at] = self.maxima[at * 2].max(self.maxima[at * 2 + 1]);
        }
    }

    pub fn clear(&mut self) {
        self.maxima.fill(0);
    }

    /// Visits changed slots in increasing id order, including removed
    /// slots. Storage is bounded by allocated slot capacity, not edits.
    pub fn after(&self, revision: u64, mut visit: impl FnMut(NodeId)) {
        if self.leaves != 0 {
            self.visit(1, revision, &mut visit);
        }
    }

    fn visit(&self, at: usize, revision: u64, visit: &mut impl FnMut(NodeId)) {
        if self.maxima.get(at).is_none_or(|&maximum| maximum <= revision) {
            return;
        }
        if at >= self.leaves {
            visit((at - self.leaves) as NodeId);
        } else {
            self.visit(at * 2, revision, visit);
            self.visit(at * 2 + 1, revision, visit);
        }
    }
}
