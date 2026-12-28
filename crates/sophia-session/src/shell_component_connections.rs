//! Bounded Session connection ownership. Process launch, role-specific service,
//! focus and native composition are separate owners, not inferred from a socket.
use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

use sophia_config::{MAX_SHELL_COMPONENTS, ShellComponentRole, ShellTransportSelection};
use sophia_protocol::{ContentGrant, ContentLimits, ShellV1ServerWelcome};
use sophia_runtime::{
    ContentEpochAccounting, ContentEpochRegistry, ContentReconnectAllowance,
    ContentReconnectBudget, ContentStoreError, ContentStoreProfile, ProtectionDomainEvidence,
    ShellComponentTransport, ShellContentAdmissionPolicy, ShellTransportConnection,
    ShellTransportError, content_reconnect_allowance, select_reconnect_limits,
};

const MIB: u64 = 1024 * 1024;
#[cfg(feature = "experimental-shell-capture")]
mod capture;
mod fd_readiness;
mod limits;
#[cfg(feature = "experimental-panel-transfer")]
mod panel;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod sheet;
pub(crate) use fd_readiness::ComponentFdReadiness;
use fd_readiness::FdRole;
use limits::{record_reconnect_budget, role_limits};
pub(crate) mod images;
pub(crate) use images::content_now_msec;
mod tests;
// G3-5b/c: the combined row, its consumption and its controlled driver;
// feature-compiled, with no production row until gate 4.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session"
))]
pub(crate) mod combined_row;

/// The image owner's renderer plan. With the combined feature one worker
/// serves both paths; the owner pass admits combined jobs from gate 4 C3.
#[cfg(feature = "experimental-combined-frame-job")]
type ImagePlan = sophia_backend_live::CombinedRenderPlan;
#[cfg(not(feature = "experimental-combined-frame-job"))]
type ImagePlan = sophia_runtime::NoCombinedPlan;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ComponentConnectionKey {
    pub slot: usize,
    pub grant: ContentGrant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentConnectionPhase {
    Reserved,
    Negotiating,
    Connected,
    Revoked,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ComponentConnectionError {
    InvalidSelection,
    UnknownComponent,
    StaleAttempt,
    Busy,
    EpochExhausted,
    Transport(ShellTransportError),
}
impl From<ShellTransportError> for ComponentConnectionError {
    fn from(value: ShellTransportError) -> Self {
        Self::Transport(value)
    }
}
impl From<ContentStoreError> for ComponentConnectionError {
    fn from(value: ContentStoreError) -> Self {
        Self::Transport(value.into())
    }
}
impl std::fmt::Display for ComponentConnectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ComponentConnectionError {}

struct Connection {
    #[cfg(feature = "experimental-panel-transfer")]
    trial: Option<panel::Trial>,
    // Keep one cause through replacement. A successor never inherits it.
    #[cfg(feature = "experimental-panel-transfer")]
    ended_trial: Option<(ContentGrant, &'static str)>,
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    release_monitor: Option<panel::ReleaseMonitor>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet: sheet::Sheet,
    id: String,
    role: ShellComponentRole,
    transport: ShellComponentTransport,
    /// Fixed at registration; a replacement epoch keeps the same wire.
    wire: ShellTransportSelection,
    attempt: Option<(ContentGrant, ComponentConnectionPhase)>,
    readiness: Cell<
        Option<(
            ComponentConnectionKey,
            sophia_runtime::ShellReadinessObservation,
        )>,
    >,
    limits: Option<ContentLimits>,
    images: Option<sophia_runtime::ShellIsbImageOwner<ImagePlan>>,
    /// Beside `images`, for the same lifetime: every attempt in this slot
    /// reuses it, and stop, close and replacement never drop it (G3-5b R1).
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    combined: combined_row::CombinedRow,
    /// DRM device number of this slot's independently granted render node.
    /// Only such a slot may be offered DMA-BUF capture.
    #[cfg(feature = "experimental-shell-capture")]
    capture_device: Option<u64>,
}

/// Bounded registration for one component in the owner's combined poll set.
struct ComponentWait<'a> {
    key: ComponentConnectionKey,
    start: usize,
    end: usize,
    subscription: sophia_runtime::ShellReadinessSubscription,
    target: &'a Cell<
        Option<(
            ComponentConnectionKey,
            sophia_runtime::ShellReadinessObservation,
        )>,
    >,
}

/// One wait's component registrations and the role of each component
/// descriptor, in the order [`ShellComponentConnections::subscribe_wait`]
/// appended them.
pub struct ComponentWaits<'a> {
    connections: smallvec::SmallVec<[ComponentWait<'a>; MAX_SHELL_COMPONENTS]>,
    start: usize,
    roles: smallvec::SmallVec<[FdRole; 64]>,
    readiness: &'a Cell<ComponentFdReadiness>,
}

impl ComponentWaits<'_> {
    /// Subscribed connections, excluding unsubscribed descriptors.
    pub fn len(&self) -> usize {
        self.connections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.connections.is_empty()
    }

    /// Call once after the wait that polled the subscribed slice. Returns the
    /// wait's joint cause bits (`owner_wait_causes`), including any ready
    /// descriptor in `fds` outside the component slice.
    pub fn observe(self, fds: &[rustix::event::PollFd<'_>]) -> u8 {
        let component = self.start..self.start + self.roles.len();
        let ready = self.roles.iter().enumerate().map(|(index, &role)| {
            let fired = fds
                .get(self.start + index)
                .is_some_and(|fd| !fd.revents().is_empty());
            (role, fired)
        });
        let (readiness, mut causes) = self.readiness.get().add_observed(ready);
        self.readiness.set(readiness);
        if fds
            .iter()
            .enumerate()
            .any(|(index, fd)| !component.contains(&index) && !fd.revents().is_empty())
        {
            causes |= crate::owner_wait_causes::FD;
        }
        for wait in self.connections {
            wait.observe(fds);
        }
        causes
    }
}

impl ComponentWait<'_> {
    fn observe(self, fds: &[rustix::event::PollFd<'_>]) {
        let observation = fds
            .get(self.start..self.end)
            .and_then(|fds| self.subscription.observe(fds));
        self.target
            .set(observation.map(|observation| (self.key, observation)));
    }
}

/// One bounded registry for independent connections, with attempt identities burned
/// before reservation. This owner must outlive all connection service borrows
/// and be retained with unresolved content owners on shutdown. Collection never
/// substitutes for native/resource consumer disposition.
pub struct ShellComponentConnections {
    connections: Vec<Connection>,
    epochs: ContentEpochRegistry,
    next_connection: u64,
    next_content: u64,
    cursor: usize,
    connections_have_dock: bool,
    frame_transactions: bool,
    #[cfg(feature = "experimental-native-frame-transaction")]
    frame_terminal_only: bool,
    #[cfg(feature = "experimental-native-frame-transaction")]
    frame_lean: bool,
    #[cfg(feature = "experimental-shell-capture")]
    capture: Option<crate::shell_capture_owner::Owner>,
    #[cfg(feature = "experimental-shell-capture")]
    capture_link: capture::endpoint::Link,
    #[cfg(feature = "experimental-shell-capture")]
    capture_sources: capture::source::Sources,
    #[cfg(feature = "experimental-shell-capture")]
    capture_intake: capture::intake::Intake,
    fd_readiness: Cell<ComponentFdReadiness>,
}

pub type ComponentNegotiationEvent = (
    ComponentConnectionKey,
    Result<ShellV1ServerWelcome, ShellTransportError>,
);

impl ShellComponentConnections {
    /// Clock for role resource service and image jobs, including retired
    /// epochs. Callers must not restart it when replacing a component.
    pub fn content_clock_msec(&self) -> u64 {
        content_now_msec()
    }

    pub fn new() -> Result<Self, ComponentConnectionError> {
        Ok(Self {
            connections: Vec::with_capacity(MAX_SHELL_COMPONENTS),
            epochs: ContentEpochRegistry::with_active_capacity(64 * MIB, MAX_SHELL_COMPONENTS)?,
            next_connection: 1,
            next_content: 1,
            cursor: 0,
            connections_have_dock: false,
            frame_transactions: false,
            #[cfg(feature = "experimental-native-frame-transaction")]
            frame_terminal_only: false,
            #[cfg(feature = "experimental-native-frame-transaction")]
            frame_lean: false,
            #[cfg(feature = "experimental-shell-capture")]
            capture: None,
            #[cfg(feature = "experimental-shell-capture")]
            capture_link: capture::endpoint::Link::default(),
            #[cfg(feature = "experimental-shell-capture")]
            capture_sources: capture::source::Sources::default(),
            #[cfg(feature = "experimental-shell-capture")]
            capture_intake: capture::intake::Intake::default(),
            fd_readiness: Cell::default(),
        })
    }

    /// Permit SFT for the selected bar's authenticated epochs, before launch.
    /// Other roles retain ordinary negotiation; each epoch still needs peer opt-in.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        if self
            .connections
            .iter()
            .any(|connection| connection.attempt.is_some())
        {
            return Err(ComponentConnectionError::Busy);
        }
        if !self
            .connections
            .iter()
            .any(|connection| connection.role == ShellComponentRole::Bar)
        {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        self.frame_transactions = true;
        Ok(())
    }

    /// Permit terminal-only notices for SFT bars, before any attempt is reserved.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_terminal_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        self.enable_frame_transactions()?;
        self.frame_terminal_only = true;
        Ok(())
    }

    /// Permit lean commits (bit 20) for SFT bars; implies terminal-only.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_lean_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        self.enable_terminal_frame_transactions()?;
        self.frame_lean = true;
        Ok(())
    }

    /// Register a selected role before launch. The directory belongs to this
    /// endpoint. Neither the role nor expected UID is protection evidence.
    pub fn add(
        &mut self,
        id: &str,
        role: ShellComponentRole,
        directory: &Path,
        uid: u32,
    ) -> Result<usize, ComponentConnectionError> {
        self.add_with_transport(id, role, directory, uid, ShellTransportSelection::default())
    }

    /// As [`Self::add`], with the operator's startup wire for this component.
    /// The selection is data: it changes neither admission nor grants.
    pub fn add_with_transport(
        &mut self,
        id: &str,
        role: ShellComponentRole,
        directory: &Path,
        uid: u32,
        wire: ShellTransportSelection,
    ) -> Result<usize, ComponentConnectionError> {
        if role == ShellComponentRole::Descriptor
            || self.next_connection != 1
            || self.connections.len() == MAX_SHELL_COMPONENTS
            || id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || self
                .connections
                .iter()
                .any(|c| c.id == id || c.role == role)
        {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        let transport = ShellComponentTransport::bind_for_supervised_uid(directory, uid)?;
        let slot = self.connections.len();
        self.connections_have_dock |= role == ShellComponentRole::Dock;
        self.connections.push(Connection {
            id: id.into(),
            role,
            transport,
            wire,
            attempt: None,
            readiness: Cell::new(None),
            limits: None,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet: Default::default(),
            images: None,
            #[cfg(feature = "experimental-panel-transfer")]
            trial: None,
            #[cfg(feature = "experimental-panel-transfer")]
            ended_trial: None,
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            release_monitor: None,
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session"
            ))]
            combined: Default::default(),
            #[cfg(feature = "experimental-shell-capture")]
            capture_device: None,
        });
        Ok(slot)
    }

    pub fn transport_selection(
        &self,
        slot: usize,
    ) -> Result<ShellTransportSelection, ComponentConnectionError> {
        Ok(self
            .connections
            .get(slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?
            .wire)
    }

    pub fn socket_path(&self, slot: usize) -> Result<&Path, ComponentConnectionError> {
        Ok(self
            .connections
            .get(slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?
            .transport
            .socket_path())
    }

    /// Called before preparing/spawning the protected process. A refusal burns
    /// both allocated epoch numbers, but never alters the neighboring owner.
    /// A launch failure must close this exact returned key before replacement.
    pub fn reserve_attempt(
        &mut self,
        slot: usize,
    ) -> Result<ComponentConnectionKey, ComponentConnectionError> {
        let count = self.connections.len();
        let frame_with_edge = self.frame_transactions
            && self
                .connections
                .iter()
                .any(|c| c.role == ShellComponentRole::Edge);
        let connection = self
            .connections
            .get_mut(slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?;
        if connection
            .attempt
            .is_some_and(|(_, phase)| phase != ComponentConnectionPhase::Revoked)
        {
            return Err(ComponentConnectionError::Busy);
        }
        let next_connection = self
            .next_connection
            .checked_add(1)
            .ok_or(ComponentConnectionError::EpochExhausted)?;
        let next_content = self
            .next_content
            .checked_add(1)
            .ok_or(ComponentConnectionError::EpochExhausted)?;
        let grant = ContentGrant {
            connection_epoch: self.next_connection,
            content_grant_epoch: self.next_content,
        };
        self.next_connection = next_connection;
        self.next_content = next_content;
        let profile = match connection.role {
            ShellComponentRole::Descriptor => {
                return Err(ComponentConnectionError::InvalidSelection);
            }
            ShellComponentRole::Bar => ContentStoreProfile::Legacy,
            ShellComponentRole::Dock => ContentStoreProfile::PersistentCatalog,
            ShellComponentRole::Edge => ContentStoreProfile::Edge,
            ShellComponentRole::ApplicationLauncher => ContentStoreProfile::NativeLauncher,
        };
        // add() enforces unique roles and locks the role set before the first
        // attempt. Thus this immutable nominal envelope has exactly one profile
        // owner, including every retained predecessor of a reduced successor.
        let nominal = role_limits(
            grant,
            connection.role,
            self.connections_have_dock,
            count,
            frame_with_edge,
        );
        self.epochs.collect();
        let budget = self.epochs.reconnect_budget(profile);
        let allowance = content_reconnect_allowance(&nominal, budget)?;
        let result = select_reconnect_limits(&nominal, budget)
            .map_err(ShellTransportError::from)
            .and_then(|limits| {
                connection.transport.reserve_content_with_profile(
                    &mut self.epochs,
                    limits.clone(),
                    profile,
                )?;
                Ok(limits)
            });
        match result {
            Ok(limits) => {
                // A missing reduction notice must not look like a full reservation.
                tracing::debug!(
                    target: "sophia_retirement",
                    "sophia_shell_content_reservation schema=1 slot={slot} connection_epoch={} content_grant_epoch={} own_retired_bytes={} staging_bytes={} resident_bytes={} retiring_bytes={}",
                    grant.connection_epoch,
                    grant.content_grant_epoch,
                    budget.own_retired_bytes,
                    limits.max_staging_bytes,
                    limits.max_resident_bytes,
                    limits.max_retiring_bytes,
                );
                if limits != nominal {
                    record_reconnect_budget(
                        slot,
                        connection.role,
                        &nominal,
                        budget,
                        allowance,
                        Some(&limits),
                    );
                }
                connection.limits = Some(limits);
            }
            Err(error) => {
                if matches!(
                    error,
                    ShellTransportError::ContentStore(ContentStoreError::Budget)
                ) {
                    record_reconnect_budget(
                        slot,
                        connection.role,
                        &nominal,
                        budget,
                        allowance,
                        None,
                    );
                }
                return Err(error.into());
            }
        }
        #[cfg(feature = "experimental-panel-transfer")]
        {
            connection.trial = None;
        }
        connection.attempt = Some((grant, ComponentConnectionPhase::Reserved));
        Ok(ComponentConnectionKey { slot, grant })
    }

    pub fn begin_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ComponentConnectionError> {
        self.begin_admitted_negotiation(key, evidence, timeout, policy, None)
    }

    pub fn begin_authenticated_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        factory: Box<dyn sophia_runtime::authenticated_files::FileAuthenticationFactory>,
    ) -> Result<(), ComponentConnectionError> {
        self.begin_admitted_negotiation(key, evidence, timeout, policy, Some(factory))
    }

    fn begin_admitted_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        factory: Option<Box<dyn sophia_runtime::authenticated_files::FileAuthenticationFactory>>,
    ) -> Result<(), ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)?;
        let connection = &mut self.connections[key.slot];
        let authenticated = factory.is_some();
        let admission = match factory {
            Some(factory) => connection
                .transport
                .authorize_authenticated_peer(evidence, factory),
            None => connection.transport.authorize_protected_peer(evidence),
        };
        #[cfg(feature = "experimental-shell-capture")]
        let capture = self.capture_config(key.slot);
        #[cfg(not(feature = "experimental-shell-capture"))]
        let capture = None;
        let connection = &mut self.connections[key.slot];
        let result = admission.and_then(|()| {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            if connection.sheet != sheet::Sheet::Ordinary {
                if connection.sheet != sheet::Sheet::Selected(key.grant) {
                    return Err(ShellTransportError::WrongContentGrant);
                }
                return connection.transport.begin_sheet_file_negotiation(
                    &self.epochs,
                    key.grant.connection_epoch,
                    timeout,
                    policy,
                );
            }
            #[cfg(feature = "experimental-panel-transfer")]
            if connection.trial.is_some() {
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=protected slot={} connection_epoch={} expected_pid={}",
                    key.slot,key.grant.connection_epoch,evidence.peer_pid
                );
                return connection.transport.begin_panel_file_negotiation(
                    &self.epochs,
                    key.grant.connection_epoch,
                    timeout,
                    policy,
                );
            }
            if authenticated && matches!(policy, ShellContentAdmissionPolicy::Granted { .. }) {
                images::configure(connection, capture)?;
            }
            if self.frame_transactions && connection.role == ShellComponentRole::Bar {
                #[cfg(feature = "experimental-native-frame-transaction")]
                return if self.frame_lean {
                    connection.transport.begin_lean_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                } else if self.frame_terminal_only {
                    connection.transport.begin_terminal_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                } else {
                    connection.transport.begin_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                };
                #[cfg(not(feature = "experimental-native-frame-transaction"))]
                return Err(ShellTransportError::UnsupportedRevision);
            }
            connection.transport.begin_file_negotiation(
                &self.epochs,
                key.grant.connection_epoch,
                timeout,
                policy,
            )
        });
        if let Err(error) = result {
            let _ = self.close(key);
            return Err(error.into());
        }
        connection.attempt = Some((key.grant, ComponentConnectionPhase::Negotiating));
        Ok(())
    }

    /// Rotates first visit and gives each pending connection its own bounded
    /// nonblocking handshake budget. An error is emitted once for its exact
    /// owner; it does not stop the other visit. This is negotiation fairness,
    /// not a claim about process spawning or ordinary role-specific dispatch.
    pub fn poll_negotiations(
        &mut self,
        byte_budget_per_connection: usize,
    ) -> [Option<ComponentNegotiationEvent>; MAX_SHELL_COMPONENTS] {
        let mut events = std::array::from_fn(|_| None);
        let count = self.connections.len();
        if count == 0 {
            return events;
        }
        let first = self.cursor;
        self.cursor = (first + 1) % count;
        for (offset, event) in events.iter_mut().take(count).enumerate() {
            let slot = (first + offset) % count;
            let connection = &mut self.connections[slot];
            let Some((grant, ComponentConnectionPhase::Negotiating)) = connection.attempt else {
                continue;
            };
            match connection
                .transport
                .poll_negotiation(&mut self.epochs, byte_budget_per_connection)
            {
                Ok(None) => {}
                Ok(Some(welcome)) => {
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    if connection.sheet == sheet::Sheet::Selected(grant)
                        && let Err(stop) = connection.transport.arm_panel_sheet(&self.epochs)
                    {
                        let key = ComponentConnectionKey { slot, grant };
                        let _ = self.close(key);
                        *event = Some((
                            key,
                            Err(ShellTransportError::Io(format!(
                                "panel sheet: {}",
                                stop.label()
                            ))),
                        ));
                        continue;
                    }
                    #[cfg(feature = "experimental-panel-transfer")]
                    if let Err(error) = connection.arm_trial(ComponentConnectionKey { slot, grant })
                    {
                        let _ = connection.transport.disconnect(&mut self.epochs);
                        connection.attempt = Some((grant, ComponentConnectionPhase::Revoked));
                        *event = Some((ComponentConnectionKey { slot, grant }, Err(error)));
                        continue;
                    }
                    connection.attempt = Some((grant, ComponentConnectionPhase::Connected));
                    *event = Some((ComponentConnectionKey { slot, grant }, Ok(welcome)));
                }
                Err(error) => {
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    {
                        connection.sheet = sheet::Sheet::Ordinary;
                    }
                    connection.attempt = Some((grant, ComponentConnectionPhase::Revoked));
                    *event = Some((ComponentConnectionKey { slot, grant }, Err(error)));
                }
            }
        }
        events
    }

    /// Readiness of every negotiating or connected wire, borrowed for one
    /// wait. `poll_negotiations` and `turn_connected` consume it.
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        let mut fds = Vec::new();
        self.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    pub fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(rustix::event::PollFd<'a>)) {
        #[cfg(feature = "experimental-shell-capture")]
        self.visit_capture_completion(&mut visit);
        for connection in &self.connections {
            if matches!(
                connection.attempt,
                Some((
                    _,
                    ComponentConnectionPhase::Negotiating | ComponentConnectionPhase::Connected
                ))
            ) {
                connection.transport.visit_poll_fds(&mut visit);
            }
            images::visit_worker(connection, &mut visit);
        }
    }

    pub fn subscribe_wait<'a>(
        &'a self,
        fds: &mut smallvec::SmallVec<[rustix::event::PollFd<'a>; 64]>,
    ) -> ComponentWaits<'a> {
        let mut registrations = smallvec::SmallVec::new();
        let start = fds.len();
        let mut roles = smallvec::SmallVec::new();
        #[cfg(feature = "experimental-shell-capture")]
        self.visit_capture_completion(&mut |fd| {
            roles.push(FdRole::CaptureCompletion);
            fds.push(fd);
        });
        for (slot, connection) in self.connections.iter().enumerate() {
            connection.readiness.take();
            images::visit_worker(connection, &mut |fd| {
                roles.push(FdRole::ImageWorker);
                fds.push(fd);
            });
            let Some((grant, phase)) = connection.attempt else {
                continue;
            };
            if !matches!(
                phase,
                ComponentConnectionPhase::Negotiating | ComponentConnectionPhase::Connected
            ) {
                continue;
            }
            let start = fds.len();
            connection.transport.visit_poll_roles(|role, fd| {
                roles.push(FdRole::Transport(role));
                fds.push(fd);
            });
            if phase == ComponentConnectionPhase::Connected
                && let Some(subscription) = connection.transport.readiness_subscription()
            {
                registrations.push(ComponentWait {
                    key: ComponentConnectionKey { slot, grant },
                    start,
                    end: fds.len(),
                    subscription,
                    target: &connection.readiness,
                });
            }
        }
        ComponentWaits {
            connections: registrations,
            start,
            roles,
            readiness: &self.fd_readiness,
        }
    }

    /// Cumulative diagnostic readiness of component descriptors.
    #[cfg(feature = "native-session")]
    pub(crate) fn fd_readiness(&self) -> ComponentFdReadiness {
        self.fd_readiness.get()
    }

    pub fn discard_readiness(&self) {
        for connection in &self.connections {
            connection.readiness.take();
        }
    }

    /// Active wire deadlines and retained image jobs may shorten the wait.
    pub fn authentication_wait(&self, now: std::time::Instant) -> std::time::Duration {
        let wait = self
            .connections
            .iter()
            .filter(|connection| {
                matches!(
                    connection.attempt,
                    Some((
                        _,
                        ComponentConnectionPhase::Negotiating | ComponentConnectionPhase::Connected
                    ))
                )
            })
            .map(|connection| connection.transport.authentication_wait(now))
            .chain(self.connections.iter().filter_map(|connection| {
                connection
                    .images
                    .as_ref()?
                    .deadline()
                    .map(|at| at.saturating_duration_since(now))
            }))
            .min()
            .unwrap_or(std::time::Duration::MAX);
        #[cfg(feature = "experimental-shell-capture")]
        let wait = wait.min(self.capture_maintenance_wait());
        wait
    }

    /// Whether a connected wire holds records its next turn can move.
    pub fn output_pending(&self) -> bool {
        self.connected_transports()
            .any(ShellComponentTransport::output_pending)
    }

    pub(crate) fn connected_transports(&self) -> impl Iterator<Item = &ShellComponentTransport> {
        self.connections.iter().filter_map(|c| match c.attempt {
            Some((_, ComponentConnectionPhase::Connected)) => Some(&c.transport),
            _ => None,
        })
    }

    /// Start one owner pass for every connected wire and every retained image
    /// owner. Subsequent role visits share input and flush new publications.
    /// A failure is reported once for its exact owner; neighbors still turn.
    pub fn turn_connected(
        &mut self,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        self.turn_with(|_, connection, epochs| images::service(connection, epochs))
    }

    /// `turn_connected`'s body; `service` is each slot's one image-owner
    /// service, the plain one in production.
    fn turn_with(
        &mut self,
        mut service: impl FnMut(
            usize,
            &mut Connection,
            &mut ContentEpochRegistry,
        ) -> Result<(), ShellTransportError>,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        let mut failures = std::array::from_fn(|_| None);
        for (slot, (connection, failure)) in self
            .connections
            .iter_mut()
            .zip(failures.iter_mut())
            .enumerate()
        {
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            if let Some(monitor) = &connection.release_monitor {
                monitor.report();
            }
            let readiness = connection.readiness.take();
            let Some((grant, phase)) = connection.attempt else {
                continue;
            };
            let key = ComponentConnectionKey { slot, grant };
            let readiness = readiness
                .filter(|(owner, _)| *owner == key)
                .map(|(_, observation)| observation);
            if phase == ComponentConnectionPhase::Connected {
                self.fd_readiness
                    .set(self.fd_readiness.get().add_turn(readiness.is_some()));
                if let Err(error) = connection
                    .transport
                    .service_owner_observed(&mut self.epochs, readiness)
                {
                    *failure = Some((ComponentConnectionKey { slot, grant }, error));
                }
                #[cfg(feature = "experimental-panel-transfer")]
                if failure.is_none()
                    && let Err(error) = connection.trial_turn(key, &mut self.epochs)
                {
                    *failure = Some((key, error));
                }
            }
            if let Err(error) = service(slot, connection, &mut self.epochs)
                && failure.is_none()
            {
                *failure = Some((key, error));
            }
        }
        #[cfg(feature = "experimental-shell-capture")]
        for (binding, error) in self.service_capture_completions() {
            if self
                .connections
                .get(binding.slot)
                .is_some_and(|connection| {
                    connection
                        .attempt
                        .is_some_and(|(grant, _)| grant == binding.grant)
                })
                && failures[binding.slot].is_none()
            {
                failures[binding.slot] = Some((
                    ComponentConnectionKey {
                        slot: binding.slot,
                        grant: binding.grant,
                    },
                    error,
                ));
            }
        }
        failures
    }

    /// The callback cannot retain either mutable owner or lend a second
    /// registry. Admission/disconnect remain on this owner, not this view.
    pub fn with_connection<R>(
        &mut self,
        key: ComponentConnectionKey,
        service: impl FnOnce(&mut ShellTransportConnection<'_>) -> R,
    ) -> Result<R, ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Connected)?;
        Ok(service(
            &mut self.connections[key.slot]
                .transport
                .connection(&mut self.epochs),
        ))
    }

    #[cfg(all(test, feature = "experimental-native-frame-transaction"))]
    pub(crate) fn wire_turn_count(&self, key: ComponentConnectionKey) -> u64 {
        self.require_phase(key, ComponentConnectionPhase::Connected)
            .unwrap();
        self.connections[key.slot].transport.wire_turn_count()
    }

    /// Idempotent for this attempt, refusing an old key after replacement.
    /// Disconnection removes authority, not real retained byte consumers.
    pub fn close(&mut self, key: ComponentConnectionKey) -> Result<(), ComponentConnectionError> {
        let connection = self
            .connections
            .get_mut(key.slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?;
        let Some((grant, phase)) = connection.attempt else {
            return Err(ComponentConnectionError::StaleAttempt);
        };
        if grant != key.grant {
            return Err(ComponentConnectionError::StaleAttempt);
        }
        if phase == ComponentConnectionPhase::Revoked {
            return Ok(());
        }
        #[cfg(feature = "experimental-shell-capture")]
        if let Some(owner) = self.capture.as_mut() {
            owner.withdraw(key.slot, key.grant);
        }
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
        if let Some(trial) = &mut connection.trial {
            trial.observe_backing(key);
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if let Some(reason) = connection.trial.as_ref().and_then(panel::Trial::end_reason) {
            connection.ended_trial = Some((grant, reason));
        }
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            connection.sheet = sheet::Sheet::Ordinary;
        }
        let result = connection.transport.disconnect(&mut self.epochs);
        connection.attempt = Some((grant, ComponentConnectionPhase::Revoked));
        result?;
        images::service(connection, &mut self.epochs)?;
        Ok(())
    }

    #[cfg(feature = "native-session")]
    pub(crate) fn retired_submissions(
        &mut self,
    ) -> impl Iterator<Item = (ContentGrant, &mut sophia_runtime::ContentCandidateStore)> {
        self.epochs.retired_submissions()
    }

    /// Final Session backend shutdown only. Refuse without dropping the actual
    /// owner while any connection attempt remains active. The registry then
    /// drops that owner before settling disconnected submissions. A remaining
    /// real consumer keeps accounting non-quiescent; this does not manufacture
    /// native retirement or prove that a worker join disposed its resources.
    pub fn finish_after_backend_drop<B>(
        &mut self,
        backend: B,
    ) -> Result<(usize, ContentEpochAccounting), B> {
        #[cfg(feature = "experimental-shell-capture")]
        if self.capture_pending() != 0 {
            return Err(backend);
        }
        if self.connections.iter().any(|connection| {
            connection
                .images
                .as_ref()
                .is_some_and(|owner| owner.pending() != 0)
                || images::combined_pending(connection) != 0
                || connection
                    .attempt
                    .is_some_and(|(_, phase)| phase != ComponentConnectionPhase::Revoked)
        }) {
            return Err(backend);
        }
        let settled = self.epochs.finish_after_backend_drop(backend)?;
        Ok((settled, self.accounting()))
    }

    pub fn accounting(&self) -> ContentEpochAccounting {
        self.epochs.accounting()
    }
    pub fn collect(&mut self) -> ContentEpochAccounting {
        self.epochs.collect();
        self.accounting()
    }

    pub fn phase(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<ComponentConnectionPhase, ComponentConnectionError> {
        let connection = self
            .connections
            .get(key.slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?;
        match connection.attempt {
            Some((grant, phase)) if grant == key.grant => Ok(phase),
            _ => Err(ComponentConnectionError::StaleAttempt),
        }
    }
    fn require_phase(
        &self,
        key: ComponentConnectionKey,
        expected: ComponentConnectionPhase,
    ) -> Result<(), ComponentConnectionError> {
        if self.phase(key)? != expected {
            return Err(ComponentConnectionError::Busy);
        }
        Ok(())
    }
}
