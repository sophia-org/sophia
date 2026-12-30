//! Custody for one admitted service connection, provider or reader. The
//! protected endpoint admits the connection and Session fixes its profile
//! before launch. The rules are those of `docs/sophia-service-files.md`.
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_9p::connection::ConnectionId;
use sophia_9p::journal::{Journal, JournalBounds, Staging};
use sophia_protocol::service_files::*;

use crate::file_qids::FileQids;
use crate::journal_reads::JournalReads;
use crate::service_state::GrantedService;

mod connection;
mod filesystem;
#[cfg(target_os = "linux")]
mod transport;
pub use connection::ServiceReader;
pub use filesystem::{ServiceFileAttachment, ServiceFileHandle, ServiceFileNode};
#[cfg(target_os = "linux")]
pub use transport::{ServiceFileTransport, ServiceTurn};

/// The `system` service, shared by its provider, its readers and Session. A
/// change made through one connection is visible to every other at once; its
/// owner then calls `advance` on each export so that it is announced.
#[derive(Clone)]
pub struct SystemService(Arc<Shared>);

struct Shared {
    state: Mutex<GrantedService<SystemFacts>>,
    qids: FileQids,
    /// Never repeats, so nothing a replaced connection sent can match a later one.
    epochs: FileQids,
    /// Open connections from programs that a namespace recipe started.
    recipe_readers: AtomicUsize,
}

impl SystemService {
    pub fn new(locked: bool) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(GrantedService::new(locked)),
            qids: FileQids::default(),
            epochs: FileQids::default(),
            recipe_readers: AtomicUsize::new(0),
        }))
    }

    /// Every operation on the state completes or changes nothing, so a panic
    /// elsewhere in a holder leaves it usable.
    pub fn state(&self) -> MutexGuard<'_, GrantedService<SystemFacts>> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const BOUNDS: JournalBounds = JournalBounds {
    records: SERVICE_FILE_JOURNAL_RECORDS as usize,
    bytes: SERVICE_FILE_JOURNAL_BYTES as usize,
};
/// Room kept for one `Demand`, so receipts cannot hide a change of demand.
const DEMAND_BYTES: usize = SERVICE_FILE_HEADER_BYTES + ServiceFileKind::Demand.body_bytes();

struct Object {
    qid: u64,
    revision: u64,
    generation: u64,
    bytes: Vec<u8>,
}

struct Accepted {
    submission_id: u64,
    bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Greeting,
    Negotiated,
    Refused,
    Revoked,
}

pub struct ServiceFileExport {
    epoch: u64,
    profile: ServiceProfile,
    service: SystemService,
    base: u64,
    limits: ServiceFileLimits,
    limits_bytes: Vec<u8>,
    api: String,
    /// The first connection to sign in. No other can take its place.
    connection: Option<ConnectionId>,
    attached: bool,
    phase: Phase,
    journal: Journal,
    reads: JournalReads,
    ack_deadline: Option<Instant>,
    staging: Option<Staging>,
    staged_submitted: bool,
    /// The receipt whose acknowledgement permits the next transaction.
    receipt: Option<u64>,
    accepted: Option<Accepted>,
    /// The demand generation or object revision last journalled.
    announced: u64,
    /// That announcement's sequence until it is acknowledged.
    outstanding: Option<u64>,
    object: Option<Arc<Object>>,
    object_open: bool,
}

impl ServiceFileExport {
    pub fn new(
        profile: ServiceProfile,
        limits: ServiceFileLimits,
        service: SystemService,
    ) -> Result<Self, Errno> {
        let epoch = service.0.epochs.allocate(1)?;
        let limits_bytes = encode_service_file_object(epoch, ServiceFileObject::Limits(limits))
            .map_err(|_| Errno::EINVAL)?;
        let role = match profile {
            ServiceProfile::Provider(_) => "provider",
            ServiceProfile::Reader => "reader",
        };
        Ok(Self {
            epoch,
            profile,
            base: service.0.qids.allocate(filesystem::NODES)?,
            service,
            limits,
            limits_bytes,
            api: format!(
                "sophia-service-files version=1 role={role} epoch={epoch} fd_transfer=none\n"
            ),
            connection: None,
            attached: false,
            phase: Phase::Greeting,
            journal: Journal::new(epoch),
            reads: JournalReads::new(),
            ack_deadline: None,
            staging: None,
            staged_submitted: false,
            receipt: None,
            accepted: None,
            announced: 0,
            outstanding: None,
            object: None,
            object_open: false,
        })
    }

    pub fn negotiated(&self) -> bool {
        self.phase == Phase::Negotiated
    }

    pub fn is_revoked(&self) -> bool {
        self.phase == Phase::Revoked
    }

    /// End every use of this connection and what it lent to the service.
    pub fn revoke(&mut self, now: Instant) {
        if self.negotiated() {
            let mut service = self.service.state();
            match self.profile {
                ServiceProfile::Provider(_) => service.provider_ended(self.epoch),
                ServiceProfile::Reader => {
                    let readers = service.readers();
                    service.set_readers(readers - 1, now);
                }
            }
        }
        self.phase = Phase::Revoked;
        self.staging = None;
        self.object = None;
    }

    /// Enforce this connection's deadlines and journal what its client has not
    /// been told. The worker calls this at `wait` and after any change to the
    /// service, even when the peer sends nothing. True means that something was
    /// journalled, so a waiting read must be tried again.
    pub fn advance(&mut self, now: Instant) -> Result<bool, Errno> {
        if self.ack_deadline.is_some_and(|deadline| now >= deadline) {
            self.revoke(now);
        }
        if !self.staged_submitted && self.staging.as_ref().is_some_and(|s| s.expired(now)) {
            self.staging = None;
        }
        self.service.state().expire(now);
        if !self.negotiated() {
            return Ok(false);
        }
        let event = match self.profile {
            ServiceProfile::Provider(_) => {
                let demand = self.service.state().demand().ok_or(Errno::ESTALE)?;
                (demand.generation != self.announced).then_some((
                    demand.generation,
                    ServiceFileEvent::Demand {
                        generation: demand.generation,
                        active: demand.active,
                    },
                ))
            }
            ServiceProfile::Reader => self.newest()?.and_then(|object| {
                (object.revision != self.announced).then_some((
                    object.revision,
                    ServiceFileEvent::SystemPublished {
                        generation: object.generation,
                        qid_path: object.qid,
                    },
                ))
            }),
        };
        // One announcement at a time. Changes meanwhile collapse into the
        // newest, which this publishes once the last is acknowledged.
        if let Some((announced, event)) = event
            && self.outstanding.is_none()
        {
            let sequence = self.journal.next_sequence();
            let bytes = self.event(0, event)?;
            self.journal.prepare(bytes, BOUNDS)?.commit();
            self.announced = announced;
            self.outstanding = Some(sequence);
            self.start_ack_clock(now);
            return Ok(true);
        }
        Ok(false)
    }

    /// How long the worker may sleep before it must call `advance`.
    pub fn wait(&self, now: Instant, maximum: Duration) -> Duration {
        let staging = self.staging.as_ref().filter(|_| !self.staged_submitted);
        let maximum = staging.map_or(maximum, |staging| staging.wait(now, maximum));
        // A silence deadline that has passed awaits Session, not this worker.
        let silence = self.service.state().deadline().filter(|at| *at > now);
        [self.ack_deadline, silence]
            .into_iter()
            .flatten()
            .fold(maximum, |wait, at| {
                wait.min(at.saturating_duration_since(now))
            })
    }

    fn live(&mut self, now: Instant) -> Result<(), Errno> {
        self.advance(now)?;
        if self.is_revoked() {
            Err(Errno::ESTALE)
        } else {
            Ok(())
        }
    }

    /// The newest object, or `None` while a lock hides it.
    fn newest(&mut self) -> Result<Option<Arc<Object>>, Errno> {
        let (revision, state) = {
            let service = self.service.state();
            if !service.published() {
                return Ok(None);
            }
            service.current()
        };
        if let Some(object) = self.object.as_ref().filter(|o| o.revision == revision) {
            return Ok(Some(object.clone()));
        }
        let generation = self.object.as_ref().map_or(0, |o| o.generation) + 1;
        let bytes =
            encode_service_file_object(self.epoch, ServiceFileObject::System { generation, state })
                .map_err(|_| Errno::EIO)?;
        let object = Arc::new(Object {
            qid: self.service.0.qids.allocate(1)?,
            revision,
            generation,
            bytes,
        });
        self.object = Some(object.clone());
        Ok(Some(object))
    }

    fn event(&self, index: u64, event: ServiceFileEvent) -> Result<Vec<u8>, Errno> {
        let sequence = self
            .journal
            .next_sequence()
            .checked_add(index)
            .ok_or(Errno::ENOSPC)?;
        encode_service_file_event(self.epoch, sequence, event).map_err(|_| Errno::EIO)
    }

    fn start_ack_clock(&mut self, now: Instant) {
        if self.journal.position().records != 0 && self.ack_deadline.is_none() {
            let limit = Duration::from_millis(self.limits.ack_progress_timeout_ms.into());
            self.ack_deadline = Some(now + limit);
        }
    }

    fn submit(&mut self, data: &[u8], now: Instant) -> Result<(), Errno> {
        let submit = ServiceFileSubmit::decode(data).map_err(|_| Errno::EINVAL)?;
        if submit.connection_epoch != self.epoch {
            return Err(Errno::ESTALE);
        }
        let staging = self.staging.as_ref().ok_or(Errno::EINVAL)?;
        if staging.bytes.len() != submit.candidate_bytes as usize {
            return Err(Errno::EINVAL);
        }
        let (header, candidate) =
            decode_service_file_candidate(&staging.bytes).map_err(|_| Errno::EINVAL)?;
        if header.connection_epoch != self.epoch || header.submission_id != submit.submission_id {
            return Err(Errno::EINVAL);
        }
        // An exact repeat was already accepted, whatever has changed since.
        if let Some(accepted) = &self.accepted {
            if submit.submission_id == accepted.submission_id {
                return if staging.bytes == accepted.bytes {
                    Ok(())
                } else {
                    Err(Errno::EINVAL)
                };
            }
            if submit.submission_id < accepted.submission_id {
                return Err(Errno::ESTALE);
            }
        }
        if self.phase == Phase::Refused {
            return Err(Errno::EACCES);
        }
        let accepted = Accepted {
            submission_id: submit.submission_id,
            bytes: staging.bytes.clone(),
        };
        let receipt = self.journal.next_sequence();
        let submitted = self.event(
            0,
            ServiceFileEvent::Submitted {
                submission_id: submit.submission_id,
                candidate_kind: header.kind,
            },
        )?;
        match candidate {
            ServiceFileCandidate::Negotiate {
                minimum_revision,
                maximum_revision,
            } => {
                if self.negotiated() {
                    return Err(Errno::EINVAL);
                }
                let supported =
                    (minimum_revision..=maximum_revision).contains(&SERVICE_FILE_REVISION);
                self.negotiate(supported, submitted, now)?;
            }
            ServiceFileCandidate::SystemSnapshot {
                demand_generation,
                state,
            } => {
                if !self.negotiated() || self.profile == ServiceProfile::Reader {
                    return Err(Errno::EACCES);
                }
                let room = JournalBounds {
                    records: BOUNDS.records - 1,
                    bytes: BOUNDS.bytes - DEMAND_BYTES,
                };
                // Reserve the receipt first: a refusal must change neither.
                let receipt = self.journal.prepare(submitted, room)?;
                self.service
                    .state()
                    .submit(self.epoch, demand_generation, state, now)?;
                receipt.commit();
            }
        }
        self.accepted = Some(accepted);
        self.staged_submitted = true;
        self.receipt = Some(receipt);
        self.start_ack_clock(now);
        self.advance(now).map(drop)
    }

    fn negotiate(
        &mut self,
        supported: bool,
        submitted: Vec<u8>,
        now: Instant,
    ) -> Result<(), Errno> {
        let outcome = self.event(
            1,
            if supported {
                ServiceFileEvent::Negotiated(self.profile)
            } else {
                ServiceFileEvent::Refused
            },
        )?;
        let batch = self
            .journal
            .prepare_batch(vec![submitted, outcome], BOUNDS)?;
        if supported {
            let mut service = self.service.state();
            match self.profile {
                // An earlier provider connection has not ended yet.
                ServiceProfile::Provider(_) => service
                    .provider_ready(self.epoch, now)
                    .map_err(|_| Errno::EAGAIN)?,
                ServiceProfile::Reader => {
                    let readers = service.readers();
                    service.set_readers(readers + 1, now);
                }
            }
        }
        batch.commit();
        self.phase = if supported {
            Phase::Negotiated
        } else {
            Phase::Refused
        };
        Ok(())
    }

    fn acknowledge(&mut self, data: &[u8], now: Instant) -> Result<(), Errno> {
        let ack = ServiceFileAck::decode(data).map_err(|_| Errno::EINVAL)?;
        if ack.connection_epoch != self.epoch {
            return Err(Errno::ESTALE);
        }
        let bytes = self.reads.prepare_ack(&self.journal, ack.sequence)?;
        if self.journal.ack(ack.connection_epoch, ack.sequence)? {
            self.reads.commit_ack(ack.sequence, bytes);
            for waiting in [&mut self.receipt, &mut self.outstanding] {
                if waiting.is_some_and(|sequence| sequence <= ack.sequence) {
                    *waiting = None;
                }
            }
            self.ack_deadline = None;
            self.start_ack_clock(now);
            if self.phase == Phase::Refused && self.journal.position().records == 0 {
                self.revoke(now);
            }
        }
        self.advance(now).map(drop)
    }
}

impl Drop for ServiceFileExport {
    fn drop(&mut self) {
        self.revoke(Instant::now());
    }
}
