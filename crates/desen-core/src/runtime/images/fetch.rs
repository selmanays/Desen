//! Actual image transfers, keyed by the shared request ledger's ids.
use super::{ImageLease, Metadata};
use crate::base::bytes::Count;
use crate::base::memory::{Allocation, Memory};
use crate::base::sha256::sha256;
use crate::schema::Leaf;
use desen_frame::ResponsePart;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

type Owner = (u64, Leaf);
use super::super::requests::RESPONSE_SIZE;
#[derive(Debug)]
pub(super) struct Encoded {
    pub bytes: Vec<u8>,
    pub metadata: Metadata,
    _allocation: Allocation,
}
#[derive(Debug)]
enum State {
    Receiving { head: bool, bytes: Vec<u8>, allocation: Allocation },
    Ready(Rc<Encoded>),
    Error,
}
#[derive(Debug)]
struct Fetch {
    url: Rc<str>,
    owners: BTreeSet<Owner>,
    leases: BTreeMap<usize, Weak<ImageLease>>,
    sent: bool,
    state: State,
}
#[derive(Debug, Default)]
pub(super) struct Fetches {
    entries: BTreeMap<u64, Fetch>,
    urls: BTreeMap<Rc<str>, u64>,
    owners: BTreeMap<Owner, u64>,
    pending: BTreeMap<Owner, Option<u64>>,
    pending_log: Vec<(Owner, Option<Option<u64>>)>,
    created: Vec<u64>,
    sets_upper: u128,
    url_upper: u128,
    lease_bounds: [u128; 2],
    retired: Option<Rc<RefCell<Retired>>>,
}
/// Real retirement storage can grow in ImageLease::drop, outside Catalog
/// tasks. Its allocation follows the shared owner at every mutation.
#[derive(Debug)]
pub(super) struct Retired {
    entries: Vec<(u64, usize)>,
    allocation: Allocation,
}
impl Retired {
    fn header_bytes() -> usize {
        2 * std::mem::size_of::<usize>() + std::mem::size_of::<RefCell<Self>>()
    }
    fn new(memory: &Memory) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self { entries: Vec::new(), allocation: memory.own(Self::header_bytes()) }))
    }
    pub(super) fn push(&mut self, ticket: (u64, usize)) {
        self.entries.push(ticket);
        self.allocation
            .resize(Self::header_bytes() + self.entries.capacity() * std::mem::size_of::<(u64, usize)>());
    }
}
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Checkpoint {
    pending: usize,
    created: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Loading,
    Ready,
    Error,
}
#[derive(Default)]
pub(super) struct Update {
    pub handled: bool,
    pub owners: Vec<Owner>,
    pub leases: Vec<Rc<ImageLease>>,
    pub cancel: Option<u64>,
    pub limit: bool,
}
impl Fetches {
    fn lease_change(&mut self, before: usize, after: usize) {
        for (i, count) in [Count::Least, Count::Most].into_iter().enumerate() {
            self.lease_bounds[i] = self.lease_bounds[i]
                - count.map(before, std::mem::size_of::<usize>(), std::mem::size_of::<Weak<ImageLease>>())
                    as u128
                + count.map(after, std::mem::size_of::<usize>(), std::mem::size_of::<Weak<ImageLease>>())
                    as u128;
        }
    }
    fn owned(fetch: &Fetch) -> bool {
        !fetch.owners.is_empty() || fetch.leases.values().any(|lease| lease.strong_count() != 0)
    }
    pub fn lease(
        &mut self,
        id: u64,
        source: crate::value::Value,
        density: f64,
        resolved: Result<Option<crate::raster::Resolved>, crate::raster::DecodeError>,
        memory: &Memory,
    ) -> Option<Rc<ImageLease>> {
        let fetch = self.entries.get_mut(&id)?;
        if !matches!(fetch.state, State::Receiving { .. }) {
            return None;
        }
        let lease = Rc::new(ImageLease {
            request: id,
            source,
            density,
            resolved: RefCell::new(resolved),
            revision: std::cell::Cell::new(0),
            retired: self.retired.get_or_insert_with(|| Retired::new(memory)).clone(),
        });
        let before = fetch.leases.len();
        fetch.leases.insert(Rc::as_ptr(&lease) as usize, Rc::downgrade(&lease));
        let after = fetch.leases.len();
        self.lease_change(before, after);
        Some(lease)
    }
    pub fn find(&self, url: &str) -> Option<u64> {
        self.urls.get(url).copied()
    }
    pub fn create(&mut self, id: u64, url: Rc<str>, memory: &Memory) {
        self.url_upper += crate::base::bytes::text(url.len()) as u128;
        self.urls.insert(url.clone(), id);
        self.entries.insert(
            id,
            Fetch {
                url,
                owners: BTreeSet::new(),
                leases: BTreeMap::new(),
                sent: false,
                state: State::Receiving { head: false, bytes: Vec::new(), allocation: memory.own(0) },
            },
        );
        self.created.push(id);
    }
    pub fn stage(&mut self, owner: Owner, id: Option<u64>) {
        let current = self.pending.get(&owner).copied().unwrap_or_else(|| self.owners.get(&owner).copied());
        if current == id {
            return;
        }
        let previous = self.pending.insert(owner, id);
        self.pending_log.push((owner, previous));
    }
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint { pending: self.pending_log.len(), created: self.created.len() }
    }
    pub fn rollback(&mut self, checkpoint: Checkpoint) {
        while self.pending_log.len() > checkpoint.pending {
            if let Some((owner, previous)) = self.pending_log.pop() {
                match previous {
                    Some(id) => {
                        self.pending.insert(owner, id);
                    }
                    None => {
                        self.pending.remove(&owner);
                    }
                }
            }
        }
        while self.created.len() > checkpoint.created {
            if let Some(id) = self.created.pop()
                && self.entries.get(&id).is_some_and(|fetch| !fetch.sent && !Self::owned(fetch))
            {
                self.remove(id);
            }
        }
    }
    /// Apply only changed owners; never scan or copy all response buffers.
    pub fn commit(&mut self) -> Vec<u64> {
        let pending = std::mem::take(&mut self.pending);
        let mut touched = BTreeSet::new();
        // A clone releases the field borrow while the actual queue drains.
        // Drain retains its real capacity, so its Allocation remains exact
        // even during lease removal; no untracked temporary Vec is created.
        if let Some(retired) = self.retired.clone() {
            let mut retired = retired.borrow_mut();
            for (id, key) in retired.entries.drain(..) {
                let change = self.entries.get_mut(&id).and_then(|fetch| {
                    // A queued old destructor must not remove a new live Rc
                    // allocated at the same address before this commit.
                    if fetch.leases.get(&key).is_none_or(|lease| lease.strong_count() != 0) {
                        return None;
                    }
                    let before = fetch.leases.len();
                    fetch.leases.remove(&key);
                    Some((before, fetch.leases.len()))
                });
                if let Some((before, after)) = change {
                    self.lease_change(before, after);
                    touched.insert(id);
                }
            }
        }
        if self
            .retired
            .as_ref()
            .is_some_and(|retired| Rc::strong_count(retired) == 1 && retired.borrow().entries.is_empty())
        {
            // No ticket can append again: release the actual last queue owner.
            self.retired = None;
        }
        for (owner, next) in pending {
            let previous = self.owners.get(&owner).copied();
            if previous == next {
                continue;
            }
            if let Some(id) = previous {
                self.owners.remove(&owner);
                if let Some(fetch) = self.entries.get_mut(&id) {
                    self.sets_upper -=
                        Count::Most.set(fetch.owners.len(), std::mem::size_of::<Owner>()) as u128;
                    fetch.owners.remove(&owner);
                    self.sets_upper +=
                        Count::Most.set(fetch.owners.len(), std::mem::size_of::<Owner>()) as u128;
                }
                touched.insert(id);
            }
            if let Some(id) = next
                && let Some(fetch) = self.entries.get_mut(&id)
            {
                self.sets_upper -= Count::Most.set(fetch.owners.len(), std::mem::size_of::<Owner>()) as u128;
                fetch.owners.insert(owner);
                self.sets_upper += Count::Most.set(fetch.owners.len(), std::mem::size_of::<Owner>()) as u128;
                self.owners.insert(owner, id);
            }
        }
        touched.extend(self.created.drain(..));
        self.pending_log.clear();
        let mut cancel = Vec::new();
        for id in touched {
            if let Some(fetch) = self.entries.get(&id)
                && !Self::owned(fetch)
            {
                if fetch.sent {
                    cancel.push(id);
                } else {
                    self.remove(id);
                }
            }
        }
        cancel
    }
    /// Called by the existing request commit filter, with an actual effect.
    pub fn send(&mut self, id: u64) -> bool {
        let Some(fetch) = self.entries.get_mut(&id) else { return false };
        if !Self::owned(fetch) || fetch.sent {
            return false;
        }
        fetch.sent = true;
        true
    }
    pub fn cancel(&mut self, id: u64) -> bool {
        let Some(fetch) = self.entries.get_mut(&id) else { return false };
        let orphan = !Self::owned(fetch);
        if !orphan && !matches!(fetch.state, State::Error) {
            return false;
        }
        let sent = fetch.sent;
        fetch.sent = false;
        if orphan {
            self.remove(id);
        }
        sent
    }
    pub fn status(&self, id: u64) -> Status {
        match self.entries.get(&id).map(|fetch| &fetch.state) {
            Some(State::Receiving { .. }) => Status::Loading,
            Some(State::Ready(_)) => Status::Ready,
            _ => Status::Error,
        }
    }
    pub fn encoded(&self, url: &str) -> Option<Rc<Encoded>> {
        match &self.entries.get(&self.find(url)?)?.state {
            State::Ready(encoded) => Some(encoded.clone()),
            _ => None,
        }
    }
    pub fn response(&mut self, id: u64, part: &ResponsePart, memory: &Memory) -> Update {
        let Some(fetch) = self.entries.get_mut(&id) else { return Update::default() };
        if !fetch.sent || !matches!(fetch.state, State::Receiving { .. }) {
            return Update { handled: true, ..Update::default() };
        }
        let mut changed = false;
        let mut cancel = false;
        let mut limit = false;
        match part {
            ResponsePart::Head { status, .. } => {
                if let State::Receiving { head, .. } = &mut fetch.state {
                    if *head || !(200..300).contains(status) {
                        fetch.state = State::Error;
                        changed = true;
                        cancel = true;
                    } else {
                        *head = true;
                    }
                }
            }
            ResponsePart::Chunk { bytes: chunk } => {
                if let State::Receiving { head, bytes, allocation } = &mut fetch.state {
                    limit = chunk.len() > RESPONSE_SIZE
                        || bytes.len().checked_add(chunk.len()).is_none_or(|size| size > RESPONSE_SIZE);
                    if !*head || limit || bytes.try_reserve(chunk.len()).is_err() {
                        fetch.state = State::Error;
                        changed = true;
                        cancel = true;
                    } else {
                        bytes.extend_from_slice(chunk);
                        allocation.resize(bytes.capacity());
                    }
                }
            }
            ResponsePart::End => {
                let state = std::mem::replace(&mut fetch.state, State::Error);
                fetch.sent = false;
                changed = true;
                if let State::Receiving { head: true, bytes, mut allocation } = state {
                    let key = sha256(&bytes);
                    if let Ok((width, height)) = crate::raster::inspect(&bytes, memory) {
                        allocation.resize(
                            bytes.capacity()
                                + std::mem::size_of::<Encoded>()
                                + 2 * std::mem::size_of::<usize>(),
                        );
                        fetch.state = State::Ready(Rc::new(Encoded {
                            bytes,
                            metadata: Metadata { key, width, height },
                            _allocation: allocation,
                        }));
                    }
                }
            }
            ResponsePart::Error { .. } => {
                fetch.state = State::Error;
                fetch.sent = false;
                changed = true;
            }
            ResponsePart::Progress { .. } => {}
        }
        Update {
            handled: true,
            owners: if changed { fetch.owners.iter().copied().collect() } else { Vec::new() },
            leases: if changed {
                fetch.leases.values().filter_map(Weak::upgrade).collect()
            } else {
                Vec::new()
            },
            cancel: cancel.then_some(id),
            limit,
        }
    }
    fn remove(&mut self, id: u64) {
        if let Some(fetch) = self.entries.remove(&id) {
            self.lease_change(fetch.leases.len(), 0);
            self.sets_upper -= Count::Most.set(fetch.owners.len(), std::mem::size_of::<Owner>()) as u128;
            self.url_upper -= crate::base::bytes::text(fetch.url.len()) as u128;
            if self.urls.get(&fetch.url) == Some(&id) {
                self.urls.remove(&fetch.url);
            }
        }
    }
    pub fn bounds(&self, count: Count) -> usize {
        use std::mem::size_of;
        let parts = [
            count.map(self.entries.len(), size_of::<u64>(), size_of::<Fetch>()),
            count.map(self.urls.len(), size_of::<Rc<str>>(), size_of::<u64>()),
            count.map(self.owners.len(), size_of::<Owner>(), size_of::<u64>()),
            count.map(self.pending.len(), size_of::<Owner>(), size_of::<Option<u64>>()),
            self.pending_log.capacity() * size_of::<(Owner, Option<Option<u64>>)>(),
            self.created.capacity() * size_of::<u64>(),
        ];
        if count == Count::Least {
            parts.into_iter().sum::<usize>()
                + self.owners.len() * size_of::<Owner>()
                + self.lease_bounds[0].min(usize::MAX as u128) as usize
        } else {
            let wide = parts.into_iter().map(|n| n as u128).sum::<u128>()
                + self.sets_upper
                + self.url_upper
                + self.lease_bounds[1];
            wide.min(usize::MAX as u128) as usize
        }
    }
}

impl Fetches {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot(&self) -> super::super::oracle::OracleValue {
        use super::super::oracle::{OracleValue, boolean, optional, record, sequence, text, uint};
        let owner = |&(mount, leaf): &Owner| record([("mount", uint(mount)), ("leaf", text(leaf.path()))]);
        record([
            (
                "entries",
                sequence(self.entries.iter().map(|(&id, fetch)| {
                    record([
                        ("id", uint(id)),
                        ("url", text(&fetch.url)),
                        ("sent", boolean(fetch.sent)),
                        ("owners", sequence(fetch.owners.iter().map(owner))),
                        (
                            "live_leases",
                            uint(fetch.leases.values().filter(|v| v.strong_count() != 0).count() as u64),
                        ),
                        (
                            "state",
                            match &fetch.state {
                                State::Receiving { head, bytes, .. } => record([
                                    ("kind", text("receiving")),
                                    ("head", boolean(*head)),
                                    ("bytes", OracleValue::Bytes(bytes.to_vec())),
                                ]),
                                State::Ready(encoded) => record([
                                    ("kind", text("ready")),
                                    ("bytes", OracleValue::Bytes(encoded.bytes.to_vec())),
                                    ("width", uint(encoded.metadata.width as u64)),
                                    ("height", uint(encoded.metadata.height as u64)),
                                ]),
                                State::Error => text("error"),
                            },
                        ),
                    ])
                })),
            ),
            (
                "owners",
                sequence(self.owners.iter().map(|(k, &id)| record([("owner", owner(k)), ("id", uint(id))]))),
            ),
            (
                "pending",
                sequence(
                    self.pending
                        .iter()
                        .map(|(k, id)| record([("owner", owner(k)), ("id", optional(*id, uint))])),
                ),
            ),
            (
                "pending_log",
                sequence(self.pending_log.iter().map(|(k, before)| {
                    record([
                        ("owner", owner(k)),
                        ("before", optional(*before, |id| record([("id", optional(id, uint))]))),
                    ])
                })),
            ),
            ("created", sequence(self.created.iter().map(|&id| uint(id)))),
            // The pointer key is used only for its real pending action; its
            // address is neither copied nor an oracle equality value.
            (
                "retired",
                optional(self.retired.as_ref(), |retired| {
                    sequence(retired.borrow().entries.iter().map(|&(id, key)| {
                        record([
                            ("id", uint(id)),
                            (
                                "removes_current_dead_lease",
                                boolean(
                                    self.entries
                                        .get(&id)
                                        .and_then(|f| f.leases.get(&key))
                                        .is_some_and(|v| v.strong_count() == 0),
                                ),
                            ),
                        ])
                    }))
                }),
            ),
        ])
    }
}

#[cfg(test)]
mod oracle_receiving_owner_tests {
    use super::*;
    use crate::runtime::tests::{Harness, package};
    #[test]
    fn oracle_image_receiving_payload_is_observed_without_consuming_it() {
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", "thing s\n")]));
        let memory = h.rt.w.images.memory.clone();
        let fetches = &mut h.rt.w.images.fetches;
        fetches.create(23, "https://images.example.test/actual.png".into(), &memory);
        let lease = fetches
            .lease(
                23,
                crate::value::Value::text("https://images.example.test/actual.png"),
                1.0,
                Ok(None),
                &memory,
            )
            .expect("actual retained image consumer");
        assert!(fetches.send(23));
        fetches.response(23, &ResponsePart::Head { status: 200, headers: Vec::new() }, &memory);
        let before = h.rt.oracle_observation();
        h.rt.w.images.fetches.response(23, &ResponsePart::Chunk { bytes: vec![137, 80, 78, 71] }, &memory);
        let after = h.rt.oracle_observation();
        assert_ne!(
            before, after,
            "the next chunk/end must use the actual accumulated encoded response bytes"
        );
        assert_eq!(
            after,
            h.rt.oracle_observation(),
            "observation cannot drain a response or a pending journal"
        );
        let fetch = &h.rt.w.images.fetches.entries[&23];
        let State::Receiving { head, bytes, .. } = &fetch.state else {
            panic!("actual transfer still receives")
        };
        assert!(*head);
        assert_eq!(bytes, &[137, 80, 78, 71]);
        assert!(fetch.sent);
        assert!(h.rt.w.images.fetches.created.contains(&23));
        assert_eq!(Rc::strong_count(&lease), 1, "observation does not retain the image consumer");
    }
}
