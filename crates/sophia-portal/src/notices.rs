//! A bounded notice queue shared by separately provisioned senders and a
//! presenter. Only the Session edge can settle an action.
use crate::{
    coordinator::{
        PortalAccessLease, PortalCollection, PortalPolicy, PortalRecipient, PortalSource,
        PortalTransferCoordinator, PortalTransferFailure as Failure,
    },
    execution_fence::PortalExecutionFence,
    files::PortalFileExecution,
    handlers::PortalPayloadHandler,
    recipient_object::PortalObjectRecipient,
};
use sophia_9p::Errno;
use sophia_portal_protocol::notification::{
    DISMISS, Display, Identity, LIFETIME_MS, MAX_TICKET, Outcome, Publication, READ_BYTES,
};
use sophia_protocol::{
    NamespaceId, PortalDecision, PortalGrant, PortalRequest, PortalTransfer, PortalTransferId,
    PortalTransferKind, portal_files::PortalFileLimits,
};
use std::{
    collections::VecDeque,
    io,
    num::NonZeroU64,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

mod adapter;
mod view;
pub(crate) use view::Opened;
#[path = "../tests/support/notices.rs"]
mod tests;

const CAPACITY: usize = 16;
const SUBMISSIONS: usize = CAPACITY * 2;
const MIME: &str = "application/vnd.sophia.notification";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Sender,
    Presenter,
}

struct Scope {
    namespace: NamespaceId,
    generation: u64,
    revision: u64,
    live: Box<dyn Fn() -> bool + Send + Sync>,
}

pub(crate) struct Grant {
    pub(crate) role: Role,
    desk: Arc<Desk>,
    scope: Arc<Scope>,
    taken: AtomicBool,
}

struct Entry {
    sender: Arc<Scope>,
    ticket: u64,
    publication: Publication,
    result: Arc<OnceLock<Outcome>>,
    displayed: Option<Arc<Displayed>>,
    expires: u64,
    lease: Option<Arc<PortalAccessLease>>,
}

struct Displayed {
    ticket: u64,
    presenter: u64,
    labels: usize,
    expires: u64,
    chosen: OnceLock<Outcome>,
}

impl Entry {
    fn admission_late(&self, now: u64) -> bool {
        self.lease.is_none()
            && now.saturating_add(u64::from(LIFETIME_MS) - crate::coordinator::COLLECTION_MS)
                >= self.expires
    }
}

#[derive(Default)]
struct Queue {
    presenter: Option<Arc<Scope>>,
    last_ticket: u64,
    entries: VecDeque<Entry>,
    recent: VecDeque<(NamespaceId, u64)>,
}

impl Queue {
    fn withdraw(&mut self) {
        self.presenter = None;
        for item in self.entries.drain(..) {
            let _ = item.result.set(Outcome::Expired);
        }
    }

    fn expire(&mut self, revision: u64, now: u64) {
        if self
            .presenter
            .as_ref()
            .is_some_and(|p| p.revision != revision || !(p.live)())
        {
            self.withdraw();
        }
        self.entries.retain(|e| {
            if e.expires <= now || !(e.sender.live)() {
                let _ = e.result.set(Outcome::Expired);
                false
            } else if e.admission_late(now) {
                let _ = e.result.set(Outcome::Refused);
                false
            } else {
                true
            }
        });
        while self
            .recent
            .front()
            .is_some_and(|(_, then)| now.saturating_sub(*then) >= 1000)
        {
            self.recent.pop_front();
        }
    }

    fn post(
        &mut self,
        sender: &Arc<Scope>,
        publication: Publication,
        length: usize,
        result: Arc<OnceLock<Outcome>>,
        now: u64,
    ) -> Result<Option<PortalTransfer>, Errno> {
        let previous = self
            .entries
            .iter()
            .position(|e| Arc::ptr_eq(&e.sender, sender));
        if !publication
            .id
            .follows(previous.map(|i| self.entries[i].publication.id))
        {
            return Err(Errno::ESTALE);
        }
        if let Some(i) = previous {
            self.entries.remove(i);
        }
        let ns = sender.namespace;
        let limited = self.entries.len() >= CAPACITY
            || self.recent.len() >= SUBMISSIONS
            || self.entries.iter().any(|e| e.sender.namespace == ns)
            || self.recent.iter().filter(|(n, _)| *n == ns).count() >= 2;
        let Some(provider) = self
            .presenter
            .as_ref()
            .filter(|_| !limited && self.last_ticket < MAX_TICKET)
        else {
            let _ = result.set(Outcome::Refused);
            return Ok(None);
        };
        let expires = now.checked_add(LIFETIME_MS.into()).ok_or(Errno::ESTALE)?;
        self.last_ticket += 1;
        let ticket = self.last_ticket;
        let transfer = PortalTransfer {
            transfer: PortalTransferId::from_raw(ticket),
            source_namespace: ns,
            target_namespace: provider.namespace,
            kind: PortalTransferKind::Notification,
            generation: publication.id.generation,
            mime_type: Some(MIME.into()),
            byte_size: length as u64,
            decision: PortalDecision::Pending,
        };
        self.recent.push_back((ns, now));
        self.entries.push_back(Entry {
            sender: sender.clone(),
            ticket,
            publication,
            result,
            expires,
            displayed: None,
            lease: None,
        });
        Ok(Some(transfer))
    }
}

/// One registration per notification direction set. The input owner shares
/// this desk only with the edge admitted to present these notices.
pub struct Desk {
    destination: NamespaceId,
    fence: PortalExecutionFence,
    queue: Arc<Mutex<Queue>>,
    // Written once per displayed ticket. Polls must never compete with input.
    displayed: Mutex<Weak<Displayed>>,
    coordinator: PortalTransferCoordinator,
}

/// Held only with a Session-issued action. Replacing or withdrawing the
/// publication discards the cell, including any unprocessed acknowledgement.
#[derive(Clone, Debug)]
pub struct Action {
    cell: Weak<Displayed>,
    outcome: Outcome,
}

impl Action {
    /// The input owner never waits for portal policy or a client read.
    pub fn consumed(self) {
        if let Some(cell) = self.cell.upgrade() {
            let _ = cell.chosen.set(self.outcome);
        }
    }
}

impl Desk {
    pub fn new(
        destination: NamespaceId,
        policy: Arc<dyn PortalPolicy>,
        fence: PortalExecutionFence,
        epoch: NonZeroU64,
    ) -> io::Result<Arc<Self>> {
        if !destination.is_valid() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let queue = Arc::new(Mutex::new(Queue::default()));
        let adapter = Arc::new(adapter::Adapter {
            queue: Arc::downgrade(&queue),
            fence: fence.clone(),
        });
        // A sender can replace a queued notice before the worker takes it.
        let coordinator = PortalTransferCoordinator::start_buffered(
            policy,
            adapter.clone(),
            adapter.clone(),
            adapter,
            fence.clone(),
            PortalFileLimits::defaults(epoch.get()),
            (SUBMISSIONS, LIFETIME_MS.into()),
        )?;
        Ok(Arc::new(Self {
            destination,
            fence,
            queue,
            displayed: Mutex::default(),
            coordinator,
        }))
    }

    /// Bind a connection to an issuer record, never to client-supplied names.
    pub fn bind(
        self: &Arc<Self>,
        role: Role,
        namespace: NamespaceId,
        grant: NonZeroU64,
        live: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<PortalObjectRecipient, Errno> {
        let revision = self.fence.revision();
        if !namespace.is_valid()
            || (role == Role::Presenter) != (namespace == self.destination)
            || !self.fence.live()
            || !live()
        {
            return Err(Errno::EACCES);
        }
        let mut objects = PortalObjectRecipient::new(namespace);
        objects.notifications = Some(Arc::new(Grant {
            role,
            desk: self.clone(),
            scope: Arc::new(Scope {
                namespace,
                generation: grant.get(),
                revision,
                live: Box::new(live),
            }),
            taken: AtomicBool::new(false),
        }));
        Ok(objects)
    }

    fn current<T>(
        &self,
        scope: &Scope,
        f: impl FnOnce(&mut Queue, u64) -> Result<T, Errno>,
    ) -> Result<T, Errno> {
        self.fence
            .execute(scope.revision, u64::MAX, || {
                let mut q = self.queue.lock().map_err(|_| Errno::EIO)?;
                let now = self.fence.now_msec();
                q.expire(scope.revision, now);
                if !(scope.live)() {
                    return Err(Errno::ESTALE);
                }
                f(&mut q, now)
            })
            .ok_or(Errno::ESTALE)?
    }

    // Never enter the fence with the queue held. The lease checks the
    // source in this same queue before calling the protected operation.
    fn with_front<T>(&self, ticket: u64, f: impl FnOnce(&mut Queue, u64) -> T) -> Option<T> {
        let lease = {
            let q = self.queue.lock().ok()?;
            let e = q.entries.front()?;
            if e.ticket != ticket {
                return None;
            }
            e.lease.clone()?
        };
        lease
            .with_access(|| {
                let mut q = self.queue.lock().ok()?;
                let now = self.fence.now_msec();
                let p = q.presenter.as_ref()?;
                let e = q.entries.front()?;
                if !(p.live)() || !(e.sender.live)() || e.ticket != ticket || now >= e.expires {
                    return None;
                }
                Some(f(&mut q, now))
            })
            .flatten()
    }

    /// Bind only when Session issues the action for a presented edge target.
    pub fn action(&self, target_id: u64, target_generation: u64, action_id: u64) -> Option<Action> {
        let ticket = target_id >> 3;
        let index = (target_id & 7) as u16;
        let entry = self.displayed.try_lock().ok()?.upgrade()?;
        if index == 0
            || u64::from(index) != action_id
            || entry.presenter != target_generation
            || entry.ticket != ticket
            || entry.expires <= self.fence.now_msec()
        {
            return None;
        }
        let outcome = if index == DISMISS {
            Outcome::Dismissed
        } else if usize::from(index) <= entry.labels {
            Outcome::Activated(index)
        } else {
            return None;
        };
        Some(Action {
            cell: Arc::downgrade(&entry),
            outcome,
        })
    }

    fn settle(&self) {
        let pending = self.queue.lock().ok().and_then(|q| {
            let entry = q.entries.front()?;
            Some((entry.ticket, *entry.displayed.as_ref()?.chosen.get()?))
        });
        if let Some((ticket, outcome)) = pending {
            self.with_front(ticket, |q, _| {
                if let Some(entry) = q.entries.pop_front() {
                    let _ = entry.result.set(outcome);
                }
            });
        }
    }
}
