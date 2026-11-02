//! Cached native topology roles and actual compute/readout frontier.
//! No scalar geometry or source value is invented by this cache.
use super::*;

#[derive(Debug, Default)]
pub(super) struct Frontier {
    pub ready: bool,
    pub paint_mixed_z: BTreeSet<usize>,
    pub full_geometry: bool,
    len: usize,
    pub sources: BTreeSet<usize>,
    pub measurements: BTreeSet<usize>,
    scrollers: BTreeSet<usize>,
    pub active: BTreeSet<usize>,
    pub shown: BTreeSet<ThingId>,
    child_overflow: BTreeMap<usize, (bool, bool)>,
    overflow_counts: BTreeMap<usize, (usize, usize)>,
}

pub(super) fn full_reference() -> bool {
    #[cfg(test)]
    {
        FORCE_FULL_FRONTIER.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}
fn visit(kind: usize) {
    #[cfg(test)]
    frontier_visit(kind);
    #[cfg(not(test))]
    let _ = kind;
}
impl Frontier {
    #[cfg(test)]
    pub fn heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        use std::mem::size_of;
        count.set(self.paint_mixed_z.len(), size_of::<usize>())
            + count.set(self.sources.len(), size_of::<usize>())
            + count.set(self.measurements.len(), size_of::<usize>())
            + count.set(self.scrollers.len(), size_of::<usize>())
            + count.set(self.active.len(), size_of::<usize>())
            + count.set(self.shown.len(), size_of::<ThingId>())
            + count.map(self.child_overflow.len(), size_of::<usize>(), size_of::<(bool, bool)>())
            + count.map(self.overflow_counts.len(), size_of::<usize>(), size_of::<(usize, usize)>())
    }
    pub fn overflow(&self, row: usize) -> (bool, bool) {
        let (x, y) = self.overflow_counts.get(&row).copied().unwrap_or_default();
        (x != 0, y != 0)
    }
    fn contribute(&mut self, row: usize, parent: Option<usize>, next: (bool, bool)) {
        let old = self.child_overflow.get(&row).copied().unwrap_or_default();
        if old == next {
            return;
        }
        if let Some(parent) = parent {
            let count = self.overflow_counts.entry(parent).or_default();
            count.0 = count.0 - usize::from(old.0) + usize::from(next.0);
            count.1 = count.1 - usize::from(old.1) + usize::from(next.1);
            if *count == (0, 0) {
                self.overflow_counts.remove(&parent);
            }
        }
        if next == (false, false) {
            self.child_overflow.remove(&row);
        } else {
            self.child_overflow.insert(row, next);
        }
    }
}
fn add_ancestors(entries: &[Entry], mut row: usize, rows: &mut BTreeSet<usize>) {
    while let Some(entry) = entries.get(row) {
        visit(6);
        if !rows.insert(row) {
            break;
        }
        let Some(parent) = entry.parent else { break };
        row = parent;
    }
}
impl Pipeline {
    pub(super) fn frontier_topology(&mut self) {
        if !self.frontier.ready || self.frontier.len != self.entries.len() {
            self.frontier.scrollers.clear();
            self.frontier.active.clear();
            self.frontier.shown.clear();
            self.frontier.child_overflow.clear();
            self.frontier.overflow_counts.clear();
            for (index, entry) in self.entries.iter().enumerate() {
                visit(7);
                self.frontier.sources.insert(index);
                if entry.facts.scroll.is_some() {
                    self.frontier.scrollers.insert(index);
                }
            }
            self.frontier.len = self.entries.len();
            self.frontier.ready = true;
        }
        for &index in &self.frontier.sources {
            visit(6);
            if self.entries.get(index).is_some_and(|entry| entry.facts.scroll.is_some()) {
                self.frontier.scrollers.insert(index);
            } else {
                self.frontier.scrollers.remove(&index);
            }
        }
    }
    pub(super) fn frontier_scrollers(&self) -> Vec<usize> {
        if full_reference() {
            return (0..self.entries.len()).collect();
        }
        self.frontier
            .scrollers
            .iter()
            .map(|&row| {
                visit(6);
                row
            })
            .collect()
    }
    pub(super) fn frontier_rows(&mut self, targets_complete: bool, update_targets: &[ThingId]) -> Vec<usize> {
        let mut rows = BTreeSet::new();
        let mut full_geometry = std::mem::take(&mut self.frontier.full_geometry);
        // A dormant prefix can move without mutating its backing NodeLayout.
        // Unknown Scenes or real update listeners keep that complete route.
        for &row in &self.frontier.measurements {
            visit(6);
            full_geometry |= !targets_complete || !self.frontier_local_measurement(row);
        }
        self.frontier.measurements.clear();
        if full_reference() || full_geometry {
            for row in 0..self.entries.len() {
                visit(6);
                rows.insert(row);
            }
        } else {
            for &node in self.layout.computed_nodes() {
                visit(6);
                if let Some(slot) = self.slots.get(node as usize)
                    && slot.pass == self.pass
                    && slot.thing.is_some()
                {
                    add_ancestors(&self.entries, slot.index, &mut rows);
                }
            }
            for &row in self.frontier.sources.iter().chain(self.frontier.active.iter()) {
                add_ancestors(&self.entries, row, &mut rows);
            }
        }
        for &thing in update_targets {
            visit(6);
            if let Some(row) = self.position_of(thing) {
                add_ancestors(&self.entries, row, &mut rows);
            }
        }
        self.frontier.sources.clear();
        for &row in &rows {
            visit(6);
            if self.entries.get(row).is_some_and(|entry| self.layout.laid_out_last(&self.tree, entry.node)) {
                self.frontier.active.insert(row);
            } else {
                self.frontier.active.remove(&row);
            }
        }
        rows.into_iter().collect()
    }
    fn frontier_local_measurement(&self, row: usize) -> bool {
        let Some(mut parent) = self.entries.get(row).and_then(|e| e.parent) else { return false };
        let mut certified = false;
        loop {
            visit(6);
            let Some(entry) = self.entries.get(parent) else { return false };
            // An overlapping authored ancestor change is deliberately not
            // certified by a child's otherwise independent measurement.
            if self.frontier.measurements.contains(&parent) {
                return false;
            }
            let Some(old) = self.seen.get(entry.node as usize).copied().flatten() else { return false };
            let Some(now) = self.layout.node(entry.node) else { return false };
            let old_camera = old.scroll.map(|s| (s.offset, s.zoom));
            let new_camera = now.scroll.map(|s| (s.offset, s.zoom));
            if !now.seen
                || old.culled != now.culled
                || old.frame != now.frame
                || old.content != now.content_box
                || old.transform != now.transform
                || old_camera != new_camera
            {
                return false;
            }
            certified |= self.layout.locally_measured_window(entry.node);
            let Some(next) = entry.parent else { break };
            parent = next;
        }
        certified
    }

    pub(super) fn frontier_overflow(&mut self, rows: &[usize]) {
        for &row in rows {
            visit(4);
            let Some(entry) = self.entries.get(row) else { continue };
            let next = if entry.position == PositionMode::Fixed
                || !self.layout.laid_out_last(&self.tree, entry.node)
            {
                (false, false)
            } else if let Some(parent) = entry.parent.and_then(|row| self.entries.get(row)) {
                match (self.layout.node(entry.node), self.layout.node(parent.node)) {
                    (Some(child), Some(outer)) => beyond(child.frame, outer.content_box),
                    _ => (false, false),
                }
            } else {
                (false, false)
            };
            self.frontier.contribute(row, entry.parent, next);
        }
    }
}
