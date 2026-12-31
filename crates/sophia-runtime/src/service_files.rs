//! Custody for one admitted service connection, provider or reader. The
//! protected endpoint admits the connection and Session fixes its profile
//! before launch. The rules are those of `docs/sophia-service-files.md`.
use std::collections::BTreeMap;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_9p::connection::ConnectionId;
use sophia_9p::journal::{Journal, JournalBounds, Staging};
use sophia_protocol::service_files::*;

use crate::file_qids::FileQids;
use crate::journal_reads::JournalReads;
use crate::service_actions::VolumeActions;
use crate::service_session::{SessionService, Submitter};
use crate::service_state::{GrantedService, ServiceDemand, ServiceHealth};

mod connection;
mod content;
mod filesystem;
#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
mod inherited;
#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
pub use inherited::InheritedProvider;
#[cfg(target_os = "linux")]
mod transport;
pub use connection::{ServiceGrant, ServiceReader};
pub use content::Contents;
pub use filesystem::{ServiceFileAttachment, ServiceFileHandle, ServiceFileNode};
#[cfg(target_os = "linux")]
pub use transport::{ServiceFileTransport, ServiceTurn};

/// No owner here can reach a `power` provider yet. `settings` belong to one
/// component, so only a host made for one can serve them.
fn served(access: &ServiceAccess, host: &HostServices) -> bool {
    let provided = match access {
        ServiceAccess::Provider(service) => service.has_provider(),
        ServiceAccess::Reader { .. } => true,
    };
    let services = access.services();
    provided
        && !services.contains(&ServiceId::Power)
        && (host.1.is_some() || !services.contains(&ServiceId::Settings))
}

/// Every host service, shared by the providers, the readers and Session. A
/// change made through one connection is visible to every other at once; its
/// owner then calls `advance` on each export so that it is announced.
/// The second part is the component whose `settings` it can read.
#[derive(Clone)]
pub struct HostServices(Arc<Shared>, Option<Arc<str>>);

/// The state of each service. One without a provider only ever waits.
pub struct HostState {
    pub system: GrantedService<SystemFacts>,
    pub battery: GrantedService<BatteryFacts>,
    pub network: GrantedService<NetworkFacts>,
    volume: GrantedService<VolumeFacts>,
    /// Told of every change to `volume`.
    actions: VolumeActions,
    /// Supplied by Session, so it has no provider, demand or silence limit.
    pub session: SessionService,
    theme: Contents,
    /// By the identity of the component that each belongs to.
    settings: BTreeMap<Arc<str>, Contents>,
    /// A lock holds back new contents but withdraws none.
    locked: bool,
}

/// Applies the same call to one service, whatever its facts are. A service that
/// is not served has no state, and gives the last value instead.
macro_rules! service {
    ($state:expr, $id:expr, $service:ident => $call:expr, $unserved:expr) => {
        match $id {
            ServiceId::System => {
                let $service = &mut $state.system;
                $call
            }
            ServiceId::Battery => {
                let $service = &mut $state.battery;
                $call
            }
            ServiceId::Volume => {
                let $service = &mut $state.volume;
                $call
            }
            ServiceId::Network => {
                let $service = &mut $state.network;
                $call
            }
            ServiceId::Session | ServiceId::Power | ServiceId::Theme | ServiceId::Settings => {
                $unserved
            }
        }
    };
}

impl HostState {
    /// A lock withdraws every fact in this call. `theme` and `settings` are the
    /// operator's own files, so they stay.
    pub fn set_locked(&mut self, locked: bool, now: Instant) {
        self.system.set_locked(locked, now);
        self.battery.set_locked(locked, now);
        self.volume.set_locked(locked, now);
        self.network.set_locked(locked, now);
        self.session.set_locked(locked, now);
        self.locked = locked;
        if locked {
            self.actions.locked();
        }
        self.track();
    }

    pub fn volume(&self) -> &GrantedService<VolumeFacts> {
        &self.volume
    }

    fn track(&mut self) {
        self.actions.track(&self.volume.current().1);
    }

    pub fn demand(&mut self, service: ServiceId) -> Option<ServiceDemand> {
        service!(self, service, service => service.demand(), None)
    }

    pub fn expire(&mut self, service: ServiceId, now: Instant) -> ServiceHealth {
        let health =
            service!(self, service, service => service.expire(now), ServiceHealth::Running);
        self.track();
        health
    }

    fn expire_all(&mut self, now: Instant) {
        self.system.expire(now);
        self.battery.expire(now);
        self.volume.expire(now);
        self.network.expire(now);
        self.track();
        self.actions.expire(now);
    }

    /// The next silence limit that has not passed.
    fn deadline(&self, now: Instant) -> Option<Instant> {
        [
            self.system.deadline(),
            self.battery.deadline(),
            self.volume.deadline(),
            self.network.deadline(),
            self.actions.deadline(),
        ]
        .into_iter()
        .flatten()
        .filter(|at| *at > now)
        .min()
    }

    /// A reader of this service arrived or left.
    fn count_reader(&mut self, service: ServiceId, arrived: bool, now: Instant) {
        service!(self, service, service => {
            let readers = service.readers();
            service.set_readers(if arrived { readers + 1 } else { readers - 1 }, now);
        }, ());
        self.track();
    }

    fn provider_ended(&mut self, service: ServiceId, epoch: u64) {
        service!(self, service, service => service.provider_ended(epoch), ());
        if service == ServiceId::Volume {
            self.actions.provider_ended();
            self.track();
        }
    }
}

struct Shared {
    state: Mutex<HostState>,
    qids: FileQids,
    /// Never repeats, so nothing a replaced connection sent can match a later one.
    epochs: FileQids,
    /// Open connections from programs that a namespace recipe started.
    recipe_readers: AtomicUsize,
}

impl HostServices {
    pub fn new(locked: bool) -> Self {
        let shared = Shared {
            state: Mutex::new(HostState {
                system: GrantedService::new(ServiceId::System, locked),
                battery: GrantedService::new(ServiceId::Battery, locked),
                volume: GrantedService::new(ServiceId::Volume, locked),
                network: GrantedService::new(ServiceId::Network, locked),
                actions: VolumeActions::new(),
                session: SessionService::new(locked),
                theme: Contents::default(),
                settings: BTreeMap::new(),
                locked,
            }),
            qids: FileQids::default(),
            epochs: FileQids::default(),
            recipe_readers: AtomicUsize::new(0),
        };
        Self(Arc::new(shared), None)
    }

    /// Every operation on the state completes or changes nothing, so a panic
    /// elsewhere in a holder leaves it usable.
    pub fn state(&self) -> MutexGuard<'_, HostState> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const BOUNDS: JournalBounds = JournalBounds {
    records: SERVICE_FILE_JOURNAL_RECORDS as usize,
    bytes: SERVICE_FILE_JOURNAL_BYTES as usize,
};
/// Room kept for one `Demand`, so receipts cannot hide a change of demand.
const DEMAND_BYTES: usize = SERVICE_FILE_HEADER_BYTES + ServiceFileKind::Demand.body_bytes();
const ROOM: JournalBounds = JournalBounds {
    records: BOUNDS.records - 1,
    bytes: BOUNDS.bytes - DEMAND_BYTES,
};

struct Object {
    qid: u64,
    revision: u64,
    generation: u64,
    bytes: Vec<u8>,
    /// What follows `bytes` in the record. Only `theme` and `settings` have any.
    contents: Arc<[u8]>,
}

impl Object {
    fn size(&self) -> usize {
        self.bytes.len() + self.contents.len()
    }
}

/// What this connection has been told about one service. A provider has one, for
/// its demand. A reader has one for each grant.
struct Told {
    service: ServiceId,
    /// The demand generation or object revision last journalled.
    announced: u64,
    /// That announcement's sequence until it is acknowledged.
    outstanding: Option<u64>,
    object: Option<Arc<Object>>,
    object_open: bool,
}

/// What Session fixed for a connection before launch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ServiceAccess {
    Provider(ServiceId),
    /// The services it may read, and those of them whose actions it may use.
    Reader {
        services: Vec<ServiceId>,
        actions: Vec<ServiceId>,
    },
}

impl ServiceAccess {
    fn profile(&self) -> ServiceProfile {
        match self {
            Self::Provider(service) => ServiceProfile::Provider(*service),
            Self::Reader { .. } => ServiceProfile::Reader,
        }
    }

    fn services(&self) -> &[ServiceId] {
        match self {
            Self::Provider(service) => std::slice::from_ref(service),
            Self::Reader { services, .. } => services,
        }
    }

    fn actions(&self) -> &[ServiceId] {
        match self {
            Self::Provider(_) => &[],
            Self::Reader { actions, .. } => actions,
        }
    }
}

struct Accepted {
    submission_id: u64,
    bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Greeting,
    /// With the selected revision.
    Negotiated(u16),
    Refused,
    Revoked,
}

pub struct ServiceFileExport {
    epoch: u64,
    profile: ServiceProfile,
    /// The services whose actions this reader may use.
    acts: Vec<ServiceId>,
    /// The same for every connection of one component.
    component: u64,
    /// The last `Perform` that a waiting read was woken for.
    woken_for: u64,
    service: HostServices,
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
    told: Vec<Told>,
}

impl ServiceFileExport {
    pub fn new(
        access: &ServiceAccess,
        limits: ServiceFileLimits,
        service: HostServices,
    ) -> Result<Self, Errno> {
        if !served(access, &service) {
            return Err(Errno::EINVAL);
        }
        let profile = access.profile();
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
            acts: access.actions().to_vec(),
            component: epoch,
            woken_for: 0,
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
            told: access
                .services()
                .iter()
                .map(|service| Told {
                    service: *service,
                    announced: 0,
                    outstanding: None,
                    object: None,
                    object_open: false,
                })
                .collect(),
        })
    }

    /// Session refuses a component's next question for a while after one was
    /// cancelled. A new connection does not end that wait.
    pub fn set_component(&mut self, component: u64) {
        self.component = component;
    }

    pub fn negotiated(&self) -> bool {
        self.selected().is_some()
    }

    fn may_act(&self, service: ServiceId) -> bool {
        self.acts.contains(&service) && self.speaks(service)
    }

    fn selected(&self) -> Option<u16> {
        match self.phase {
            Phase::Negotiated(revision) => Some(revision),
            _ => None,
        }
    }

    /// Whether the selected revision has this service.
    fn speaks(&self, service: ServiceId) -> bool {
        self.selected()
            .is_some_and(|revision| revision >= service.revision())
    }

    fn told(&mut self, service: ServiceId) -> Option<&mut Told> {
        self.told.iter_mut().find(|told| told.service == service)
    }

    pub fn is_revoked(&self) -> bool {
        self.phase == Phase::Revoked
    }

    /// End every use of this connection and what it lent to the service.
    pub fn revoke(&mut self, now: Instant) {
        if self.negotiated() {
            let mut service = self.service.state();
            match self.profile {
                ServiceProfile::Provider(id) => {
                    service.provider_ended(id, self.epoch);
                }
                ServiceProfile::Reader => {
                    for told in self.told.iter().filter(|told| self.speaks(told.service)) {
                        service.count_reader(told.service, false, now);
                    }
                    service.actions.reader_ended(self.epoch);
                    service.session.reader_ended(self.epoch);
                }
            }
        }
        self.phase = Phase::Revoked;
        self.staging = None;
        for told in &mut self.told {
            told.object = None;
        }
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
        self.service.state().expire_all(now);
        if !self.negotiated() {
            return Ok(false);
        }
        let mut journalled = false;
        for index in 0..self.told.len() {
            if self.speaks(self.told[index].service) {
                journalled |= self.announce(index, now)?;
            }
        }
        journalled |= match self.profile {
            ServiceProfile::Provider(ServiceId::Volume) => self.wake_for_action(),
            ServiceProfile::Provider(_) => false,
            ServiceProfile::Reader => {
                self.report_action(ServiceId::Volume, now)?
                    | self.report_action(ServiceId::Session, now)?
            }
        };
        Ok(journalled)
    }

    /// True once for each action, so that a waiting read is tried again. That
    /// read journals it.
    fn wake_for_action(&mut self) -> bool {
        let waiting = self.service.state().actions.waiting();
        match waiting {
            Some((id, _)) if id != self.woken_for => {
                self.woken_for = id;
                true
            }
            _ => false,
        }
    }

    /// Journal a waiting action for the provider that is reading to the end of
    /// its journal. Until then the action can still be withdrawn, because
    /// nothing leaves a journal once it is there.
    fn perform(&mut self, offset: u64, count: u32, now: Instant) -> Result<(), Errno> {
        let whole = SERVICE_FILE_HEADER_BYTES + ServiceFileKind::Perform.body_bytes();
        if self.profile != ServiceProfile::Provider(ServiceId::Volume)
            || !self.negotiated()
            || offset != self.journal.position().tail
            || (count as usize) < whole
        {
            return Ok(());
        }
        let mut state = self.service.state();
        let Some((action_id, action)) = state.actions.waiting() else {
            return Ok(());
        };
        let bytes = self.event(0, ServiceFileEvent::Perform { action_id, action })?;
        match self.journal.prepare(bytes, ROOM) {
            Ok(event) => event.commit(),
            // The provider must acknowledge something first.
            Err(Errno::EAGAIN) => return Ok(()),
            Err(error) => return Err(error),
        };
        state.actions.performed();
        drop(state);
        self.start_ack_clock(now);
        Ok(())
    }

    /// Tell this reader how its action ended, once its journal has room.
    fn report_action(&mut self, service: ServiceId, now: Instant) -> Result<bool, Errno> {
        let mut state = self.service.state();
        let result = match service {
            ServiceId::Session => state.session.result(self.epoch),
            _ => state.actions.result(self.epoch),
        };
        let Some((submission_id, outcome)) = result else {
            return Ok(false);
        };
        let result = ServiceFileEvent::ActionResult {
            submission_id,
            outcome,
        };
        let bytes = self.event(0, result)?;
        match self.journal.prepare(bytes, ROOM) {
            Ok(event) => event.commit(),
            Err(Errno::EAGAIN) => return Ok(false),
            Err(error) => return Err(error),
        };
        match service {
            ServiceId::Session => state.session.told(self.epoch),
            _ => state.actions.told(self.epoch),
        }
        drop(state);
        self.start_ack_clock(now);
        Ok(true)
    }

    fn announce(&mut self, index: usize, now: Instant) -> Result<bool, Errno> {
        let service = self.told[index].service;
        let event = match self.profile {
            ServiceProfile::Provider(_) => {
                let demand = self.service.state().demand(service).ok_or(Errno::ESTALE)?;
                (demand.generation != self.told[index].announced).then_some((
                    demand.generation,
                    ServiceFileEvent::Demand {
                        generation: demand.generation,
                        active: demand.active,
                    },
                ))
            }
            ServiceProfile::Reader => self.newest(index)?.and_then(|object| {
                (object.revision != self.told[index].announced).then_some((
                    object.revision,
                    ServiceFileEvent::ObjectPublished {
                        service,
                        generation: object.generation,
                        qid_path: object.qid,
                    },
                ))
            }),
        };
        // One announcement at a time. Changes meanwhile collapse into the
        // newest, which this publishes once the last is acknowledged.
        if let Some((announced, event)) = event
            && self.told[index].outstanding.is_none()
        {
            let sequence = self.journal.next_sequence();
            let bytes = self.event(0, event)?;
            self.journal.prepare(bytes, BOUNDS)?.commit();
            self.told[index].announced = announced;
            self.told[index].outstanding = Some(sequence);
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
        let silence = self.service.state().deadline(now);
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

    /// The newest object of one service, or `None` while a lock hides it.
    fn newest(&mut self, index: usize) -> Result<Option<Arc<Object>>, Errno> {
        let service = self.told[index].service;
        if matches!(service, ServiceId::Theme | ServiceId::Settings) {
            return self.newest_contents(index);
        }
        let last = self.told[index].object.as_ref();
        let generation = last.map_or(0, |object| object.generation) + 1;
        let (revision, object) = {
            let state = self.service.state();
            match service {
                ServiceId::System if state.system.published() => {
                    let (revision, state) = state.system.current();
                    (revision, ServiceFileObject::System { generation, state })
                }
                ServiceId::Battery if state.battery.published() => {
                    let (revision, state) = state.battery.current();
                    (revision, ServiceFileObject::Battery { generation, state })
                }
                ServiceId::Volume if state.volume.published() => {
                    let (revision, volume) = state.volume.current();
                    let object = ServiceFileObject::Volume {
                        generation,
                        target_generation: state.actions.target(),
                        state: volume,
                    };
                    (revision, object)
                }
                ServiceId::Network if state.network.published() => {
                    let (revision, state) = state.network.current();
                    (revision, ServiceFileObject::Network { generation, state })
                }
                ServiceId::Session if state.session.published() => {
                    let (revision, session) = state.session.current();
                    let object = ServiceFileObject::Session {
                        generation,
                        target_generation: revision,
                        state: session,
                    };
                    (revision, object)
                }
                _ => return Ok(None),
            }
        };
        if let Some(object) = last.filter(|object| object.revision == revision) {
            return Ok(Some(object.clone()));
        }
        let bytes = encode_service_file_object(self.epoch, object).map_err(|_| Errno::EIO)?;
        self.keep(index, revision, generation, bytes, Arc::default())
            .map(Some)
    }

    fn keep(
        &mut self,
        index: usize,
        revision: u64,
        generation: u64,
        bytes: Vec<u8>,
        contents: Arc<[u8]>,
    ) -> Result<Arc<Object>, Errno> {
        let object = Arc::new(Object {
            qid: self.service.0.qids.allocate(1)?,
            revision,
            generation,
            bytes,
            contents,
        });
        self.told[index].object = Some(object.clone());
        Ok(object)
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
                let oldest = match self.profile {
                    ServiceProfile::Provider(service) => service.revision(),
                    ServiceProfile::Reader => 1,
                };
                let revision = maximum_revision.min(SERVICE_FILE_REVISION);
                let supported = revision >= minimum_revision.max(oldest);
                self.negotiate(supported.then_some(revision), submitted, now)?;
            }
            ServiceFileCandidate::VolumeAction {
                target_generation,
                action,
            } => {
                if !self.may_act(ServiceId::Volume) {
                    return Err(Errno::EACCES);
                }
                // Reserve the receipt first: a refusal must change neither.
                let receipt = self.journal.prepare(submitted, ROOM)?;
                let mut state = self.service.state();
                let HostState {
                    volume, actions, ..
                } = &mut *state;
                let reader = (self.epoch, submit.submission_id);
                actions.submit(reader, target_generation, action, &volume.current().1, now)?;
                drop(state);
                receipt.commit();
            }
            ServiceFileCandidate::ActionOutcome { action_id, outcome } => {
                if !self.negotiated() || self.profile != ServiceProfile::Provider(ServiceId::Volume)
                {
                    return Err(Errno::EACCES);
                }
                let receipt = self.journal.prepare(submitted, ROOM)?;
                self.service.state().actions.answer(action_id, outcome)?;
                receipt.commit();
            }
            ServiceFileCandidate::SessionAction {
                target_generation,
                action,
            } => {
                if !self.may_act(ServiceId::Session) {
                    return Err(Errno::EACCES);
                }
                let receipt = self.journal.prepare(submitted, ROOM)?;
                let from = Submitter {
                    connection: self.epoch,
                    submission: submit.submission_id,
                    component: self.component,
                };
                self.service
                    .state()
                    .session
                    .submit(from, target_generation, action, now)?;
                receipt.commit();
            }
            ServiceFileCandidate::PowerSnapshot { .. }
            | ServiceFileCandidate::PowerAction { .. } => return Err(Errno::EACCES),
            snapshot => {
                let service = match snapshot {
                    ServiceFileCandidate::SystemSnapshot { .. } => ServiceId::System,
                    ServiceFileCandidate::BatterySnapshot { .. } => ServiceId::Battery,
                    ServiceFileCandidate::VolumeSnapshot { .. } => ServiceId::Volume,
                    ServiceFileCandidate::NetworkSnapshot { .. } => ServiceId::Network,
                    _ => return Err(Errno::EINVAL),
                };
                if !self.negotiated() || self.profile != ServiceProfile::Provider(service) {
                    return Err(Errno::EACCES);
                }
                // Reserve the receipt first: a refusal must change neither.
                let receipt = self.journal.prepare(submitted, ROOM)?;
                let mut services = self.service.state();
                match snapshot {
                    ServiceFileCandidate::SystemSnapshot {
                        demand_generation,
                        state,
                    } => services
                        .system
                        .submit(self.epoch, demand_generation, state, now)?,
                    ServiceFileCandidate::BatterySnapshot {
                        demand_generation,
                        state,
                    } => services
                        .battery
                        .submit(self.epoch, demand_generation, state, now)?,
                    ServiceFileCandidate::VolumeSnapshot {
                        demand_generation,
                        state,
                    } => {
                        services
                            .volume
                            .submit(self.epoch, demand_generation, state, now)?;
                        services.track();
                    }
                    ServiceFileCandidate::NetworkSnapshot {
                        demand_generation,
                        state,
                    } => services
                        .network
                        .submit(self.epoch, demand_generation, state, now)?,
                    _ => return Err(Errno::EINVAL),
                }
                drop(services);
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
        revision: Option<u16>,
        submitted: Vec<u8>,
        now: Instant,
    ) -> Result<(), Errno> {
        let outcome = self.event(
            1,
            revision.map_or(ServiceFileEvent::Refused, |revision| {
                ServiceFileEvent::Negotiated {
                    revision,
                    profile: self.profile,
                }
            }),
        )?;
        let batch = self
            .journal
            .prepare_batch(vec![submitted, outcome], BOUNDS)?;
        if let Some(revision) = revision {
            let mut service = self.service.state();
            match self.profile {
                // An earlier provider connection has not ended yet.
                ServiceProfile::Provider(id) => {
                    service!(service, id, service => service.provider_ready(self.epoch, now), Err(Errno::EINVAL))
                        .map_err(|_| Errno::EAGAIN)?
                }
                ServiceProfile::Reader => {
                    for told in &self.told {
                        if revision >= told.service.revision() {
                            service.count_reader(told.service, true, now);
                        }
                    }
                }
            }
        }
        batch.commit();
        self.phase = revision.map_or(Phase::Refused, Phase::Negotiated);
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
            let told = self.told.iter_mut().map(|told| &mut told.outstanding);
            for waiting in told.chain([&mut self.receipt]) {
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
