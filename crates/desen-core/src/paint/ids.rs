//! One allocation authority for native frames composed in one window.

use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct FrameIds(Rc<Cell<u64>>);

impl Default for FrameIds {
    fn default() -> Self {
        Self(Rc::new(Cell::new(1)))
    }
}

impl FrameIds {
    #[cfg(test)]
    pub(crate) fn oracle_cursor(&self) -> u64 {
        self.0.get()
    }
    pub(crate) fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn next(&self) -> u64 {
        let id = self.0.get();
        self.0.set(id.saturating_add(1));
        id
    }

    pub(crate) fn continue_after(&self, id: u64) {
        self.0.set(self.0.get().max(id.saturating_add(1)));
    }

    pub(crate) fn shared_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                Rc::as_ptr(&self.0) as usize,
                Rc::strong_count(&self.0),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Cell<u64>>(),
                seen,
            )
            .unwrap_or(0)
    }
}

/// A standalone builder needs no heap allocation for its counter. The
/// first real composition promotes that same next id to a shared authority.
#[derive(Debug)]
pub(crate) enum Ids {
    Local(Cell<u64>),
    Shared(FrameIds),
}

impl Default for Ids {
    fn default() -> Self {
        Self::Local(Cell::new(1))
    }
}

impl Ids {
    pub(crate) fn next(&self) -> u64 {
        match self {
            Self::Local(counter) => {
                let id = counter.get();
                counter.set(id.saturating_add(1));
                id
            }
            Self::Shared(ids) => ids.next(),
        }
    }

    pub(crate) fn shared(&mut self) -> FrameIds {
        match self {
            Self::Shared(ids) => ids.clone(),
            Self::Local(counter) => {
                let ids = FrameIds(Rc::new(Cell::new(counter.get())));
                *self = Self::Shared(ids.clone());
                ids
            }
        }
    }

    pub(crate) fn same(&self, ids: &FrameIds) -> bool {
        matches!(self, Self::Shared(current) if current.same(ids))
    }
}

// Append in paint/ids.rs. Test-only native-owner ledger, no product API.
#[cfg(test)]
impl FrameIds {
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                Rc::as_ptr(&self.0) as usize,
                Rc::strong_count(&self.0),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Cell<u64>>(),
                seen,
            )
            .unwrap_or(0)
    }
}
#[cfg(test)]
impl Ids {
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        match self {
            Self::Local(_) => 0,
            Self::Shared(ids) => ids.retained_heap_bytes(count, seen),
        }
    }
}
