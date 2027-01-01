//! The two helpers belong to the same supervised launch. Each helper
//! reads just its own source and writes just its own four destinations.
use super::*;

pub struct OutputPullPanels {
    panels: [PullPanel; 2],
    #[cfg(feature = "test-support")]
    pub(crate) measured: [[u64; 2]; 2],
}

/// Query the actual source file and both destination pairs before the
/// handoff. No job has started, so each mapped slice is still accessible.
#[cfg(feature = "test-support")]
fn measured(panel: &mut PullPanel) -> Result<[u64; 2], Failure> {
    let source = panel
        .source
        .as_ref()
        .ok_or(Failure::Unbacked)?
        .metadata()
        .map_err(|_| Failure::Unbacked)?
        .len();
    let child = panel.popout.as_mut().ok_or(Failure::Unbacked)?;
    let mut destinations = 0;
    for storage in panel.receiver.free.iter_mut().chain(&mut child.free) {
        let mapping = storage.unfilled_mapping().ok_or(Failure::Unbacked)?;
        destinations += mapping.bytes().len() as u64;
    }
    Ok([source, destinations])
}

impl OutputPullPanels {
    /// `grant` describes the first bar. The output owner binds the four
    /// private targets to allocations only after authenticating the launch.
    pub fn prepare(grant: Grant, budget: &PanelBudget) -> Result<(Self, [PullExit; 2]), Failure> {
        let extent = sophia_linux_peer::ResidentPixels::extent(grant.capacity)
            .map_err(|_| Failure::Invalid)?;
        let [a, b] = output_funding::reserve(grant, budget, extent, || {
            budget.bytes.release_place().ok_or(Failure::Budget)
        })?;
        // Dropping a partially prepared launch closes its helper. Its
        // quarantine holds the destinations until the helper is reaped.
        let (first, first_exit) = PullPanel::start_pair(a.bar, a.popout, a.slot, budget)?;
        let (second, second_exit) = PullPanel::start_pair(b.bar, b.popout, b.slot, budget)?;
        let panels = [first, second];
        #[cfg(feature = "test-support")]
        let mut panels = panels;
        Ok((
            Self {
                #[cfg(feature = "test-support")]
                measured: [measured(&mut panels[0])?, measured(&mut panels[1])?],
                panels,
            },
            [first_exit, second_exit],
        ))
    }

    /// Hand off both files in source order or leave the channel unchanged.
    /// A process exit alone cannot establish that all aliases are gone.
    pub fn attach(&mut self, channel: &mut crate::LaunchChannel) -> io::Result<()> {
        let [first, second] = &mut self.panels;
        let missing = io::ErrorKind::AlreadyExists;
        channel.check_panel_sources([
            first.source.as_ref().ok_or(missing)?,
            second.source.as_ref().ok_or(missing)?,
        ])?;
        if !QueueCharge::expose_pair([&first.receiver._queue, &second.receiver._queue]) {
            return Err(missing.into());
        }
        let reservation = channel.reservation();
        first.reservation = Some(reservation.clone());
        second.reservation = Some(reservation);
        channel.panel_sources = Some([
            first.source.take().expect("checked first source").into(),
            second.source.take().expect("checked second source").into(),
        ]);
        Ok(())
    }

    pub fn bind_supervisor(
        &mut self,
        supervisor: &mut crate::ProcessSupervisor,
    ) -> io::Result<crate::LaunchCustody> {
        let [first, second] = &mut self.panels;
        let custody = first.bind_supervisor(supervisor)?;
        second.peer.clone_from(&first.peer);
        Ok(custody)
    }

    /// One checked intake owner per source, in inherited descriptor order.
    /// Each bar and its optional child share a helper and take turns. The
    /// other source has a separate readiness fd, job and destination pool.
    pub fn into_panels(self, pid: u32, budget: &PanelBudget) -> Result<[PullPanel; 2], Failure> {
        if !self.panels.iter().all(|panel| panel.matches(pid, budget)) {
            return Err(Failure::Stale);
        }
        Ok(self.panels)
    }
}

#[path = "../../../tests/support/output_pull.rs"]
mod tests;
