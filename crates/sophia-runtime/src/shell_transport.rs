use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use sophia_protocol::{
    BinaryCodecError, ContentAdmissionRefused, ContentGrant, ContentLimits,
    SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER, SOPHIA_SHELL_MAX_DESCRIPTORS,
    SOPHIA_SHELL_MAX_PENDING_ACTIVATIONS, ShellV1ClientHello, ShellV1ServerWelcome, TransactionId,
};

use crate::{
    ContentAllocationError, ContentCandidateError, ContentStoreError, PolicyRole,
    ProtectionDomainEvidence, RoleEndpoint, RoleEndpointError,
};

mod accounting;
mod connection;
pub use connection::ShellTransportConnection;
#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub use connection::WithdrawnShellWire;
mod launcher;
mod legacy;
pub use launcher::ShellLauncherCandidateEvent;
pub(crate) mod native_launcher;
pub use native_launcher::control::{
    NativeLauncherActivationDecision, NativeLauncherActivationEligibility,
};
mod negotiation;
#[cfg(feature = "experimental-panel-transfer")]
mod negotiation_panel;
#[path = "../tests/support/negotiation_panel.rs"]
mod negotiation_panel_tests;
mod negotiation_policy;
mod negotiation_service;
pub use legacy::ShellSessionTransport;
mod catalog_candidates;
mod catalog_responses;
mod content_actions;
mod content_admission;
mod content_allocations;
#[cfg(feature = "experimental-output-bindings")]
mod content_bindings;
mod content_candidates;
mod content_resources;
mod control_budget;
mod descriptor;
mod descriptor_files;
mod descriptor_state;
mod files;
#[cfg(feature = "experimental-output-bindings")]
mod output_frames;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub use files::sheet::{PanelSheetBinding, PanelSheetLayout, SheetOffer, SheetOutcome};
#[cfg(feature = "experimental-panel-transfer")]
pub use files::{PanelChannel, PanelFault, PanelOutput, PanelStop};
#[cfg(feature = "experimental-native-frame-transaction")]
mod frame_controls;
#[cfg(feature = "experimental-native-frame-transaction")]
mod frame_events;
pub use files::{ShellPollRole, ShellReadinessObservation, ShellReadinessSubscription};

/// Isolated guest observations in inherited source order. Each destination
/// total includes both the bar pair and the popout pair.
#[cfg(all(
    feature = "test-support",
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutputPullProbe {
    pub grant: sophia_protocol::ContentGrant,
    pub source_bytes: [u64; 2],
    pub destination_bytes: [u64; 2],
    pub first_discovery_count: Option<u32>,
    pub first_discovery: Option<Vec<u8>>,
    pub issued: [Option<u64>; 2],
    pub settled: [u64; 2],
    /// Settled cancellations caused by the guest's one-shot pressure request.
    pub cancelled: [u64; 2],
    pub held: [bool; 2],
}

// G3-5d d-2b3d, test-support only: read-only transport, journal and store facts.
#[cfg(any(test, feature = "test-support"))]
mod observe;
#[cfg(any(test, feature = "test-support"))]
pub use files::{JournalFacts, ReadReplyWitness, RecordIdentity, RetainedEntry, RetainedRecord};
#[cfg(all(
    any(test, feature = "test-support"),
    feature = "experimental-native-frame-transaction"
))]
pub use observe::QueuedFrameFacts;
#[cfg(any(test, feature = "test-support"))]
pub use observe::{
    OutboxEntryFacts, OutboxRecordFacts, OwnedCreditFacts, StoreEventFacts, TransportFacts,
};
#[cfg(feature = "experimental-draw")]
mod draw;
mod image_configuration;
mod image_offers;
#[cfg(feature = "experimental-shell-capture")]
pub use image_offers::{ShellCaptureAdmission, ShellCaptureImageSource};
mod image_owner;
pub use image_owner::ShellIsbImageOwner;
#[cfg(all(
    feature = "experimental-native-frame-transaction",
    any(test, feature = "experimental-combined-frame-job")
))]
mod combined_frame;
#[cfg(all(
    feature = "experimental-native-frame-transaction",
    any(test, feature = "experimental-combined-frame-job")
))]
pub use combined_frame::{CombinedFrameFacts, CombinedFrameHooks, CombinedReserve, CombinedResult};
mod indicator_responses;
pub(crate) mod outbound;
mod outbox;
mod owned_copy;
#[cfg(feature = "experimental-target-pointer")]
mod pointer;
#[cfg(feature = "experimental-target-pointer")]
pub use pointer::{
    ContentPointerCount, ContentPointerMessage, ContentPointerPlace, ContentPointerProgress,
};
mod publication;
mod reference;
pub use reference::ShellReferenceCandidateEvent;
mod tabs;
mod wire;
pub use accounting::{ShellContentAccounting, ShellContentShutdown};
pub use content_admission::ShellContentAdmissionPolicy;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellTransportError {
    Endpoint(RoleEndpointError),
    /// The peer was accepted but held no attached 9P root at expiry.
    AttachTimedOut,
    /// The root was attached but no Negotiate record had been processed.
    HelloTimedOut,
    /// A refusal was still awaiting acknowledgement at expiry.
    RefusalAckTimedOut,
    Io(String),
    Codec(BinaryCodecError),
    UnsupportedRevision,
    MissingCapability,
    ContentAdmissionRefused(ContentAdmissionRefused),
    ContentStore(ContentStoreError),
    ContentAllocation(ContentAllocationError),
    ContentCandidate(ContentCandidateError),
    InvalidConnectionEpoch,
    WrongTransaction,
    WrongCandidate,
    WrongActivation,
    WrongContentRecord,
    WrongContentGrant,
    ContentQueueSaturated,
    ActivationQueueSaturated,
    NotConnected,
    /// A combined frame's first, unclassified composition error (G3-5b).
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        any(test, feature = "experimental-combined-frame-job")
    ))]
    CombinedComposition(String),
    /// A combined row's collection or cleanup invariant failed; the row keeps
    /// every owner it holds and retries (G3-5b).
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        any(test, feature = "experimental-combined-frame-job")
    ))]
    CombinedRow(String),
}

impl core::fmt::Display for ShellTransportError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ShellTransportError {}

impl From<RoleEndpointError> for ShellTransportError {
    fn from(error: RoleEndpointError) -> Self {
        Self::Endpoint(error)
    }
}

impl From<BinaryCodecError> for ShellTransportError {
    fn from(error: BinaryCodecError) -> Self {
        Self::Codec(error)
    }
}

impl From<ContentStoreError> for ShellTransportError {
    fn from(error: ContentStoreError) -> Self {
        Self::ContentStore(error)
    }
}

impl From<ContentCandidateError> for ShellTransportError {
    fn from(error: ContentCandidateError) -> Self {
        Self::ContentCandidate(error)
    }
}

impl From<ContentAllocationError> for ShellTransportError {
    fn from(error: ContentAllocationError) -> Self {
        Self::ContentAllocation(error)
    }
}

pub struct ShellComponentTransport {
    authentication: Option<Box<dyn crate::authenticated_files::FileAuthenticationFactory>>,
    authentication_required: bool,
    image_config: Option<files::ShellImageChannelConfig>,
    /// The current epoch's protected 9P connection.
    wire: Option<Box<files::ShellFileWire>>,
    /// The component's next logical qid, continued across file epochs.
    file_qids: u64,
    negotiation: Option<negotiation_service::PendingNegotiation>,
    capabilities: u64,
    peer_closed: bool,
    /// Session explicitly services input once at the start of each owner pass.
    /// Later role visits share that input and only flush new publications.
    owner_serviced: bool,
    /// Typed Session-to-client records not yet in a wire's custody.
    output: outbox::ShellOutbox,
    /// The last turn left records queued because the journal was full. Only
    /// the peer's progress, which its socket reports, frees that room.
    output_blocked: bool,
    action_cancellations: Vec<sophia_protocol::ContentAction>,
    indicator_response: Option<indicator_responses::PendingIndicatorResponse>,
    catalog_response: Option<catalog_responses::PendingCatalogResponse>,
    native_control: native_launcher::control::NativeControl,
    descriptor_state: descriptor_state::DescriptorState,
    tab_state: descriptor_state::DescriptorState<sophia_protocol::ShellTabSnapshot>,
    reference_state: reference::ReferenceState,
    launcher_state: launcher::LauncherState,
    #[cfg(feature = "experimental-target-pointer")]
    pointer: pointer::PointerState,
    connection_epoch: u64,
    reserved_limits: Option<ContentLimits>,
    content_grant: Option<ContentGrant>,
    content_limits: Option<ContentLimits>,
    store_grant: ContentGrant,
    // The pending/active wires own image.sock and must drop before the role
    // endpoint removes its private directory.
    endpoint: RoleEndpoint,
}

impl ShellComponentTransport {
    pub fn bind_for_supervised_uid(
        directory: impl AsRef<Path>,
        expected_uid: u32,
    ) -> Result<Self, ShellTransportError> {
        Ok(Self {
            endpoint: RoleEndpoint::bind_role_for_supervised_uid(
                directory,
                PolicyRole::Shell,
                expected_uid,
            )?,
            authentication: None,
            authentication_required: false,
            image_config: None,
            wire: None,
            file_qids: 1,
            negotiation: None,
            capabilities: 0,
            peer_closed: false,
            owner_serviced: false,
            output: outbox::ShellOutbox::default(),
            output_blocked: false,
            action_cancellations: Vec::with_capacity(16),
            indicator_response: None,
            catalog_response: None,
            native_control: native_launcher::control::NativeControl::default(),
            descriptor_state: descriptor_state::DescriptorState::default(),
            tab_state: descriptor_state::DescriptorState::default(),
            reference_state: reference::ReferenceState::default(),
            launcher_state: launcher::LauncherState::default(),
            #[cfg(feature = "experimental-target-pointer")]
            pointer: pointer::PointerState::default(),
            connection_epoch: 0,
            reserved_limits: None,
            content_grant: None,
            content_limits: None,
            store_grant: ContentGrant::default(),
        })
    }

    pub fn authorize_protected_peer(
        &mut self,
        evidence: &ProtectionDomainEvidence,
    ) -> Result<(), ShellTransportError> {
        if self.authentication_required {
            return Err(ShellTransportError::Io(
                "authenticated shell cannot downgrade admission".into(),
            ));
        }
        self.endpoint.authorize_protected_peer(evidence)?;
        Ok(())
    }

    /// Retains the expected-peer availability filter; identity and authority
    /// come only from the factory installed before the first server turn.
    pub fn authorize_authenticated_peer(
        &mut self,
        evidence: &ProtectionDomainEvidence,
        factory: Box<dyn crate::authenticated_files::FileAuthenticationFactory>,
    ) -> Result<(), ShellTransportError> {
        if self.wire.is_some() || self.negotiation.is_some() {
            return Err(ShellTransportError::WrongContentGrant);
        }
        self.endpoint.authorize_protected_peer(evidence)?;
        self.authentication = Some(factory);
        self.authentication_required = true;
        Ok(())
    }

    /// Authentication has idle deadlines even when no role records are ready.
    pub fn authentication_wait(&self, now: std::time::Instant) -> Duration {
        self.wire
            .as_ref()
            .or_else(|| match self.negotiation.as_ref().map(|p| &p.stage) {
                Some(negotiation_service::Stage::Files(files)) => Some(files),
                _ => None,
            })
            .map_or(Duration::MAX, |wire| wire.authentication_wait(now))
    }

    pub fn socket_path(&self) -> &Path {
        self.endpoint.socket_path()
    }

    pub const fn connection_epoch(&self) -> u64 {
        self.connection_epoch
    }

    pub fn content_limits(&self) -> Option<&ContentLimits> {
        self.content_limits.as_ref()
    }

    pub fn disconnect(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        if let Some(mut files) = self.wire.take() {
            files.revoke();
            // Revocation drains bounded server turns before the connection
            // closes. Carry the final allocator watermark to the next epoch.
            self.file_qids = files.export().next_qid();
        }
        if let Some(next) = self.negotiation.as_ref().and_then(|p| p.file_qids()) {
            self.file_qids = next;
        }
        self.negotiation = None;
        self.owner_serviced = false;
        self.output.clear();
        self.output_blocked = false;
        self.action_cancellations.clear();
        self.indicator_response = None;
        self.catalog_response = None;
        self.native_control = native_launcher::control::NativeControl::default();
        self.descriptor_state = descriptor_state::DescriptorState::default();
        self.tab_state = descriptor_state::DescriptorState::default();
        self.reference_state = reference::ReferenceState::default();
        self.launcher_state = launcher::LauncherState::default();
        #[cfg(feature = "experimental-target-pointer")]
        {
            self.pointer = pointer::PointerState::default();
        }
        self.content_grant = None;
        self.content_limits = None;
        self.reserved_limits = None;
        epochs.disconnect(self.store_grant);
        if let Some(peer) = self.endpoint.active_peer() {
            self.endpoint.release_peer(peer)?;
        }
        #[cfg(feature = "experimental-resident-transfer")]
        self.endpoint.restore_ordinary();
        Ok(())
    }

    fn require_epoch(&self, epoch: u64) -> Result<(), ShellTransportError> {
        if epoch == self.connection_epoch && epoch != 0 {
            Ok(())
        } else {
            Err(ShellTransportError::InvalidConnectionEpoch)
        }
    }

    pub const fn supports_shortcut_catalog(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_SHORTCUT_CATALOG != 0
    }

    pub const fn supports_reference(&self) -> bool {
        let mask = sophia_protocol::SOPHIA_SHELL_CAPABILITY_SHORTCUT_CATALOG
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_REFERENCE_SHEET;
        self.capabilities & mask == mask
    }

    pub const fn supports_launcher(&self) -> bool {
        let mask = sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_LAUNCHER;
        self.capabilities & mask == mask
    }

    pub const fn supports_tabs(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_TAB_GROUPS != 0
    }

    pub const fn supports_indicators(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS != 0
    }

    pub const fn supports_indicator_activation(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION != 0
    }

    pub const fn supports_content(&self) -> bool {
        self.content_grant.is_some()
    }

    pub const fn supports_content_discrete_input(&self) -> bool {
        self.content_grant.is_some()
            && self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
                != 0
    }

    pub const fn content_grant(&self) -> Option<ContentGrant> {
        self.content_grant
    }

    pub fn content_reserved_bytes(&self, epochs: &crate::ContentEpochRegistry) -> u64 {
        epochs.reserved_bytes()
    }

    pub fn content_backing_reserved_bytes(&self, epochs: &crate::ContentEpochRegistry) -> u64 {
        epochs.reserved_backing_bytes()
    }

    pub fn content_usage(
        &self,
        epochs: &crate::ContentEpochRegistry,
    ) -> Option<crate::ContentMemoryUsage> {
        epochs
            .resources(self.store_grant)
            .map(|store| store.usage())
    }

    pub fn lease_content_resource(
        &self,
        epochs: &crate::ContentEpochRegistry,
        grant: ContentGrant,
        resource: sophia_protocol::ContentResourceId,
    ) -> Result<crate::ContentResourceLease, ShellTransportError> {
        epochs
            .resources(self.store_grant)
            .ok_or(ShellTransportError::MissingCapability)?
            .lease(grant, resource)
            .map_err(Into::into)
    }

    /// The combined lane's control read of one exact frame's image (G3-5b
    /// F1); `None` without a content store. No lease is made.
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        any(test, feature = "experimental-combined-frame-job")
    ))]
    pub fn content_frame_image_residency(
        &self,
        epochs: &crate::ContentEpochRegistry,
        owner: crate::ContentRetireOwner,
        resource: sophia_protocol::ContentResourceId,
    ) -> Option<crate::FrameImageResidency> {
        epochs
            .resources(self.store_grant)
            .map(|store| store.frame_image_residency(owner, resource))
    }

    /// Starts an owner pass. Call once per pass, before visiting any roles.
    /// Requests arriving afterwards remain level-ready for the next pass.
    pub fn service_owner_turn(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        self.owner_serviced = false;
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.output.records() == 0
            && let Some(wire) = self.wire.as_mut()
        {
            wire.begin_paired_read();
        }
        let result = self.poll_io(epochs);
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let result = match self.wire.as_mut() {
            Some(wire) => wire.end_paired_read(result, epochs, self.store_grant),
            None => result,
        };
        result?;
        self.owner_serviced = true;
        Ok(())
    }

    pub fn readiness_subscription(&self) -> Option<ShellReadinessSubscription> {
        self.wire.as_ref()?.subscription()
    }

    /// Consume the previous owner wait once, retaining all live authority checks.
    pub fn service_owner_observed(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        readiness: Option<ShellReadinessObservation>,
    ) -> Result<(), ShellTransportError> {
        if let Some(files) = self.wire.as_mut() {
            files.set_readiness(readiness);
        }
        let result = self.service_owner_turn(epochs);
        if let Some(files) = self.wire.as_mut() {
            files.set_readiness(None);
        }
        result
    }

    /// Number of actual 9P services (input turns and publication flushes) in
    /// the current connection, including negotiation.
    /// This measures transport work, independently of the number of role visits.
    pub fn wire_turn_count(&self) -> u64 {
        self.wire.as_ref().map_or(0, |files| files.turn_count())
    }

    /// Bounded, nonblocking FIFO-to-journal handoff. After `service_owner_turn`
    /// opts into owner passes, role visits consume buffered input and flush new
    /// publications. Standalone callers continue to serve input on every call.
    pub fn poll_io(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        if self.wire.is_none() {
            return Err(ShellTransportError::NotConnected);
        }
        self.flush_indicator_response(epochs)?;
        self.flush_catalog_response(epochs)?;
        self.flush_native_activation(epochs)?;
        self.flush_native_close(epochs)?;
        self.flush_native_accept(epochs)?;
        let (closed, blocked) = match self.wire.as_mut() {
            None => return Err(ShellTransportError::NotConnected),
            Some(files) => Self::turn_files(
                files,
                &mut self.output,
                !self.owner_serviced,
                std::time::Instant::now(),
                epochs.resources_mut(self.store_grant),
            )?,
        };
        self.output_blocked = blocked;
        if closed {
            self.peer_closed = true;
        }
        #[cfg(feature = "experimental-target-pointer")]
        self.apply_pointer_acks()?;
        Ok(())
    }

    /// Descriptors whose readiness this owner's next visit consumes, borrowed
    /// for one wait: the active wire, or a pending negotiation's listener or
    /// accepted wire. Nothing here accepts, reads or decides.
    ///
    /// The owner must visit whatever it subscribes, through `poll_io` or
    /// `poll_negotiation`, on its next pass; readiness is level-triggered.
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        let mut fds = Vec::new();
        self.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    /// Borrow readiness directly into the owner's wait storage.
    pub fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(rustix::event::PollFd<'a>)) {
        self.visit_poll_roles(|_, fd| visit(fd));
    }

    /// [`Self::visit_poll_fds`]'s exact sequence, each labelled with its role.
    pub fn visit_poll_roles<'a>(
        &'a self,
        mut visit: impl FnMut(ShellPollRole, rustix::event::PollFd<'a>),
    ) {
        use negotiation_service::Stage;
        use rustix::event::{PollFd, PollFlags};
        if let Some(files) = self.wire.as_ref() {
            return files.visit_poll_roles(visit);
        }
        match self.negotiation.as_ref().map(|pending| &pending.stage) {
            None => {}
            Some(Stage::Waiting(_)) => {
                if let Some(listener) = self.endpoint.accept_readiness() {
                    visit(
                        ShellPollRole::Negotiation,
                        PollFd::from_borrowed_fd(listener, PollFlags::IN),
                    );
                }
            }
            Some(Stage::Accepted(stream)) => visit(
                ShellPollRole::Negotiation,
                PollFd::new(stream, PollFlags::IN),
            ),
            Some(Stage::Files(files)) => files.visit_poll_roles(visit),
        }
    }

    /// Records queued after the wire's last turn that the next turn can move.
    /// They have no descriptor to wake the owner, so it keeps a short wait.
    /// Records held behind a full journal are not counted: the peer frees
    /// that room by acknowledging, and its socket reports that.
    pub fn output_pending(&self) -> bool {
        self.wire.is_some()
            && !self.peer_closed
            && !self.output_blocked
            && self.output.records() != 0
    }

    /// A live peer can still acknowledge a journaled candidate or frame outcome.
    /// Only shutdown waits for this. An ACK releases transport custody.
    pub fn outcome_ack_pending(&self) -> bool {
        !self.peer_closed
            && !self.output_blocked
            && self
                .wire
                .as_ref()
                .is_some_and(|w| w.export().journal().outcome_ack_pending())
    }

    /// Moves queued records into the journal, or publishes queued objects, in
    /// FIFO order. `Ok(false)` when the journal is full and records remain
    /// queued, still owned and charged.
    fn drain_file_output(
        files: &mut files::ShellFileWire,
        output: &mut outbox::ShellOutbox,
        mut resources: Option<&mut crate::ContentResourceStore>,
    ) -> Result<bool, ShellTransportError> {
        while let Some(queued) = output.front() {
            let needs_store = files.export().image_channel_access().is_some();
            #[cfg(feature = "experimental-output-bindings")]
            let needs_store = needs_store || files.export().output_owner().is_some();
            if resources.is_none()
                && needs_store
                && matches!(
                    &queued.record,
                    outbound::OutboundRecord::Content(
                        _,
                        sophia_protocol::ShellContentRecord::ResourceReleased(_)
                    )
                )
            {
                // Read-only snapshot publication cannot reconcile sealed
                // backing charges. The next owner turn has the mutable store
                // and journals this FIFO head before any later announcement.
                return Ok(false);
            }
            #[cfg(feature = "experimental-target-pointer")]
            if let outbound::OutboundRecord::Pointer(event) = &queued.record {
                if !files.append_pointer(*event)? {
                    return Ok(false);
                }
                output.pop_front();
                continue;
            }
            let (kind, body) = queued.record.native()?;
            if queued.resource_settlement {
                let outbound::OutboundRecord::Content(
                    transaction,
                    sophia_protocol::ShellContentRecord::ResourceStatus(status),
                ) = &queued.record
                else {
                    return Err(ShellTransportError::WrongContentRecord);
                };
                if !files.append_resource_settlement(*transaction, status, &body, queued.control)? {
                    return Ok(false);
                }
                output.pop_front();
                continue;
            }
            let taken = if sophia_protocol::shell_files::shell_file_class(kind)
                == sophia_protocol::shell_files::ShellFileClass::Object
            {
                files.publish(kind, &body, queued.control)?
            } else {
                files.append(kind, &body, queued.control)?
            };
            if !taken {
                return Ok(false);
            }
            let published = output.pop_front();
            if let outbound::OutboundRecord::Content(
                _,
                sophia_protocol::ShellContentRecord::ResourceReleased(released),
            ) = published.record
                && let Some(store) = resources.as_deref_mut()
                && store.isb_release_pending(released.resource)
            {
                // The journal now owns this exact terminal record. Merely
                // queueing it could not release an ISB backing's charge.
                store.confirm_isb_release(released.resource)?;
            }
        }
        Ok(true)
    }

    /// File wire service: optionally serve ready 9P requests, move queued
    /// records into the journal, and flush only when a publication needs it.
    /// Returns whether the peer ended its connection, and whether records
    /// remain queued behind a full journal.
    fn turn_files(
        files: &mut files::ShellFileWire,
        output: &mut outbox::ShellOutbox,
        serve_input: bool,
        now: std::time::Instant,
        resources: Option<&mut crate::ContentResourceStore>,
    ) -> Result<(bool, bool), ShellTransportError> {
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        let mut resources = resources;
        if serve_input {
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            let turn = files.turn_with_output_store(resources.as_deref_mut());
            #[cfg(not(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            )))]
            let turn = files.turn();
            match turn {
                Err(ShellTransportError::NotConnected) => {
                    files.stop_stall_clock();
                    return Ok((true, false));
                }
                Err(error) => return Err(error),
                Ok(()) => {}
            }
        }
        let blocked = !Self::drain_file_output(files, output, resources)?;
        // A role-only visit cannot decide that a peer stopped acknowledging:
        // its next acknowledgement may still be waiting in the socket. It may
        // start the clock; only an owner visit that served input judges it.
        files.check_ack_progress(blocked, serve_input, now)?;
        if !files.publication_pending() {
            return Ok((false, blocked));
        }
        match files.flush(serve_input) {
            Err(ShellTransportError::NotConnected) => Ok((true, blocked)),
            Err(error) => Err(error),
            Ok(()) => Ok((false, blocked)),
        }
    }

    /// A taken client content record with its direction and grant checks.
    /// None ends the peer's stream once it closed.
    pub(super) fn admit_client_record(
        &self,
        taken: Option<(TransactionId, sophia_protocol::ShellContentRecord)>,
    ) -> Result<Option<(TransactionId, sophia_protocol::ShellContentRecord)>, ShellTransportError>
    {
        let Some((transaction, record)) = taken else {
            return self.nothing_inbound();
        };
        if !content_admission::client_record(&record) {
            return Err(ShellTransportError::WrongContentRecord);
        }
        if content_admission::record_grant(&record) != self.content_grant {
            return Err(ShellTransportError::WrongContentGrant);
        }
        Ok(Some((transaction, record)))
    }
}

#[cfg(all(test, feature = "experimental-draw"))]
#[path = "../tests/support/shell_draw_owner.rs"]
mod draw_tests;
