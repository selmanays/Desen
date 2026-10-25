//! The host cursor and the one durable receipt awaited by a live journal.
//! Only the normal project Save can produce that receipt; the model cannot.

use std::sync::{
    atomic::Ordering,
    mpsc::{Receiver, SyncSender},
};
use std::time::Duration;

use desen_core::{
    authoring::Session,
    base::{json::Json, sha256::sha256},
};
use desen_store::Revision;

use super::{Failure, FailureKind, Job, Jobs, Phase, Scope, Status, cancel_revoked, owned};

pub(super) struct Delivery {
    sender: SyncSender<Saved>,
    pub waiting: bool,
    nonce: u64,
    saving: Option<u64>,
    saved: bool,
    project: Option<String>,
    applied: Option<([u8; 32], [u8; 32])>,
}

impl Delivery {
    pub fn new(sender: SyncSender<Saved>) -> Self {
        Self { sender, waiting: false, nonce: 0, saving: None, saved: false, project: None, applied: None }
    }
}

pub(super) struct Saved {
    sequence: usize,
    nonce: u64,
}

pub(crate) struct SaveClaim {
    jobs: Jobs,
    scope: Scope,
    id: String,
    project: String,
    expected: String,
    sequence: usize,
    nonce: u64,
    stamp: [u8; 32],
    committed: bool,
}

impl SaveClaim {
    /// Called with the actual Store receipt after its durable write. A revoked
    /// delivery cannot turn a successful ordinary Save into a reported failure.
    pub(crate) fn committed(mut self, receipt: &Revision) {
        if (receipt.id != self.expected && receipt.parent.as_deref() != Some(&self.expected))
            || stamps(receipt.files.iter().map(|(p, h)| (p.clone(), Json::String(h.clone())))) != self.stamp
        {
            return;
        }
        let Ok(mut jobs) = self.jobs.inner.lock() else { return };
        let Ok(job) = owned(&mut jobs, &self.scope, &self.id) else { return };
        if !can_deliver(job) || !job.worker_active || job.status.applied != self.sequence {
            return;
        }
        let Some(delivery) = &mut job.delivery else { return };
        if delivery.saving != Some(self.nonce) || delivery.saved {
            return;
        }
        if delivery.sender.try_send(Saved { sequence: self.sequence, nonce: self.nonce }).is_ok() {
            delivery.saved = true;
            delivery.project = Some(self.project.clone());
            self.committed = true;
        }
    }
}

impl Drop for SaveClaim {
    fn drop(&mut self) {
        if !self.committed
            && let Ok(mut jobs) = self.jobs.inner.lock()
            && let Ok(job) = owned(&mut jobs, &self.scope, &self.id)
            && let Some(delivery) = &mut job.delivery
            && delivery.saving == Some(self.nonce)
        {
            delivery.saving = None;
        }
    }
}

fn stamps(files: impl Iterator<Item = (String, Json)>) -> [u8; 32] {
    sha256(Json::Object(files.collect()).to_text().as_bytes())
}

fn file_stamp(files: &crate::Files) -> [u8; 32] {
    stamps(files.iter().map(|(p, b)| (p.clone(), Json::String(crate::storage::hex(&sha256(b))))))
}

pub(super) fn can_deliver(job: &Job) -> bool {
    !job.cancelled.load(Ordering::Acquire)
        && !job.scope.is_cancelled()
        && !job.reclaim
        && matches!(job.status.phase, Phase::Running | Phase::Completed | Phase::Failed)
}

impl Jobs {
    pub(super) fn keep_producer(&self, scope: &Scope, id: &str, bytes: usize) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        if !can_deliver(job) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        if bytes.saturating_add(job.trace_bytes) > self.limits.bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        job.producer_bytes = bytes;
        Ok(())
    }

    pub(super) fn applied(
        &self,
        scope: &Scope,
        id: &str,
        sequence: usize,
        expected: &str,
        revision: &str,
        files: &crate::Files,
    ) -> Result<Status, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if !can_deliver(job) || !job.worker_active || job.delivery.is_none() {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let stamp = file_stamp(files);
        if job.status.applied == sequence
            && job.status.revision == revision
            && job.delivery.as_ref().and_then(|d| d.applied) == Some((sha256(expected.as_bytes()), stamp))
        {
            return Ok(job.status.clone());
        }
        let packet = job.status.checkpoint.as_ref().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        let stamp = sha256(packet.files.to_text().as_bytes());
        if packet.sequence != sequence || stamp != file_stamp(files) {
            return Err(Failure::new(FailureKind::StaleRevision));
        }
        if job.status.applied == sequence && job.status.revision == revision && packet.revision == expected {
            return Ok(job.status.clone());
        }
        if job.status.applied > job.status.acknowledged
            || expected != job.status.revision
            || packet.revision != expected
            || revision == expected
            || revision.is_empty()
            || revision.chars().any(char::is_control)
        {
            return Err(Failure::new(FailureKind::StaleRevision));
        }
        let bytes = job
            .trace_bytes
            .saturating_sub(if job.status.applied == 0 {
                0
            } else {
                super::string_bytes(&job.status.revision)
            })
            .saturating_add(super::string_bytes(revision));
        if job.producer_bytes.saturating_add(bytes) > self.limits.bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        // The retained mutable cursor is counted alongside the captured request.
        job.trace_bytes = bytes;
        if let Some(delivery) = &mut job.delivery {
            delivery.applied = Some((sha256(expected.as_bytes()), stamp));
        }
        job.status.revision = revision.into();
        job.status.applied = sequence;
        Ok(job.status.clone())
    }

    pub(super) fn claim_save(
        &self,
        owner: (&Scope, &str),
        project: &str,
        expected: &str,
        sequence: usize,
        revision: &str,
        files: &crate::Files,
    ) -> Result<SaveClaim, Failure> {
        let (scope, id) = owner;
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if !can_deliver(job)
            || !job.worker_active
            || job.status.applied != sequence
            || job.status.revision != revision
        {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let packet = job
            .status
            .checkpoint
            .as_ref()
            .filter(|p| p.sequence == sequence)
            .ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        let stamp = sha256(packet.files.to_text().as_bytes());
        if stamp != file_stamp(files) {
            return Err(Failure::new(FailureKind::StaleRevision));
        }
        let delivery = job.delivery.as_mut().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        if delivery.saving.is_some() || delivery.project.as_ref().is_some_and(|p| p != project) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        delivery.nonce =
            delivery.nonce.checked_add(1).ok_or_else(|| Failure::new(FailureKind::ResourceLimit))?;
        delivery.saving = Some(delivery.nonce);
        Ok(SaveClaim {
            jobs: self.clone(),
            scope: scope.clone(),
            id: id.into(),
            project: project.into(),
            expected: expected.into(),
            sequence,
            nonce: delivery.nonce,
            stamp,
            committed: false,
        })
    }

    fn accept_save(
        &self,
        scope: &Scope,
        id: &str,
        session: &mut Session,
        saved: Saved,
    ) -> Result<(), Failure> {
        {
            let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            let job = owned(&mut jobs, scope, id)?;
            cancel_revoked(job);
            if !can_deliver(job)
                || job.status.applied != saved.sequence
                || !job.delivery.as_ref().is_some_and(|d| d.saving == Some(saved.nonce) && d.saved)
            {
                return Err(Failure::new(FailureKind::InvalidState));
            }
        }
        // No Store, project lock or network callback is held during core replay.
        session.acknowledge(saved.sequence).map_err(|_| Failure::new(FailureKind::InvalidProposal))?;
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if !can_deliver(job) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        job.status.acknowledged = saved.sequence;
        job.trace_bytes = job
            .trace_bytes
            .saturating_sub(job.status.checkpoint.as_ref().map_or(0, super::Checkpoint::retained_bytes));
        job.status.checkpoint = None;
        if let Some(delivery) = &mut job.delivery {
            delivery.saving = None;
            delivery.saved = false;
        }
        Ok(())
    }

    pub(super) fn receive_saves(
        &self,
        scope: &Scope,
        id: &str,
        session: &mut Session,
        receiver: &Receiver<Saved>,
    ) -> Result<(), Failure> {
        while let Ok(saved) = receiver.try_recv() {
            self.accept_save(scope, id, session, saved)?;
        }
        Ok(())
    }

    pub(super) fn offer_checkpoint(
        &self,
        scope: &Scope,
        id: &str,
        session: &mut Session,
        published: &mut usize,
        producer_bytes: usize,
    ) -> Result<(), Failure> {
        self.keep_producer(scope, id, producer_bytes)?;
        let revision = {
            let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            let job = owned(&mut jobs, scope, id)?;
            cancel_revoked(job);
            if !can_deliver(job) {
                return Err(Failure::new(FailureKind::InvalidState));
            }
            if job.request.live && job.status.checkpoint.is_some() {
                return Ok(());
            }
            job.status.revision.clone()
        };
        if let Some(packet) = super::checkpoint::delivery(
            session,
            &revision,
            *published,
            self.checkpoint_budget(scope, id, producer_bytes)?,
        )? {
            *published = packet.sequence;
            self.checkpoint(scope, id, packet, producer_bytes)?;
        }
        Ok(())
    }

    pub(super) fn wait_for_saves(
        &self,
        scope: &Scope,
        id: &str,
        session: &mut Session,
        receiver: &Receiver<Saved>,
        published: &mut usize,
    ) {
        let result = (|| {
            loop {
                let producer_bytes = {
                    let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
                    let job = owned(&mut jobs, scope, id)?;
                    cancel_revoked(job);
                    if !can_deliver(job) {
                        return Ok(());
                    }
                    job.retained_bytes
                        .saturating_add(job.status.progress.as_ref().map_or(0, |p| super::string_bytes(p)))
                };
                self.receive_saves(scope, id, session, receiver)?;
                self.offer_checkpoint(scope, id, session, published, producer_bytes)?;
                // Bounded idle wake checks the shared, renewable lease and
                // revocation flags even if the host never saves or releases.
                if let Ok(saved) = receiver.recv_timeout(Duration::from_millis(50)) {
                    self.accept_save(scope, id, session, saved)?;
                }
            }
        })();
        if let Err(error) = result
            && let Ok(mut jobs) = self.inner.lock()
            && let Ok(job) = owned(&mut jobs, scope, id)
            && can_deliver(job)
        {
            job.status.phase = Phase::Failed;
            job.status.failure = Some(error);
            job.trace_bytes = job
                .trace_bytes
                .saturating_sub(job.status.checkpoint.as_ref().map_or(0, super::Checkpoint::retained_bytes));
            job.status.checkpoint = None;
        }
    }
}
