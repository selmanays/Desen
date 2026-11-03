//! Shared allocation ownership bounds; no independent component cap.
use std::cell::Cell;
use std::rc::Rc;

#[derive(Debug, Default)]
struct Usage {
    least: Cell<usize>,
    most: Cell<u128>,
    peak: Cell<u128>,
}
#[derive(Debug, Clone, Default)]
pub(crate) struct Memory(Rc<Usage>);
impl Memory {
    /// Allocation-ledger identity only, never semantic/oracle equality.
    pub(crate) fn same_owner(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Exact buffer capacities plus the existing lower container bounds.
    /// Optional caches use this bound, never the upper count.
    pub(crate) fn current(&self) -> usize {
        self.0.least.get()
    }
    pub(crate) fn most(&self) -> usize {
        self.upper(self.0.most.get())
    }
    pub(crate) fn peak(&self) -> usize {
        self.upper(self.0.peak.get())
    }
    fn upper(&self, bytes: u128) -> usize {
        let header =
            std::mem::size_of::<Usage>() + 2 * std::mem::size_of::<usize>() + std::mem::align_of::<Usage>()
                - 1;
        (bytes.min(usize::MAX as u128) as usize).saturating_add(header)
    }
    pub(crate) fn own(&self, bytes: usize) -> Allocation {
        self.own_bounds(bytes, bytes)
    }
    pub(crate) fn own_bounds(&self, least: usize, most: usize) -> Allocation {
        let mut allocation = Allocation { memory: self.clone(), least: 0, most: 0 };
        allocation.resize_bounds(least, most);
        allocation
    }
}
#[derive(Debug)]
pub(crate) struct Allocation {
    memory: Memory,
    least: usize,
    most: usize,
}
impl Allocation {
    pub(crate) fn bounds(&self) -> (usize, usize) {
        (self.least, self.most)
    }
    pub(crate) fn resize(&mut self, bytes: usize) {
        self.resize_bounds(bytes, bytes);
    }
    pub(crate) fn resize_bounds(&mut self, least: usize, most: usize) {
        assert!(least <= most);
        let usage = &self.memory.0;
        let lower = usage.least.get();
        let upper = usage.most.get();
        assert!(
            lower >= self.least && upper >= self.most as u128,
            "owned allocation capacities fit the address space"
        );
        let lower = lower - self.least;
        let upper = upper - self.most as u128;
        assert!(
            least <= usize::MAX - lower && most as u128 <= u128::MAX - upper,
            "owned allocation capacities fit the address space"
        );
        let lower = lower + least;
        let upper = upper + most as u128;
        self.least = least;
        self.most = most;
        usage.least.set(lower);
        usage.most.set(upper);
        usage.peak.set(usage.peak.get().max(upper));
    }
}
impl Drop for Allocation {
    fn drop(&mut self) {
        self.resize(0);
    }
}
