//! Transport indexes in the owning request ledger. Child handles and files
//! are never recreated in a parent world.

use super::library_live::SourceOwner;
use desen_frame::{DataPart, Request};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForwardRoute {
    pub owner: SourceOwner,
    pub request: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Forwarded {
    by_parent: BTreeMap<u64, ForwardRoute>,
    by_child: BTreeMap<(SourceOwner, u64), u64>,
}
impl Forwarded {
    pub(crate) fn parent(&self, owner: SourceOwner, child: u64) -> Option<u64> {
        self.by_child.get(&(owner, child)).copied()
    }
    pub(crate) fn insert(&mut self, parent: u64, owner: SourceOwner, request: u64) {
        self.by_parent.insert(parent, ForwardRoute { owner, request });
        self.by_child.insert((owner, request), parent);
    }
    pub(crate) fn reply(&mut self, parent: u64, terminal: bool) -> Option<ForwardRoute> {
        let route = *self.by_parent.get(&parent)?;
        if terminal {
            self.by_parent.remove(&parent);
            self.by_child.remove(&(route.owner, route.request));
        }
        Some(route)
    }
    pub(crate) fn cancel(&mut self, owner: SourceOwner, request: u64) -> Option<u64> {
        let parent = self.by_child.remove(&(owner, request))?;
        self.by_parent.remove(&parent);
        Some(parent)
    }
    pub(crate) fn retire(&mut self, owner: SourceOwner) -> Vec<(u64, u64)> {
        let children: Vec<_> = self
            .by_child
            .range((owner, 0)..=(owner, u64::MAX))
            .map(|((_, child), parent)| (*child, *parent))
            .collect();
        for (child, parent) in &children {
            self.by_child.remove(&(owner, *child));
            self.by_parent.remove(parent);
        }
        children
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.by_parent.is_empty()
    }
    pub(crate) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let count = crate::base::bytes::Count::Most;
        count.map(self.by_parent.len(), size_of::<u64>(), size_of::<ForwardRoute>())
            + count.map(self.by_child.len(), size_of::<(SourceOwner, u64)>(), size_of::<u64>())
    }
}

/// These are non-HTTP system operations. The action already prepared and
/// authorized its arguments in the real child transaction. Parent policy
/// and download origins are checked again before a transport id is lent.
pub(crate) fn system_id(request: &mut Request) -> Option<&mut u64> {
    match request {
        Request::DragAdmission { id, .. } => Some(id),
        Request::DragOffer(offer) => Some(&mut offer.id),
        Request::DragPrepare(preparation) => Some(&mut preparation.offer.id),
        Request::ClipboardRead { id }
        | Request::Window { id, .. }
        | Request::FileOpen { id, .. }
        | Request::FileSave { id, .. }
        | Request::DirectoryOpen { id }
        | Request::Store { id, .. } => Some(id),
        _ => None,
    }
}
/// Reply identification only. Media is not a system-allow capability and
/// must not enter system_id's remapping path: its id is the real Frame id.
pub(crate) fn reply_id(request: &mut Request) -> Option<&mut u64> {
    match request {
        Request::MediaOpen(open) => Some(&mut open.id),
        Request::MediaUpdate { id, .. } | Request::MediaClose { id } => Some(id),
        _ => system_id(request),
    }
}

pub(crate) fn denied(message: &str) -> DataPart {
    DataPart::Error { kind: desen_frame::DataErrorKind::Denied, message: message.into() }
}

#[cfg(test)]
impl Forwarded {
    pub(super) fn oracle_snapshot(&self, o: &super::oracle::Observer<'_>) -> super::OracleValue {
        use super::oracle::*;
        let owner = |owner: SourceOwner| {
            record([("thing", uint(owner.thing)), ("generation", uint(owner.generation))])
        };
        // SourceOwner.thing is the host's public semantic id, not a graph id.
        let _ = o;
        record([
            (
                "parents",
                sequence(self.by_parent.iter().map(|(&id, r)| {
                    record([("id", uint(id)), ("owner", owner(r.owner)), ("request", uint(r.request))])
                })),
            ),
            (
                "children",
                sequence(self.by_child.iter().map(|((own, request), parent)| {
                    record([("owner", owner(*own)), ("request", uint(*request)), ("parent", uint(*parent))])
                })),
            ),
        ])
    }
}
