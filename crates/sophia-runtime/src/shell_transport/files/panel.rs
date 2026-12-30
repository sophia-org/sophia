//! Private one- or two-output pilot. The caller, never a 9P message, selects a
//! single admitted component. Its actual registry is borrowed for each
//! bounded visit. A change of allocation, topology or custody ends the trial.
#[cfg(target_os = "linux")]
pub(super) mod listener;
pub use super::export::transfer::TransferFault as PanelFault;
use super::export::transfer::{Site, Supplied, SupplyError};
use super::*;
use crate::private_transfer::{PanelBudget, Step};
use crate::shell_transport::ShellTransportConnection;
use crate::{ContentAllocationSnapshot, ContentEpochRegistry, EngineInstance};
use sophia_9p::Errno;
use sophia_protocol::{
    ClientAdmissionContext, ContentAllocationId, ContentGrant, ContentOutputId, Size, SurfaceId,
};

/// One owner decision per stopped channel. A transfer error can have a
/// more precise receiver diagnosis on PanelChannel::report. Never infer a
/// byte error from a changed monitor or an ended admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PanelStop {
    OutputChange,
    AllocationLost,
    Custody(Errno),
    PeerClosed,
    Transfer(Errno),
    #[cfg(feature = "experimental-resident-transfer")]
    Registration(crate::private_transfer::Failure),
}
impl PanelStop {
    /// Stable labels for the disposable supervisor's single cause line.
    pub fn label(self) -> &'static str {
        match self {
            Self::OutputChange => "outputs_changed",
            Self::AllocationLost => "allocation_lost",
            Self::Custody(_) => "custody_ended",
            Self::PeerClosed => "peer_closed",
            Self::Transfer(_) => "transfer_failed",
            #[cfg(feature = "experimental-resident-transfer")]
            Self::Registration(_) => "registration",
        }
    }
}

/// Owner identities only. Neither scale nor size comes from the sender.
#[derive(Clone, Copy)]
pub struct PanelOutput {
    pub output: ContentOutputId,
    pub allocation: ContentAllocationId,
    pub target: SurfaceId,
}

/// The launcher must provide the corresponding stream and admission. The
/// peer cannot turn this on by setting bits in a hello or environment.
pub struct PanelChannel<S = UnixStream> {
    pub admission: ClientAdmissionContext,
    pub grant: ContentGrant,
    pub channel: u64,
    pub topology: u64,
    pub outputs: Vec<PanelOutput>,
    pub engine: EngineInstance,
    pub budget: PanelBudget,
    pub socket: S,
    pub report: std::sync::mpsc::SyncSender<PanelFault>,
}

pub(super) struct Owner {
    // Server::flush consumes the journal wake, even if no further owner
    // turn has started. Keep scheduling of byte work independent.
    pub(super) work: sophia_wake::Wake,
    grant: ContentGrant,
    admission: ClientAdmissionContext,
    topology: u64,
    allocations: Vec<ContentAllocationSnapshot>,
}

impl Owner {
    fn bind<S>(epochs: &ContentEpochRegistry, config: &PanelChannel<S>) -> Result<Self, PanelStop> {
        let grant = config.grant;
        if epochs.profile(grant) != Some(ContentStoreProfile::Legacy) {
            return Err(PanelStop::Custody(Errno::EACCES));
        }
        let store = epochs
            .allocations(grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        if config.topology != store.facts_generation()
            || !matches!(config.outputs.len(), 1 | 2)
            || store.outputs().len() != config.outputs.len()
        {
            return Err(PanelStop::OutputChange);
        }
        let get = |site: PanelOutput| {
            store
                .panel_allocation(site.allocation)
                .filter(|a| {
                    a.output == site.output
                        && a.role == 1
                        && a.edge == 1
                        && a.native_opening.is_none()
                })
                .cloned()
                .ok_or(PanelStop::AllocationLost)
        };
        Ok(Self {
            work: sophia_wake::Wake::new().map_err(|_| PanelStop::Transfer(Errno::ENOSPC))?,
            grant,
            admission: config.admission,
            topology: config.topology,
            allocations: config
                .outputs
                .iter()
                .copied()
                .map(get)
                .collect::<Result<_, _>>()?,
        })
    }

    fn site(&self, index: usize, target: SurfaceId) -> Result<Site, Errno> {
        let a = &self.allocations[index];
        Ok(Site {
            target,
            allocation: [a.allocation.id, a.allocation.generation],
            output: [a.output.id, a.output.generation],
            scale: [a.scale_numerator, a.scale_denominator],
            size: Size {
                width: a.pixel.width.try_into().map_err(|_| Errno::EINVAL)?,
                height: a.pixel.height.try_into().map_err(|_| Errno::EINVAL)?,
            },
        })
    }

    fn check(
        &self,
        wire: &mut ShellFileWire,
        epochs: &ContentEpochRegistry,
        now: Instant,
    ) -> Result<(), PanelStop> {
        let context = wire
            .server
            .export_mut()
            .check_side_channel(wire.connection, now)
            .map_err(PanelStop::Custody)?;
        if context != self.admission {
            return Err(PanelStop::Custody(Errno::EACCES));
        }
        let store = epochs
            .allocations(self.grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        if self.topology != store.facts_generation() {
            return Err(PanelStop::OutputChange);
        }
        if self
            .allocations
            .iter()
            .any(|a| store.panel_allocation(a.allocation) != Some(a))
        {
            return Err(PanelStop::AllocationLost);
        }
        Ok(())
    }

    fn turn(
        &self,
        wire: &mut ShellFileWire,
        epochs: &mut ContentEpochRegistry,
        now: Instant,
        ms: u64,
    ) -> Result<Option<Step>, PanelStop> {
        self.work
            .clear()
            .map_err(|_| PanelStop::Transfer(Errno::EIO))?;
        self.check(wire, epochs, now)?;
        let store = epochs
            .resources_mut(self.grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        let step = wire
            .export_mut()
            .visit_transfer(self.topology, now, ms, Some(store))
            .map_err(PanelStop::Transfer)?;
        if step != Some(Step::Complete) {
            return Ok(step);
        }
        // Completion is still private. Check the live auth owner again at
        // publication. An early read-side verdict cannot authorize this step.
        self.check(wire, epochs, Instant::now())?;
        let store = epochs
            .resources_mut(self.grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        wire.export_mut()
            .finish_transfer(self.topology, None, Some(store))
            .map_err(PanelStop::Transfer)
    }
}

impl ShellFileWire {
    pub(super) fn start_panel<S: Into<super::export::transfer::Feed>>(
        &mut self,
        epochs: &ContentEpochRegistry,
        config: PanelChannel<S>,
        now: Instant,
        prepaid: Option<std::sync::Arc<crate::private_transfer::QueueCharge>>,
    ) -> Result<(), PanelStop> {
        if self.panel.is_some() || self.image.is_some() {
            return Err(PanelStop::Custody(Errno::EACCES));
        }
        let owner = Owner::bind(epochs, &config)?;
        owner.check(self, epochs, now)?;
        let supplied = Supplied {
            grant: owner.grant,
            report: config.report,
            channel: config.channel,
            topology: owner.topology,
            sites: config
                .outputs
                .iter()
                .enumerate()
                .map(|(i, o)| owner.site(i, o.target))
                .collect::<Result<_, _>>()
                .map_err(PanelStop::Transfer)?,
            wake: self.server.wake(),
            work: Some(owner.work.notifier()),
            socket: config.socket.into(),
            prepaid,
            budget: config.budget,
            store_engine: Some(config.engine),
        };
        self.export_mut()
            .supply_transfer(supplied)
            .map_err(|e| match e {
                SupplyError::Wire(errno) => PanelStop::Transfer(errno),
                #[cfg(feature = "experimental-resident-transfer")]
                SupplyError::Registration(failure) => PanelStop::Registration(failure),
            })?;
        self.panel = Some(owner);
        Ok(())
    }

    pub(super) fn service_panel(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        now: Instant,
        ms: u64,
    ) -> Result<Option<Step>, PanelStop> {
        let Some(owner) = self.panel.take() else {
            return Ok(None);
        };
        let prev = self.export().journal().size();
        let outcome = owner.turn(self, epochs, now, ms);
        self.wake_if_journal_advanced(prev);
        if outcome.is_err() || !self.export().disclose_transfer() {
            self.export_mut().end_transfer();
            epochs.collect();
            return outcome.and(Err(PanelStop::Transfer(Errno::ESTALE)));
        }
        // More work already waiting can be behind this completion. An
        // issued transfer waits for its socket or its absolute deadline.
        if matches!(outcome, Ok(Some(Step::Complete | Step::Draining))) {
            owner.work.notifier().notify();
        }
        self.panel = Some(owner);
        outcome
    }
}

impl crate::ShellComponentTransport {
    /// Issued transfer on the protected role, for the guest witness.
    pub fn panel_request(&self) -> Option<(u64, u64, u32)> {
        let wire = self.wire.as_ref()?;
        wire.panel.as_ref()?;
        let (n, output) = wire.export().issued_panel()?;
        Some((n, output, self.endpoint.active_peer()?.pid))
    }
}

impl ShellTransportConnection<'_> {
    /// Explicit, single-use entry for the private disposable owner only.
    pub fn start_panel_transfer(
        &mut self,
        config: PanelChannel,
        now: Instant,
    ) -> Result<(), PanelStop> {
        if self.state.content_grant() != Some(config.grant)
            || self.state.peer_closed
            || !crate::shell_transport::negotiation_panel::transfer_profile(self.state.capabilities)
        {
            return Err(PanelStop::Custody(Errno::ESTALE));
        }
        let wire = self
            .state
            .wire
            .as_mut()
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        wire.start_panel(self.content_epochs, config, now, None)
    }

    /// Call once per owner pass using the existing content store clock.
    pub fn service_panel_transfer(
        &mut self,
        now: Instant,
        ms: u64,
    ) -> Result<Option<Step>, PanelStop> {
        let grant = self.state.content_grant();
        let Some(wire) = self.state.wire.as_mut() else {
            return Ok(None);
        };
        if let Some(owner) = &wire.panel
            && (self.state.peer_closed || grant != Some(owner.grant))
        {
            wire.export_mut().end_transfer();
            wire.panel = None;
            self.content_epochs.collect();
            return Err(if self.state.peer_closed {
                PanelStop::PeerClosed
            } else {
                PanelStop::Custody(Errno::ESTALE)
            });
        }
        wire.service_panel(self.content_epochs, now, ms)
    }
}
