//! Actual image transfers, keyed by the shared request ledger's ids.
use super::Metadata;
use crate::base::bytes::Count;
use crate::base::memory::{Allocation, Memory};
use crate::base::sha256::sha256;
use crate::schema::Leaf;
use desen_frame::ResponsePart;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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
    pub cancel: Option<u64>,
    pub limit: bool,
}
impl Fetches {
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
                && self.entries.get(&id).is_some_and(|fetch| !fetch.sent && fetch.owners.is_empty())
            {
                self.remove(id);
            }
        }
    }
    /// Apply only changed owners; never scan or copy all response buffers.
    pub fn commit(&mut self) -> Vec<u64> {
        let pending = std::mem::take(&mut self.pending);
        let mut touched = BTreeSet::new();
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
                && fetch.owners.is_empty()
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
        if fetch.owners.is_empty() || fetch.sent {
            return false;
        }
        fetch.sent = true;
        true
    }
    pub fn cancel(&mut self, id: u64) -> bool {
        let Some(fetch) = self.entries.get_mut(&id) else { return false };
        let orphan = fetch.owners.is_empty();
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
            cancel: cancel.then_some(id),
            limit,
        }
    }
    fn remove(&mut self, id: u64) {
        if let Some(fetch) = self.entries.remove(&id) {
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
            parts.into_iter().sum::<usize>() + self.owners.len() * size_of::<Owner>()
        } else {
            let wide = parts.into_iter().map(|n| n as u128).sum::<u128>() + self.sets_upper + self.url_upper;
            wide.min(usize::MAX as u128) as usize
        }
    }
}
