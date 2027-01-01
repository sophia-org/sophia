//! Catalog adapters at r8 and r9 share the connection's typed inbox and outbox.
//! Catalog assembly happens inside the wire (see `socket`) and becomes
//! observable here only as one complete `Inbound::Catalog` value.
use crate::wire::{Inbound, Outbound};
use crate::*;
use sophia_shell_protocol::*;

pub enum CatalogObservation {
    Content(TransactionId, ShellContentRecord),
    Catalog(TransactionId, ShellPersistentCatalog),
    Outcome(TransactionId, CatalogActivationOutcome),
}

/// A connection-epoch token guarding one caller's view of the catalog: which
/// connection it was issued for, and the highest generation it has accepted.
/// Wire-level assembly (bounds, ordering) lives with the wire; this keeps
/// only the checks that outlive any one publication.
pub struct CatalogInbox {
    epoch: u64,
    generation: u64,
}
impl CatalogInbox {
    pub fn new(connection_epoch: u64) -> Result<Self, ShellClientError> {
        if connection_epoch == 0 {
            return Err(ShellClientError::WrongDirection);
        }
        Ok(Self {
            epoch: connection_epoch,
            generation: 0,
        })
    }
}

impl ShellConnection {
    pub(crate) fn require_catalog(&self) -> Result<(), ShellClientError> {
        if !matches!(
            self.welcome.selected_revision,
            SOPHIA_SHELL_PERSISTENT_CATALOG_REVISION
                | 9
                | sophia_shell_protocol::SOPHIA_SHELL_OWNED_RING_REVISION
                | sophia_shell_protocol::shell_files::SHELL_FRAME_REVISION
        ) || self.welcome.capabilities & SOPHIA_SHELL_CAPABILITY_PERSISTENT_CATALOG == 0
        {
            return Err(ShellClientError::MissingCapability);
        }
        Ok(())
    }

    /// Take one already-assembled observation, in wire order, without socket
    /// I/O. Multi-frame assembly already happened inside the wire; content
    /// observations do not overtake earlier content records, and indicator
    /// workflows sharing the same inbox keep their own order untouched.
    /// Caller dispatches Content through its ordinary ContentLifecycle before
    /// processing an Action.
    pub fn take_catalog_observation(
        &mut self,
        assembly: &mut CatalogInbox,
    ) -> Result<Option<CatalogObservation>, ShellClientError> {
        self.require_catalog()?;
        if assembly.epoch != self.connection_epoch() {
            return Err(ShellClientError::WrongDirection);
        }
        let at = self.inbox.iter().position(|item| {
            matches!(
                item,
                Inbound::Content(_, _) | Inbound::Catalog(_, _) | Inbound::CatalogOutcome(_, _)
            )
        });
        let Some(item) = at.and_then(|index| self.inbox.remove(index)) else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        match item {
            Inbound::Content(tx, record) => {
                if !server_record(&record) {
                    return Err(ShellClientError::WrongDirection);
                }
                Ok(Some(CatalogObservation::Content(tx, record)))
            }
            Inbound::CatalogOutcome(tx, outcome) => {
                if outcome.activation.action.grant.connection_epoch != assembly.epoch {
                    return Err(ShellClientError::WrongDirection);
                }
                Ok(Some(CatalogObservation::Outcome(tx, outcome)))
            }
            Inbound::Catalog(tx, catalog) => {
                if catalog.catalog.connection_epoch != assembly.epoch
                    || catalog.catalog.generation <= assembly.generation
                {
                    return Err(ShellClientError::WrongDirection);
                }
                assembly.generation = catalog.catalog.generation;
                Ok(Some(CatalogObservation::Catalog(tx, catalog)))
            }
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-target-pointer"
            ))]
            Inbound::Pointer(_) => unreachable!("a panel has no catalog"),
            #[cfg(feature = "experimental-output-bindings")]
            Inbound::OutputBindings(_) => unreachable!("a panel has no catalog"),
            Inbound::NativePublication(_)
            | Inbound::Native(_)
            | Inbound::Frame(_)
            | Inbound::Indicators(_, _)
            | Inbound::FocusedLabels(_, _)
            | Inbound::IndicatorOutcome(_, _)
            | Inbound::WheelSteps(_, _)
            | Inbound::Descriptor(_)
            | Inbound::ApplicationCatalog(..) => {
                unreachable!("position() only matches Content, Catalog and CatalogOutcome variants")
            }
        }
    }

    /// Atomically queue the revision-8 Begin/chunks and common End while
    /// registering their exact ordinary presentation metadata. Catalog generation
    /// is immutable wire provenance; it does not make Prepared targets active.
    pub fn enqueue_catalog_candidate(
        &mut self,
        lifecycle: &mut ContentLifecycle,
        transaction: TransactionId,
        begin: &CatalogCandidateBegin,
        chunks: &[ContentCandidateChunk],
        end: &ContentCandidateEnd,
    ) -> Result<(), ShellClientError> {
        self.enqueue_catalog_candidate_tracked(lifecycle, transaction, begin, chunks, end)
            .map(|_| ())
    }

    /// [`Self::enqueue_catalog_candidate`] with its tickets: one on the file
    /// wire (the whole candidate is one record), one per frame on the socket.
    pub fn enqueue_catalog_candidate_tracked(
        &mut self,
        lifecycle: &mut ContentLifecycle,
        transaction: TransactionId,
        begin: &CatalogCandidateBegin,
        chunks: &[ContentCandidateChunk],
        end: &ContentCandidateEnd,
    ) -> Result<Admission, ShellClientError> {
        self.require_catalog()?;
        if chunks.len() > MAX_QUEUED_FRAMES / 2 - 2 {
            return Err(ShellClientError::QueueSaturated);
        }
        if begin.content.grant.connection_epoch != self.connection_epoch() {
            return Err(ShellClientError::WrongDirection);
        }
        let mut records = vec![ShellContentRecord::CandidateBegin(begin.content.clone())];
        records.extend(
            chunks
                .iter()
                .cloned()
                .map(ShellContentRecord::CandidateChunk),
        );
        records.push(ShellContentRecord::CandidateEnd(end.clone()));
        let metadata = candidate::metadata(transaction, &records)?;
        let units = self.wire.encode(Outbound::CatalogCandidateGroup {
            transaction,
            begin: begin.clone(),
            chunks: chunks.to_vec(),
            end: end.clone(),
        })?;
        let admission = self
            .output
            .enqueue_after(units, false, &mut self.ledger, || {
                lifecycle
                    .register(metadata)
                    .map_err(ShellClientError::Lifecycle)
            })
            .inspect_err(|_| self.wire.cancel_encoded())?;
        self.wire.commit_encoded();
        Ok(admission)
    }

    /// Reserve ACK and exact activation together before a UI effect. There is
    /// no I/O after admission. Cancellation must use neither ACK nor activation.
    pub fn enqueue_catalog_action_response(
        &mut self,
        transaction: TransactionId,
        ack: &ContentActionAck,
        activation: Option<(TransactionId, &CatalogActivation)>,
    ) -> Result<(), ShellClientError> {
        self.enqueue_catalog_action_response_tracked(transaction, ack, activation)
            .map(|_| ())
    }

    /// [`Self::enqueue_catalog_action_response`] with its tickets: the ACK
    /// first, then the activation when there is one.
    pub fn enqueue_catalog_action_response_tracked(
        &mut self,
        transaction: TransactionId,
        ack: &ContentActionAck,
        activation: Option<(TransactionId, &CatalogActivation)>,
    ) -> Result<Admission, ShellClientError> {
        self.require_catalog()?;
        if ack.grant.connection_epoch != self.connection_epoch() {
            return Err(ShellClientError::WrongDirection);
        }
        if let Some((_, activation)) = activation {
            let action = &activation.action;
            let expected = ContentActionAck {
                grant: action.grant,
                output: action.output,
                candidate_generation: action.candidate_generation,
                presentation_epoch: action.presentation_epoch,
                interaction_generation: action.interaction_generation,
                allocation: action.allocation,
                target_id: action.target_id,
                target_generation: action.target_generation,
                action_id: action.action_id,
                event_id: action.event_id,
                disposition: 1,
            };
            // The response pair must name the same presented action before
            // either record can acquire queue or submission custody.
            if *ack != expected {
                return Err(ShellClientError::WrongDirection);
            }
        }
        self.admit(
            Outbound::CatalogActionResponse {
                transaction,
                ack: ack.clone(),
                activation: activation.map(|(tx, activation)| (tx, activation.clone())),
            },
            true,
        )
    }
}
