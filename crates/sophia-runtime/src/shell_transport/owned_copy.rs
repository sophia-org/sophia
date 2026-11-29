//! Experimental ring proposals share the persistent image owner and worker.
//!
//! Offers and completions propose work; this owner accepts transitions against
//! the current export and registry. Journal publication is a separate next
//! action, retained under backpressure. No completion authorizes a resource.
use super::{ShellComponentTransport, ShellTransportError};
use crate::owned_ring_protocol::{Identity, Offer};
use crate::{
    ContentEpochRegistry, IsbImageWithdrawal, IsbValidationCompletion, IsbValidationWorker,
    OwnedCopyImageJobs, OwnedCopyImageSettlement, OwnedRing,
};
use sophia_protocol::ContentReason;
use std::time::Instant;

mod admission;
#[cfg(feature = "experimental-native-frame-transaction")]
mod frame;
#[cfg(test)]
#[path = "../../tests/support/shell_owned_copy_owner.rs"]
mod tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/support/owned_ring_transport.rs"]
pub(in crate::shell_transport) mod wire_tests;

struct ActiveRing {
    identity: Identity,
    ring: OwnedRing,
}

/// A successful reservation owns one table slot until its release is journaled
/// or its old journal is gone. Preserve full ring identity across reconnects.
#[cfg_attr(
    feature = "experimental-native-frame-transaction",
    expect(
        clippy::large_enum_variant,
        reason = "four inline settlement slots avoid a per-frame allocation"
    )
)]
enum Work {
    Working {
        identity: Identity,
        job: u64,
        withdrawn: bool,
        handed_off: bool,
    },
    Releasing {
        identity: Identity,
        settlement: OwnedCopyImageSettlement,
        handed_off: bool,
    },
}

#[derive(Clone, Copy)]
enum Decision {
    AwaitingAdmission,
    Refusing(ContentReason),
}

#[derive(Clone, Copy)]
struct Waiting {
    offer: Offer,
    deadline: Instant,
    decision: Decision,
}

#[derive(Default)]
pub(super) struct OwnedCopyOwner {
    active: Option<ActiveRing>,
    jobs: OwnedCopyImageJobs,
    work: [Option<Work>; 4],
    waiting: Option<Waiting>,
    setup_deadline: Option<Instant>,
}

impl OwnedCopyOwner {
    /// G3-5d d-2b3d, test-support only: the identities whose settled source
    /// work still awaits its journaled SlotReleased.
    #[cfg(any(test, feature = "test-support"))]
    pub fn releasing(&self) -> Vec<Identity> {
        self.work
            .iter()
            .flatten()
            .filter_map(|work| match work {
                Work::Releasing { identity, .. } => Some(*identity),
                Work::Working { .. } => None,
            })
            .collect()
    }

    pub fn pending(&self) -> usize {
        self.work.iter().flatten().count()
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.jobs
            .deadline()
            .into_iter()
            .chain(self.setup_deadline)
            .chain(self.waiting.and_then(|waiting| {
                matches!(waiting.decision, Decision::AwaitingAdmission).then_some(waiting.deadline)
            }))
            .min()
    }

    pub fn receive(
        &mut self,
        completion: IsbValidationCompletion,
    ) -> Result<(), IsbValidationCompletion> {
        self.jobs.receive(completion)
    }

    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        any(test, feature = "experimental-combined-frame-job")
    ))]
    pub fn receive_forwarded(
        &mut self,
        job: u64,
        result: Result<crate::ValidatedIsbPixels, crate::IsbValidationFailure>,
    ) -> Result<(), Result<crate::ValidatedIsbPixels, crate::IsbValidationFailure>> {
        self.jobs.receive_forwarded(job, result)
    }

    pub fn service<P: Send + 'static>(
        &mut self,
        transport: &mut ShellComponentTransport,
        epochs: &mut ContentEpochRegistry,
        worker: &mut IsbValidationWorker<P>,
        now: u64,
        instant: Instant,
        other_pending: usize,
    ) -> Result<(), ShellTransportError> {
        self.service_with(
            transport,
            epochs,
            worker,
            now,
            instant,
            other_pending,
            #[cfg(all(
                feature = "experimental-native-frame-transaction",
                any(test, feature = "experimental-combined-frame-job")
            ))]
            None,
        )
    }

    /// `service`, with a combined frame admitted through `hooks`.
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        any(test, feature = "experimental-combined-frame-job")
    ))]
    pub fn service_combined<P: Send + 'static>(
        &mut self,
        transport: &mut ShellComponentTransport,
        epochs: &mut ContentEpochRegistry,
        worker: &mut IsbValidationWorker<P>,
        now: u64,
        instant: Instant,
        other_pending: usize,
        hooks: &mut (dyn crate::CombinedFrameHooks<P> + '_),
    ) -> Result<(), ShellTransportError> {
        self.service_with(
            transport,
            epochs,
            worker,
            now,
            instant,
            other_pending,
            Some(hooks),
        )
    }

    fn service_with<P: Send + 'static>(
        &mut self,
        transport: &mut ShellComponentTransport,
        epochs: &mut ContentEpochRegistry,
        worker: &mut IsbValidationWorker<P>,
        now: u64,
        instant: Instant,
        other_pending: usize,
        #[cfg(all(
            feature = "experimental-native-frame-transaction",
            any(test, feature = "experimental-combined-frame-job")
        ))]
        hooks: Option<&mut (dyn crate::CombinedFrameHooks<P> + '_)>,
    ) -> Result<(), ShellTransportError> {
        let current = transport
            .files_mut()
            .and_then(|files| files.export().owned_current_identity());
        if self.active.as_ref().map(|active| active.identity) != current {
            // In-flight read tickets retain the descriptor and source charge.
            self.active = None;
        }
        self.setup_deadline = None;
        if let Some(files) = transport.files_mut() {
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            files.reserve_control_memory(epochs)?;
            let before = files.export().owned_publication_sequence();
            let setup = files.export_mut().service_owned_ring_setup(epochs, instant);
            if before != files.export().owned_publication_sequence() {
                files.image_publication_pending();
            }
            match setup {
                Ok(Some((identity, ring))) => {
                    self.active = Some(ActiveRing { identity, ring });
                }
                Ok(None) | Err(sophia_9p::Errno::EAGAIN) => {}
                Err(error) => return Err(export_error("setup", error)),
            }
            if self.active.is_none() {
                self.setup_deadline = files.export().owned_deadline();
            }
        }
        let current = transport
            .files_mut()
            .and_then(|files| files.export().owned_current_identity());
        for entry in self.work.iter_mut().flatten() {
            if let Work::Working {
                identity,
                job,
                withdrawn,
                ..
            } = entry
                && Some(*identity) != current
                && !*withdrawn
            {
                self.jobs
                    .withdraw(epochs, worker, *job, IsbImageWithdrawal::ChannelLost, now)?;
                *withdrawn = true;
            }
        }
        self.jobs.observe_store_stops(epochs, worker, now)?;
        self.jobs.expire(epochs, worker, instant, now)?;
        self.reconcile(epochs, now);
        self.publish_releases(transport, current, epochs, now)?;
        self.propose_offer(transport, epochs, worker, now, instant, other_pending)?;
        #[cfg(feature = "experimental-native-frame-transaction")]
        self.propose_frame_commit(
            transport,
            epochs,
            worker,
            now,
            instant,
            other_pending,
            #[cfg(any(test, feature = "experimental-combined-frame-job"))]
            hooks,
        )?;
        Ok(())
    }

    fn reconcile(&mut self, epochs: &mut ContentEpochRegistry, now: u64) {
        while let Some(settlement) = self.jobs.reconcile(epochs, now) {
            let entry = self
                .work
                .iter_mut()
                .find(|entry| {
                    matches!(entry, Some(Work::Working { job, .. })
                        if *job == settlement.admission.worker_job)
                })
                .expect("owned job retains its originating ring");
            let Some(Work::Working {
                identity,
                handed_off,
                ..
            }) = entry.take()
            else {
                unreachable!("matched working job");
            };
            *entry = Some(Work::Releasing {
                identity,
                settlement,
                handed_off,
            });
        }
    }

    fn publish_releases(
        &mut self,
        transport: &mut ShellComponentTransport,
        current: Option<Identity>,
        epochs: &mut ContentEpochRegistry,
        now: u64,
    ) -> Result<(), ShellTransportError> {
        for entry in &mut self.work {
            let Some(Work::Releasing {
                identity,
                settlement,
                handed_off,
            }) = entry
            else {
                continue;
            };
            #[cfg(feature = "experimental-native-frame-transaction")]
            settlement.finish_frame_copy(epochs, now)?;
            #[cfg(not(feature = "experimental-native-frame-transaction"))]
            let _ = (&epochs, now);
            if Some(*identity) != current {
                // Reconciliation consumed the exact retired resource result.
                // A replacement journal never inherits its release event.
                *entry = None;
                continue;
            }
            let Some(active) = self.active.as_mut().filter(|a| a.identity == *identity) else {
                continue;
            };
            let slot = settlement.admission.metadata.request().slot;
            if *handed_off && active.ring.pending_release(slot.slot) != Some(slot) {
                continue;
            }
            transport.publish_ready_slot_status(epochs, settlement)?;
            let files = transport
                .files_mut()
                .ok_or(ShellTransportError::NotConnected)?;
            let before = files.export().owned_publication_sequence();
            let publication = files.export_mut().owned_release(settlement);
            if before != files.export().owned_publication_sequence() {
                files.image_publication_pending();
            }
            match publication {
                Ok(()) => {
                    if *handed_off {
                        assert!(
                            active.ring.confirm_release(slot),
                            "exact finished source read"
                        );
                    }
                    *entry = None;
                }
                // Terminal ResourceStatus must be journaled before slot release.
                Err(sophia_9p::Errno::EAGAIN) => {}
                Err(error) => return Err(export_error("slot release", error)),
            }
        }
        Ok(())
    }
}

impl ShellComponentTransport {
    /// A completed copy can release its slot in this visit if its accepted
    /// status is already the next store event. Never overtake queued output.
    fn publish_ready_slot_status(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        settlement: &OwnedCopyImageSettlement,
    ) -> Result<(), ShellTransportError> {
        // Negotiated frame transactions settle through their own publication pass.
        #[cfg(feature = "experimental-native-frame-transaction")]
        if self.capabilities & sophia_protocol::shell_files::SHELL_FRAME_CAPABILITY != 0 {
            return Ok(());
        }
        if self.output.records() != 0 || settlement.stopped.is_some() || settlement.outcome.is_err()
        {
            return Ok(());
        }
        let Some(event) = epochs
            .resources(self.store_grant)
            .and_then(|store| store.pending_event())
        else {
            return Ok(());
        };
        let sophia_protocol::ShellContentRecord::ResourceStatus(status) = &event.record else {
            return Ok(());
        };
        if status.status != 2
            || status.grant != settlement.admission.grant
            || status.resource != settlement.admission.metadata.request().resource
        {
            return Ok(());
        }
        let admitted =
            match self.prepare_content_record(epochs, event.transaction, &event.record, true) {
                Ok(record) => record,
                Err(ShellTransportError::ContentQueueSaturated) => return Ok(()),
                Err(error) => return Err(error),
            };
        let (_, body) = admitted.record.native()?;
        let grant = self.store_grant;
        let files = self.files_mut().ok_or(ShellTransportError::NotConnected)?;
        // Only spend this offer's reserved status credit. A stale or blocked
        // status stays at the FIFO head for the ordinary resource service.
        match files
            .export_mut()
            .append_owned_status(event.transaction, status, &body)
        {
            Ok(Some(_)) => {
                files.image_publication_pending();
                epochs
                    .resources_mut(grant)
                    .expect("store retained during journal append")
                    .take_event();
            }
            Ok(None) | Err(sophia_9p::Errno::EAGAIN) => {}
            Err(error) => return Err(export_error("owned status", error)),
        }
        Ok(())
    }
}

fn export_error(operation: &str, error: sophia_9p::Errno) -> ShellTransportError {
    ShellTransportError::Io(format!("owned ring {operation}: {error:?}"))
}
