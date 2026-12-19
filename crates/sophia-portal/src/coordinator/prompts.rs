//! One pending question, outside both transfer workers. The provider can
//! release only the saved Work. It cannot construct a request or a grant.
use super::*;
use sophia_9p::Errno;
use sophia_protocol::portal_files::{encode_portal_transfer_request, kind_value};
use std::sync::{Mutex, Weak};

pub struct PortalPrompts {
    state: Mutex<State>,
    budget_ms: u64,
}

#[derive(Default)]
struct State {
    provider: Option<u64>,
    sequence: u64,
    pending: Option<Pending>,
}

struct Pending {
    review: Arc<Review>,
    work: Work,
    sender: SyncSender<Command>,
}

struct Review {
    request: PortalRequest,
    revision: u64,
    fence: PortalExecutionFence,
    policy: Weak<dyn PortalPolicy>,
    source: Arc<dyn PortalSource>,
    recipient: Arc<dyn PortalRecipient>,
    stop: Arc<AtomicBool>,
}

impl Review {
    // The fence precedes the question lock. Never invoke the source,
    // policy, or failure adapter while holding the question lock.
    fn current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.fence
            .execute(self.revision, self.request.deadline_msec, || {
                let policy = self.policy.upgrade()?;
                (!self.stop.load(Ordering::Acquire)
                    && self.recipient.live()
                    && permitted(policy.as_ref(), &self.request)
                    && self.source.generation(&self.request)
                        == Some(self.request.transfer.generation))
                .then(effect)
            })?
    }
}

impl Pending {
    fn reject(self) {
        self.work
            .refuse(&*self.review.recipient, PortalTransferFailure::Denied);
    }
}

impl PortalPrompts {
    /// A scheduling hint only. Enqueue always performs admission again.
    pub fn has_provider(&self) -> bool {
        self.state.try_lock().is_ok_and(|s| s.provider.is_some())
    }

    pub fn new(budget: Duration) -> Option<Self> {
        let budget_ms = u64::try_from(budget.as_millis()).ok()?;
        (1..=30_000).contains(&budget_ms).then(|| Self {
            state: Mutex::default(),
            budget_ms,
        })
    }

    pub(super) fn hold(&self, owner: &PortalTransferCoordinator, work: Work) {
        let t = &work.transfer;
        let review = Arc::new(Review {
            request: PortalRequest {
                transfer: t.clone(),
                deadline_msec: owner.fence.now_msec().saturating_add(self.budget_ms),
            },
            revision: work.revision,
            fence: owner.fence.clone(),
            policy: Arc::downgrade(&owner.policy),
            source: owner.source.clone(),
            recipient: owner.recipient.clone(),
            stop: owner.stop.clone(),
        });
        if t.source_namespace == t.target_namespace
            || !t.transfer.is_valid()
            || t.generation == 0
            || encode_portal_transfer_request(&review.request).is_err()
            || review.current(|| ()).is_none()
        {
            return work.refuse(&*owner.recipient, PortalTransferFailure::Denied);
        }
        let reason = if let Ok(mut state) = self.state.try_lock() {
            if state.provider.is_none() || state.sequence == u64::MAX {
                PortalTransferFailure::Denied
            } else if state.pending.is_some() {
                PortalTransferFailure::Pressure
            } else {
                state.sequence += 1;
                state.pending = Some(Pending {
                    review,
                    work,
                    sender: owner.sender.clone(),
                });
                return;
            }
        } else {
            PortalTransferFailure::Pressure
        };
        work.refuse(&*owner.recipient, reason);
    }

    pub(super) fn cancel(&self, owner: &Arc<AtomicBool>, transfer: &PortalTransfer) -> bool {
        let Some(pending) = self.state.lock().ok().and_then(|mut state| {
            state
                .pending
                .take_if(|p| Arc::ptr_eq(&p.review.stop, owner) && p.work.transfer == *transfer)
        }) else {
            return false;
        };
        pending.reject();
        true
    }
}

pub(crate) struct PolicyGrant {
    pub desk: Arc<PortalPrompts>,
    pub generation: u64,
    pub live: Box<dyn Fn() -> bool + Send + Sync>,
}

pub(crate) struct PolicyFile {
    grant: Arc<PolicyGrant>,
    read: Option<u64>,
    retired: bool,
}

impl PolicyGrant {
    pub fn open(self: &Arc<Self>) -> Result<PolicyFile, Errno> {
        if self.generation == 0 || !(self.live)() {
            return Err(Errno::ESTALE);
        }
        let mut state = self.desk.state.lock().map_err(|_| Errno::EIO)?;
        if state.provider.is_some() {
            return Err(Errno::EAGAIN);
        }
        state.provider = Some(self.generation);
        Ok(PolicyFile {
            grant: self.clone(),
            read: None,
            retired: false,
        })
    }
}

impl PolicyFile {
    fn review(&self) -> Result<(u64, Arc<Review>), Errno> {
        let state = self.grant.desk.state.lock().map_err(|_| Errno::EIO)?;
        let id = state.sequence;
        if self.retired
            || state.provider != Some(self.grant.generation)
            || self
                .read
                .is_some_and(|prior| prior != id || state.pending.is_none())
        {
            return Err(Errno::ESTALE);
        }
        Ok((
            id,
            state.pending.as_ref().ok_or(Errno::EAGAIN)?.review.clone(),
        ))
    }

    fn at_question<T>(
        &self,
        id: u64,
        review: &Review,
        effect: impl FnOnce(&mut State) -> T,
    ) -> Result<T, Errno> {
        review
            .current(|| {
                if !(self.grant.live)() {
                    return None;
                }
                let mut state = self.grant.desk.state.lock().ok()?;
                (state.sequence == id
                    && state.pending.is_some()
                    && state.provider == Some(self.grant.generation))
                .then(|| effect(&mut state))
            })
            .flatten()
            .ok_or(Errno::ESTALE)
    }

    pub fn read(&mut self, offset: u64, count: u32) -> Result<Vec<u8>, Errno> {
        if offset != 0 || count < 64 {
            return Err(Errno::EINVAL);
        }
        let (id, review) = self.review()?;
        let remaining = self.at_question(id, &review, |_| {
            review
                .request
                .deadline_msec
                .saturating_sub(review.fence.now_msec())
        })?;
        if remaining == 0 {
            return Err(Errno::ESTALE);
        }
        let t = &review.request.transfer;
        let mut bytes = Vec::with_capacity(64);
        bytes.extend_from_slice(b"SPQ1");
        bytes.extend_from_slice(&u32::from(kind_value(t.kind)).to_le_bytes());
        for n in [
            self.grant.generation,
            id,
            t.source_namespace.raw(),
            t.target_namespace.raw(),
            t.generation,
            t.byte_size,
            remaining,
        ] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        self.read = Some(id);
        Ok(bytes)
    }

    pub fn question(&self) -> Option<u64> {
        self.read
    }

    pub fn with_delivery<T>(&self, question: u64, send: impl FnOnce() -> T) -> Result<T, Errno> {
        let (id, review) = self.review()?;
        if question != id || self.read != Some(id) {
            return Err(Errno::ESTALE);
        }
        self.at_question(id, &review, |_| send())
    }

    pub fn answer(&mut self, offset: u64, bytes: &[u8]) -> Result<u32, Errno> {
        if offset != 0
            || bytes.len() != 24
            || &bytes[..4] != b"SPA1"
            || !matches!(bytes[4], 1 | 2)
            || bytes[5..8] != [0; 3]
        {
            return Err(Errno::EINVAL);
        }
        let expected = self.read.ok_or(Errno::ESTALE)?;
        if bytes[8..16] != self.grant.generation.to_le_bytes()
            || bytes[16..] != expected.to_le_bytes()
        {
            return Err(Errno::ESTALE);
        }
        let (id, review) = self.review()?;
        let pending = self
            .at_question(id, &review, |s| s.pending.take())?
            .ok_or(Errno::ESTALE)?;
        self.read = None;
        if bytes[4] == 2 {
            dispatch(&pending.sender, &*review.recipient, pending.work);
        } else {
            pending.reject();
        }
        Ok(24)
    }

    pub fn expire(&mut self) {
        if self.retired {
            return;
        }
        match self.review() {
            Ok((id, review)) if self.at_question(id, &review, |_| ()).is_err() => {
                self.withdraw(Some(id));
            }
            Err(Errno::ESTALE) => self.withdraw(None),
            _ if !(self.grant.live)() => self.withdraw(None),
            _ => {}
        }
    }

    fn withdraw(&mut self, question: Option<u64>) {
        if self.retired {
            return;
        }
        self.retired = question.is_none();
        let pending = self.grant.desk.state.lock().ok().and_then(|mut s| {
            if s.provider != Some(self.grant.generation)
                || question.is_some_and(|n| n != s.sequence)
            {
                return None;
            }
            if question.is_none() {
                s.provider = None;
            }
            s.pending.take()
        });
        if let Some(p) = pending {
            p.reject();
        }
    }
}

impl Drop for PolicyFile {
    fn drop(&mut self) {
        self.withdraw(None);
    }
}
