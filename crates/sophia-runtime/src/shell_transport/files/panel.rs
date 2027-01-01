//! Private one- or two-output pilot. The caller, never a 9P message, selects a
//! single admitted component. Its actual registry is borrowed for each
//! bounded visit. A change of allocation, topology or custody ends the trial.
#[cfg(target_os = "linux")]
pub(super) mod listener;
#[cfg(all(
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub(super) mod output;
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

/// A launcher shows one picture, on the output of its granted opening. Other
/// outputs stay in its facts and never owe it a panel. A bar owes one to each.
fn expected_panels(
    profile: Option<ContentStoreProfile>,
    store: &crate::ContentAllocationStore,
) -> usize {
    if profile == Some(ContentStoreProfile::NativeLauncher) {
        1
    } else {
        store.outputs().len()
    }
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
        let launcher = match epochs.profile(grant) {
            Some(ContentStoreProfile::Legacy) => false,
            Some(ContentStoreProfile::NativeLauncher) if cfg!(feature = "native-pixel-pull") => {
                true
            }
            _ => return Err(PanelStop::Custody(Errno::EACCES)),
        };
        let store = epochs
            .allocations(grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        if config.topology != store.facts_generation()
            || !matches!(config.outputs.len(), 1 | 2)
            || expected_panels(epochs.profile(grant), store) != config.outputs.len()
        {
            return Err(PanelStop::OutputChange);
        }
        let get = |site: PanelOutput| {
            store
                .panel_allocation(site.allocation)
                .filter(|a| {
                    a.output == site.output
                        && if launcher {
                            a.role == 3 && a.native_opening.is_some_and(|opening| opening != 0)
                        } else {
                            a.role == 1 && a.edge == 1 && a.native_opening.is_none()
                        }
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
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if wire.export().parked() {
            return Ok(());
        }
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Some(child) = wire.export().panel_popout()
            && store.panel_allocation(child.allocation) != Some(child)
        {
            return Err(PanelStop::AllocationLost);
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
        restricted: bool,
    ) -> Result<Option<Step>, PanelStop> {
        self.work
            .clear()
            .map_err(|_| PanelStop::Transfer(Errno::EIO))?;
        self.check(wire, epochs, now)?;
        let store = epochs
            .resources_mut(self.grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if wire.export().parked() {
            return wire
                .export_mut()
                .drain_launcher(store, self.topology, now, ms)
                .map_err(PanelStop::Transfer);
        }
        if restricted
            && wire
                .export_mut()
                .refuse_waiting_pull(store)
                .map_err(PanelStop::Transfer)?
        {
            return Ok(None);
        }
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
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(in crate::shell_transport) fn park_launcher(&mut self, opening: u64) {
        if self.panel.as_ref().is_some_and(
            |owner| matches!(owner.allocations.as_slice(),[a] if a.native_opening == Some(opening)),
        ) {
            self.export_mut().park_launcher();
        }
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn reopen_launcher(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some(mut owner) = self.panel.take() else {
            return Ok(());
        };
        let result = (|| {
            let refused = || ShellTransportError::WrongContentGrant;
            let [old] = owner.allocations.as_slice() else {
                return Err(refused());
            };
            let Some(previous) = old.native_opening else {
                return Err(refused());
            };
            if !self.export().parked()
                || epochs.profile(owner.grant) != Some(ContentStoreProfile::NativeLauncher)
            {
                return Err(refused());
            }
            owner
                .check(self, epochs, Instant::now())
                .map_err(|_| refused())?;
            let store = epochs.allocations(owner.grant).ok_or_else(refused)?;
            let snapshots = store.snapshots();
            let [next] = snapshots.as_slice() else {
                return Err(refused());
            };
            let next = next.clone();
            if next.role != 3
                || next.output != old.output
                || next.scale_generation != old.scale_generation
                || next.native_opening.is_none_or(|n| n <= previous)
            {
                return Err(refused());
            }
            owner.allocations[0] = next;
            let site = owner.site(0, SurfaceId::new(0, 1)).map_err(|_| refused())?;
            self.export_mut()
                .reopen_launcher(owner.grant, owner.topology, site)
                .map_err(|_| refused())
        })();
        self.panel = Some(owner);
        result
    }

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
        restricted: bool,
    ) -> Result<Option<Step>, PanelStop> {
        let Some(owner) = self.panel.take() else {
            return Ok(None);
        };
        let prev = self.export().journal().size();
        let outcome = owner.turn(self, epochs, now, ms, restricted);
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
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn panel_popout(&self) -> Option<&ContentAllocationSnapshot> {
        self.wire.as_ref()?.export().panel_popout()
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn paired_request(&self) -> Option<[u64; 2]> {
        self.wire.as_ref()?.export().paired_request()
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
        self.service_panel_under_pressure(now, ms, false)
    }

    /// Keep servicing custody, retirement and in-flight work. Under severe
    /// pressure cancel waiting offers before lending a destination.
    pub fn service_panel_under_pressure(
        &mut self,
        now: Instant,
        ms: u64,
        restricted: bool,
    ) -> Result<Option<Step>, PanelStop> {
        let grant = self.state.content_grant();
        let opening = self
            .state
            .native_launcher_state()
            .map(|(opening, _)| opening);
        let Some(wire) = self.state.wire.as_mut() else {
            return Ok(None);
        };
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if wire.output_lanes.is_some() {
            let peer = self
                .state
                .endpoint
                .active_peer()
                .filter(|_| !self.state.peer_closed);
            return wire.service_output_lanes(
                self.content_epochs,
                grant,
                peer,
                now,
                ms,
                restricted,
            );
        }
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        let parked = wire.export().parked();
        #[cfg(not(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        )))]
        let parked = false;
        if let Some(owner) = &wire.panel
            && (self.state.peer_closed
                || grant != Some(owner.grant)
                || !parked
                    && owner.allocations.iter().any(|allocation| {
                        allocation.native_opening.is_some_and(|id| {
                            opening.is_none_or(|current| {
                                current.opening != id
                                    || current.grant != owner.grant
                                    || current.output != allocation.output
                            })
                        })
                    }))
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
        wire.service_panel(self.content_epochs, now, ms, restricted)
    }
}
