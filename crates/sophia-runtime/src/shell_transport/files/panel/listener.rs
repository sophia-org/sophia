//! Disposable Linux launcher only. The role already owns a private directory.
//! Queue the sibling stream before asking for allocations. Its one accept
//! never waits and can only join the same peer and protected 9P admission.
use super::*;
#[cfg(feature = "experimental-resident-transfer")]
use crate::private_transfer::{Failure, PanelPlan, PanelSetup};
use crate::{PolicyPeerIdentity, ShellComponentTransport};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::mpsc::SyncSender;

pub(in crate::shell_transport::files) struct Pending {
    path: PathBuf,
    listener: UnixListener,
    expected: PolicyPeerIdentity,
    #[cfg(feature = "experimental-resident-transfer")]
    observation: Option<(PanelSetup, bool)>,
    grant: ContentGrant,
    budget: PanelBudget,
    report: SyncSender<PanelFault>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn io(error: std::io::Error) -> ShellTransportError {
    ShellTransportError::Io(format!("private panel channel: {error}"))
}

impl ShellComponentTransport {
    /// Collect one local setup receipt. The optional refusal control only
    /// reduces this attempt's own allowance, never the host's limit.
    #[cfg(feature = "experimental-resident-transfer")]
    pub fn arm_resident_panel_stream(
        &mut self,
        budget: PanelBudget,
        report: SyncSender<PanelFault>,
        short: bool,
    ) -> Result<PanelSetup, ShellTransportError> {
        self.arm_panel_stream(budget, report)?;
        let pending = self
            .wire
            .as_mut()
            .and_then(|w| w.listener.as_mut())
            .ok_or(ShellTransportError::WrongContentGrant)?;
        let setup = PanelSetup::default();
        pending.observation = Some((setup.clone(), short));
        Ok(setup)
    }

    /// Arm the selected, authenticated connection before publishing output
    /// facts. A normal welcome cannot open a second socket.
    pub fn arm_panel_stream(
        &mut self,
        budget: PanelBudget,
        report: SyncSender<PanelFault>,
    ) -> Result<(), ShellTransportError> {
        let refused = || ShellTransportError::WrongContentGrant;
        if !crate::shell_transport::negotiation_panel::transfer_profile(self.capabilities)
            || !self.authentication_required
            || self.peer_closed
        {
            return Err(refused());
        }
        let grant = self.content_grant().ok_or_else(refused)?;
        let expected = self.endpoint.active_peer().ok_or_else(refused)?;
        let path = self.socket_path().with_file_name("pixel-v1.sock");
        let wire = self.wire.as_mut().ok_or_else(refused)?;
        if wire.image.is_some() || wire.panel.is_some() || wire.listener.is_some() {
            return Err(refused());
        }
        #[cfg(feature = "experimental-resident-transfer")]
        let listener = crate::role_endpoint::byte_listener(&path).map_err(io)?;
        #[cfg(not(feature = "experimental-resident-transfer"))]
        let listener = UnixListener::bind(&path).map_err(io)?;
        let pending = Pending {
            path,
            listener,
            expected,
            #[cfg(feature = "experimental-resident-transfer")]
            observation: None,
            grant,
            budget,
            report,
        };
        std::fs::set_permissions(&pending.path, std::fs::Permissions::from_mode(0o600))
            .map_err(io)?;
        pending.listener.set_nonblocking(true).map_err(io)?;
        wire.listener = Some(pending);
        Ok(())
    }
}

impl ShellFileWire {
    /// Called before the last allocation reply is made readable. A missing
    /// or foreign stream aborts this attempt. No replacement peer, no wait.
    pub(in crate::shell_transport) fn join_panel_stream(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some(pending) = self.listener.as_ref() else {
            return Ok(());
        };
        let refused = || ShellTransportError::WrongContentGrant;
        let store = epochs.allocations(pending.grant).ok_or_else(refused)?;
        let count = store.outputs().len();
        let panels = store.snapshots();
        if !matches!(count, 1 | 2) || panels.len() > count {
            return Err(refused());
        }
        if panels.len() < count {
            return Ok(());
        }
        let pending = self.listener.take().ok_or_else(refused)?;
        let (socket, _) = pending.listener.accept().map_err(io)?;
        #[cfg(feature = "experimental-resident-transfer")]
        sophia_linux_peer::byte_stream::verify(std::os::fd::AsFd::as_fd(&socket)).map_err(io)?;
        let cred = rustix::net::sockopt::socket_peercred(&socket).map_err(|_| refused())?;
        if cred.uid.as_raw() != pending.expected.uid
            || cred.pid.as_raw_pid() as u32 != pending.expected.pid
        {
            return Err(refused());
        }
        socket.set_nonblocking(true).map_err(io)?;
        let admission = self
            .server
            .export()
            .admission_context()
            .ok_or_else(refused)?;
        // These targets are private to the grant. Content placement still
        // uses the real output and allocation generations from the registry.
        let outputs = panels
            .iter()
            .enumerate()
            .map(|(i, p)| PanelOutput {
                output: p.output,
                allocation: p.allocation,
                target: SurfaceId::new(i as u32, 1),
            })
            .collect();
        #[cfg(feature = "experimental-resident-transfer")]
        let plan = PanelPlan::new(
            panels.iter().map(|p| (p.pixel.width, p.pixel.height)),
            PanelPlan::queue(&socket).map_err(|_| refused())?,
        )
        .map_err(|_| refused())?;
        #[cfg(feature = "experimental-resident-transfer")]
        let bytes =
            pending
                .budget
                .bytes
                .within(if matches!(pending.observation, Some((_, true))) {
                    plan.charge - 1
                } else {
                    plan.charge
                });
        #[cfg(not(feature = "experimental-resident-transfer"))]
        let bytes = pending.budget.bytes.clone();
        let config = PanelChannel {
            grant: pending.grant,
            admission,
            channel: pending.grant.content_grant_epoch,
            topology: store.facts_generation(),
            outputs,
            engine: EngineInstance::next().ok_or_else(refused)?,
            budget: PanelBudget {
                bytes: bytes.clone(),
                sources: pending.budget.sources.clone(),
            },
            report: pending.report.clone(),
            socket,
        };
        let result = self.start_panel(epochs, config, Instant::now());
        #[cfg(feature = "experimental-resident-transfer")]
        if let Some((evidence, _)) = &pending.observation {
            let charged = bytes.used();
            let receipt = match result {
                Ok(()) if charged == plan.charge => Ok(()),
                Ok(()) => Err(Failure::Budget),
                Err(PanelStop::Transfer(Errno::ENOSPC)) => Err(Failure::Budget),
                Err(PanelStop::Transfer(Errno::EIO)) => Err(Failure::Unbacked),
                Err(PanelStop::Registration(failure)) => Err(failure),
                Err(_) => Err(Failure::Invalid),
            };
            evidence.record(plan, charged, receipt);
            if result.is_ok() && receipt.is_err() {
                self.export_mut().end_transfer();
                self.panel = None;
                return Err(refused());
            }
        }
        result.map_err(|_| refused())
    }
}
