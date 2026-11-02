//! Opaque credential-slot causality for this Runtime. No secret values,
//! headers or persistent credentials enter the runtime state model.
use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use desen_frame::Request;
use std::collections::BTreeMap;
use std::rc::Rc;

type SlotRevisions = Rc<Vec<(Rc<str>, Option<u64>)>>;

#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot(Option<SlotRevisions>);
#[derive(Debug, Default)]
pub(crate) struct Revisions {
    slots: BTreeMap<Rc<str>, Option<u64>>,
}
impl Revisions {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub(crate) fn capture<'a>(&self, slots: impl Iterator<Item = &'a str>) -> Snapshot {
        let slots = slots
            .map(|slot| (Rc::from(slot), self.slots.get(slot).copied().unwrap_or(Some(0))))
            .collect::<Vec<_>>();
        Snapshot((!slots.is_empty()).then(|| Rc::new(slots)))
    }
    pub(crate) fn current(&self, snapshot: &Snapshot) -> bool {
        snapshot.0.as_ref().is_none_or(|slots| {
            slots.iter().all(|(slot, revision)| {
                revision.is_some() && self.slots.get(slot).copied().unwrap_or(Some(0)) == *revision
            })
        })
    }
    /// A physical successful response already made this host effect a fact.
    /// Like the kept effect, the opaque revision survives subscriber rollback.
    pub(crate) fn observe(&mut self, request: &Request) {
        match request {
            Request::CredentialStore { slot, .. } => self.changed(slot),
            Request::CredentialClear { slots } => {
                for slot in slots {
                    self.changed(slot);
                }
            }
            _ => {}
        }
    }
    fn changed(&mut self, name: &str) {
        let revision = self.slots.entry(Rc::from(name)).or_insert(Some(0));
        // Exhaustion fails closed: no prior/future snapshot can match this
        // slot until a new Runtime. Never wrap and revive an old capability.
        *revision = revision.and_then(|revision| revision.checked_add(1));
    }
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>) -> usize {
        Count::Most.map(self.slots.len(), size_of::<Rc<str>>(), size_of::<Option<u64>>())
            + self.slots.keys().map(|slot| Count::Most.text(slot, seen)).sum::<usize>()
    }
}
impl Snapshot {
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>) -> usize {
        let Some(slots) = &self.0 else { return 0 };
        if !seen.insert(Rc::as_ptr(slots) as usize) {
            return 0;
        }
        2 * size_of::<usize>()
            + size_of::<Vec<(Rc<str>, Option<u64>)>>()
            + slots.capacity() * size_of::<(Rc<str>, Option<u64>)>()
            + slots.iter().map(|(slot, _)| Count::Most.text(slot, seen)).sum::<usize>()
    }
}

#[cfg(test)]
impl Revisions {
    pub(super) fn oracle_snapshot(&self) -> super::OracleValue {
        use super::oracle::*;
        sequence(
            self.slots.iter().map(|(slot, revision)| {
                record([("slot", text(slot)), ("revision", optional(*revision, uint))])
            }),
        )
    }
}
#[cfg(test)]
impl Snapshot {
    pub(super) fn oracle_snapshot(&self) -> super::OracleValue {
        use super::oracle::*;
        optional(self.0.as_ref(), |slots| {
            sequence(slots.iter().map(|(slot, revision)| {
                record([("slot", text(slot)), ("revision", optional(*revision, uint))])
            }))
        })
    }
}
