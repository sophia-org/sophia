//! Two independently scheduled sources share the protected attach and its
//! journal. A copy cannot publish on an earlier custody check.
use super::*;
use crate::PolicyPeerIdentity;
use crate::private_transfer::OutputPullPanels;
use rustix::event::{PollFd, PollFlags};
use std::sync::mpsc::SyncSender;

pub(in crate::shell_transport::files) struct OutputLanes {
    grant: ContentGrant,
    expected: PolicyPeerIdentity,
    admission: ClientAdmissionContext,
    work: [sophia_wake::Wake; 2],
}

impl OutputLanes {
    pub(super) fn bind(
        files: &mut ShellFiles,
        grant: ContentGrant,
        expected: PolicyPeerIdentity,
        admission: ClientAdmissionContext,
        budget: &PanelBudget,
        report: SyncSender<PanelFault>,
        panels: OutputPullPanels,
    ) -> Result<Self, ShellTransportError> {
        let refused = || ShellTransportError::WrongContentGrant;
        #[cfg(feature = "test-support")]
        let measured = panels.measured;
        let panels = panels
            .into_panels(expected.pid, budget)
            .map_err(|_| refused())?;
        let wake = || sophia_wake::Wake::new().map_err(|e| ShellTransportError::Io(e.to_string()));
        let work = [wake()?, wake()?];
        files
            .install_output_pull(
                grant,
                report,
                panels,
                work.each_ref().map(|w| w.notifier()),
                #[cfg(feature = "test-support")]
                measured,
            )
            .map_err(|_| refused())?;
        Ok(Self {
            grant,
            expected,
            admission,
            work,
        })
    }

    pub(in crate::shell_transport::files) fn visit_poll_roles<'a>(
        &'a self,
        files: &'a ShellFiles,
        visit: &mut impl FnMut(ShellPollRole, PollFd<'a>),
    ) {
        for (i, work) in self.work.iter().enumerate() {
            visit(ShellPollRole::WireWake, PollFd::new(work, PollFlags::IN));
            if let Some(fd) = files.output_interest(i) {
                visit(
                    ShellPollRole::ImageSocket,
                    PollFd::from_borrowed_fd(fd, PollFlags::IN),
                );
            }
        }
    }

    fn check(&self, wire: &mut ShellFileWire, now: Instant) -> Result<(), PanelStop> {
        let live = wire
            .server
            .export_mut()
            .check_side_channel(wire.connection, now)
            .map_err(PanelStop::Custody)?;
        if live != self.admission || !wire.export().disclose_transfer() {
            return Err(PanelStop::Custody(Errno::ESTALE));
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
        self.check(wire, now)?;
        let store = epochs
            .resources_mut(self.grant)
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        let mut progress = None;
        for (i, work) in self.work.iter().enumerate() {
            work.clear().map_err(|_| PanelStop::Transfer(Errno::EIO))?;
            let step = wire
                .export_mut()
                .visit_output(i, store, now, ms, restricted)
                .map_err(PanelStop::Transfer)?;
            if step == Some(Step::Complete) {
                self.check(wire, Instant::now())?;
                wire.export_mut()
                    .finish_output(i, store)
                    .map_err(PanelStop::Transfer)?;
                progress = Some(Step::Complete);
            } else if progress.is_none() || progress == Some(Step::Waiting) {
                progress = step.or(progress);
            }
        }
        Ok(progress)
    }
}

/// The 9P write decides admission synchronously. Lend the registry's one
/// store to the export just for the input turn, including retries. A revoked
/// empty store occupies the inactive slot. Clunk may drop the receivers
/// during this turn, so the exchange slot lives separately from them.
struct Visit<'a> {
    wire: &'a mut ShellFileWire,
    registry: &'a mut crate::ContentResourceStore,
}

impl<'a> Visit<'a> {
    fn begin(
        wire: &'a mut ShellFileWire,
        registry: &'a mut crate::ContentResourceStore,
    ) -> Result<Self, ShellTransportError> {
        let inactive = wire
            .export_mut()
            .output_visit_store
            .as_deref_mut()
            .filter(|s| !s.funds_popout() && s.grant() == registry.grant())
            .ok_or(ShellTransportError::WrongContentGrant)?;
        std::mem::swap(inactive, registry);
        Ok(Self { wire, registry })
    }
}

impl Drop for Visit<'_> {
    fn drop(&mut self) {
        let active = self
            .wire
            .export_mut()
            .output_visit_store
            .as_deref_mut()
            .expect("the visit slot survives clunk and revoke");
        std::mem::swap(active, self.registry);
    }
}

impl ShellFileWire {
    pub(in crate::shell_transport) fn turn_with_output_store(
        &mut self,
        resources: Option<&mut crate::ContentResourceStore>,
    ) -> Result<(), ShellTransportError> {
        let Some(lanes) = &self.output_lanes else {
            return self.turn();
        };
        let registry = resources
            .filter(|s| s.grant() == lanes.grant && s.funds_popout())
            .ok_or(ShellTransportError::WrongContentGrant)?;
        let visit = Visit::begin(self, registry)?;
        visit.wire.turn()
    }

    pub(super) fn service_output_lanes(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        grant: Option<ContentGrant>,
        peer: Option<PolicyPeerIdentity>,
        now: Instant,
        ms: u64,
        restricted: bool,
    ) -> Result<Option<Step>, PanelStop> {
        let lanes = self
            .output_lanes
            .take()
            .ok_or(PanelStop::Custody(Errno::ESTALE))?;
        let before = self.export().journal().size();
        let outcome = if peer.is_none() {
            Err(PanelStop::PeerClosed)
        } else if grant != Some(lanes.grant) || peer != Some(lanes.expected) {
            Err(PanelStop::Custody(Errno::ESTALE))
        } else {
            lanes.turn(self, epochs, now, ms, restricted)
        };
        self.wake_if_journal_advanced(before);
        if outcome.is_ok() {
            self.output_lanes = Some(lanes);
        } else {
            self.export_mut().end_transfer();
            epochs.collect();
        }
        outcome
    }
}

#[path = "../../../../tests/support/output_lanes.rs"]
mod tests;
