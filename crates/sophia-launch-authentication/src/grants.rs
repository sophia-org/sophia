//! One Session capacity and generation allocator, shared with the launch
//! coordinator. Only a protected issuer's worker may materialize a view.
use super::*;
use sophia_9p::{Errno, ReadOutcome, export::Export};
use sophia_factotum::launch::relay;
use sophia_runtime::provision::{GrantRelay, Recipient};
use std::num::NonZeroU64;
use std::sync::{Mutex, MutexGuard, atomic::AtomicUsize};

#[derive(Clone)]
pub struct Pool {
    pub maximum: usize,
    count: Arc<AtomicUsize>,
    pub(crate) next: Arc<Mutex<u64>>,
}
impl Pool {
    pub fn new(maximum: usize, next: u64) -> Self {
        Self {
            maximum,
            count: Arc::new(AtomicUsize::new(0)),
            next: Arc::new(Mutex::new(next)),
        }
    }
    /// The next launch number, for as long as its command is not queued.
    /// Session's owner loop waits here too. Whoever holds it may only do what
    /// does not block: no exchange with Factotum and no other shared lock.
    pub(crate) fn next(&self) -> MutexGuard<'_, u64> {
        // A panic leaves the count as it was or one number further.
        self.next
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    pub fn reserve(
        &self,
        ingress: &Ingress,
        principal: u64,
        namespace: u64,
        deadline: Instant,
    ) -> Option<Reservation> {
        self.count
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < self.maximum).then_some(n + 1)
            })
            .ok()?;
        let charge = Charge(self.count.clone());
        let audiences = Audiences::new(&[4, 5]).ok()?;
        // Factotum consumes strictly increasing generations. Allocation and
        // nonblocking enqueue are one critical section shared with launches.
        let (id, ticket) = {
            let mut next = self.next();
            let id = NonZeroU64::new(*next)?;
            *next = next.checked_add(1)?;
            let delegation = Delegation {
                identity: Identity {
                    principal,
                    namespace,
                    launch: id.get(),
                },
                audience: 5,
            };
            let ticket = ingress
                .submit(
                    Command::ReserveAudiences {
                        delegation,
                        audiences,
                    },
                    Instant::now(),
                    deadline,
                )
                .ok()?;
            (id, ticket)
        };
        let reservation = Reservation {
            id,
            ingress: ingress.clone(),
            _charge: charge,
        };
        wait(ticket, deadline).then_some(reservation)
    }
}

struct Charge(Arc<AtomicUsize>);
impl Drop for Charge {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

// Only the provisioning worker waits. Never hold the registry, queue or
// generation lock across the remote exchange.
fn wait(mut ticket: Ticket, deadline: Instant) -> bool {
    while Instant::now() < deadline {
        match ticket.take(Instant::now()) {
            Ok(Some(Response::Done)) => return true,
            Ok(None) => std::thread::park_timeout(Duration::from_millis(1)),
            _ => return false,
        }
    }
    false
}
pub struct Reservation {
    pub id: NonZeroU64,
    ingress: Ingress,
    _charge: Charge,
}
impl Reservation {
    pub fn activate(&self, deadline: Instant) -> bool {
        self.ingress
            .submit(
                Command::Activate {
                    launch: self.id.get(),
                },
                Instant::now(),
                deadline,
            )
            .is_ok_and(|ticket| wait(ticket, deadline))
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        // Keep the charge until retirement completes or this Factotum
        // generation has been invalidated.
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.ingress.is_open() {
            match self.ingress.submit(
                Command::Retire {
                    launch: self.id.get(),
                },
                Instant::now(),
                deadline,
            ) {
                Ok(ticket) => {
                    if !wait(ticket, deadline) {
                        self.ingress.invalidate();
                    }
                    break;
                }
                Err(QueueError::Capacity) if Instant::now() < deadline => {
                    std::thread::park_timeout(Duration::from_millis(1))
                }
                Err(_) => {
                    self.ingress.invalidate();
                    break;
                }
            }
        }
    }
}

pub struct Life {
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub delivery: Mutex<()>,
    peer: Recipient,
    issuer: Arc<AtomicBool>,
    deadline: Mutex<Option<Instant>>,
    ingress: Ingress,
}
impl Life {
    pub(super) fn issuer_custody(&self) -> Option<sophia_runtime::LaunchCustody> {
        self.peer.issuer_custody()
    }

    pub fn new(
        peer: Recipient,
        issuer: Arc<AtomicBool>,
        ingress: Ingress,
        deadline: Instant,
    ) -> Self {
        Self {
            peer,
            #[cfg(all(
                feature = "observer-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            delivery: Mutex::new(()),
            issuer,
            deadline: Mutex::new(Some(deadline)),
            ingress,
        }
    }
    pub fn live(&self) -> bool {
        self.remaining().is_some()
    }
    pub fn end_reason(&self) -> Option<&'static str> {
        self.status().err()
    }
    fn status(&self) -> Result<Duration, &'static str> {
        let deadline = self.deadline.lock().map_err(|_| "observation failed")?;
        self.status_until(*deadline)
    }
    fn status_until(&self, deadline: Option<Instant>) -> Result<Duration, &'static str> {
        use sophia_runtime::provision::RecipientEnd;
        if !self.issuer.load(Ordering::Acquire) {
            return Err("issuer stopped");
        }
        if !self.ingress.is_open() {
            return Err("factotum closed");
        }
        if let Some(end) = self.peer.end() {
            return Err(match end {
                RecipientEnd::Issuer => "issuer stopped",
                RecipientEnd::Channel => "channel closed",
                RecipientEnd::Opener => "opener exited",
                RecipientEnd::ObservationFailed => "observation failed",
            });
        }
        let end = deadline.ok_or("channel closed")?;
        let now = Instant::now();
        if now >= end {
            return Err("expired");
        }
        Ok(end.duration_since(now))
    }
    pub fn remaining(&self) -> Option<Duration> {
        self.status().ok()
    }
    pub fn renew(&self, lifetime: Duration) -> bool {
        if !self.live() {
            return false;
        }
        let Ok(mut deadline) = self.deadline.lock() else {
            return false;
        };
        let now = Instant::now();
        if !deadline.is_some_and(|end| now < end) {
            return false;
        }
        *deadline = now.checked_add(lifetime);
        deadline.is_some()
    }
    pub fn revoke(&self) {
        // Serialize revocation with the bounded observer visit, never its wait.
        #[cfg(all(
            feature = "observer-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let _delivery = self.delivery.lock().unwrap_or_else(|p| p.into_inner());
        if let Ok(mut end) = self.deadline.lock()
            && end.is_some_and(|t| t > Instant::now())
        {
            *end = None;
        }
    }
}

impl sophia_portal::handoff::Lifetime for Life {
    fn live(&self) -> bool {
        Life::live(self)
    }
    fn commit(&self, effect: &mut dyn FnMut() -> bool) -> bool {
        // The observer visit already takes delivery before the portal fence.
        // Serialize the worker's one effect with revocation on the deadline alone.
        let Ok(end) = self.deadline.lock() else {
            return false;
        };
        self.status_until(*end).is_ok() && effect()
    }
}

pub struct Conversation {
    pub life: Arc<Life>,
    pub relay: Relay,
    pub handle: Option<relay::Handle>,
}
impl GrantRelay for Conversation {
    fn live(&self) -> bool {
        self.life.live()
    }
    fn write(&mut self, offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if !self.live() {
            return Err(Errno::ESTALE);
        }
        if self.handle.is_none() {
            self.handle = Some(
                self.relay
                    .open(&relay::Node::Rpc, sophia_9p::OpenFlags(2))?,
            );
        }
        self.relay.write(
            &relay::Node::Rpc,
            self.handle.as_mut().ok_or(Errno::EIO)?,
            offset,
            data,
        )
    }
    fn read(&mut self, offset: u64, count: u32) -> Result<ReadOutcome, Errno> {
        if !self.live() {
            return Err(Errno::ESTALE);
        }
        self.relay.read(
            &relay::Node::Rpc,
            self.handle.as_mut().ok_or(Errno::EAGAIN)?,
            offset,
            count,
        )
    }
    fn release(&mut self) {
        self.relay.release(relay::Node::Rpc, self.handle.take());
    }
}
impl Drop for Conversation {
    fn drop(&mut self) {
        self.life.revoke();
        self.relay.revoke();
    }
}

#[derive(Clone)]
pub struct Context {
    pub session: u64,
    pub ingress: Ingress,
    pub pool: Pool,
    pub transports: files::TransportBudget,
    pub active: Arc<AtomicBool>,
}
impl Context {
    pub fn worker(
        &self,
        identity: Identity,
        audience: u64,
        life: Arc<Life>,
    ) -> Option<WorkerAuthority> {
        WorkerAuthority::for_grant(
            self.session,
            Delegation {
                identity,
                audience: 5,
            },
            audience,
            self.ingress.clone(),
            life,
        )
    }
}
