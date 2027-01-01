//! Disposable Linux launcher only. The role already owns a private directory.
//! Queue the sibling stream before asking for allocations. Its one accept
//! never waits and can only join the same peer and protected 9P admission.
use super::*;
#[cfg(feature = "experimental-resident-transfer")]
use crate::private_transfer::{Failure, PanelPlan, PanelSetup};
use crate::{PolicyPeerIdentity, ShellComponentTransport};
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
#[cfg(feature = "experimental-resident-transfer")]
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

pub(in crate::shell_transport::files) struct Pending {
    listening: Binding,
    expected: PolicyPeerIdentity,
    #[cfg(feature = "experimental-resident-transfer")]
    observation: Option<(PanelSetup, bool)>,
    grant: ContentGrant,
    budget: PanelBudget,
    report: SyncSender<PanelFault>,
}

#[cfg(all(test, target_arch = "x86_64", feature = "native-pixel-pull"))]
impl Pending {
    /// What `arm_panel_pull` stores, for a lane whose peer is this process.
    pub(in crate::shell_transport::files) fn local_pull(
        grant: ContentGrant,
        budget: PanelBudget,
        report: SyncSender<PanelFault>,
        lane: crate::private_transfer::PullPanel,
    ) -> Self {
        Self {
            listening: Binding::Pull(Box::new(lane)),
            expected: PolicyPeerIdentity {
                pid: std::process::id(),
                uid: rustix::process::geteuid().as_raw(),
            },
            observation: None,
            grant,
            budget,
            report,
        }
    }
}

enum Binding {
    Stream(Listening),
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    Pull(Box<crate::private_transfer::PullPanel>),
}

pub(in crate::shell_transport) struct Listening {
    path: PathBuf,
    pub(in crate::shell_transport) listener: UnixListener,
    queue: Arc<crate::private_transfer::QueueCharge>,
}

// Drop the accepted socket before returning its allowance on any
// credential, grant or allocation error.
pub(in crate::shell_transport) struct Accepted {
    socket: UnixStream,
    queue: Arc<crate::private_transfer::QueueCharge>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn io(error: std::io::Error) -> ShellTransportError {
    ShellTransportError::Io(format!("private panel channel: {error}"))
}

impl Listening {
    pub(in crate::shell_transport) fn bind(
        path: PathBuf,
        bytes: &crate::image_budget::ImageBudget,
    ) -> Result<Self, ShellTransportError> {
        let fd = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            None,
        )
        .map_err(|err| io(err.into()))?;
        #[cfg(feature = "experimental-resident-transfer")]
        sophia_linux_peer::byte_stream::restrict(fd.as_fd()).map_err(io)?;
        #[cfg(feature = "experimental-resident-transfer")]
        let allowance =
            PanelPlan::queue(&fd).map_err(|_| ShellTransportError::WrongContentGrant)?;
        #[cfg(not(feature = "experimental-resident-transfer"))]
        let allowance = crate::shell_transport::files::export::transfer::SUPPLIED_QUEUE;
        let queue = crate::private_transfer::QueueCharge::local(
            bytes
                .reserve(allowance)
                .map_err(|_| ShellTransportError::ContentQueueSaturated)?,
        );
        let address = SocketAddrUnix::new(&path).map_err(|err| io(err.into()))?;
        net::bind(&fd, &address).map_err(|err| io(err.into()))?;
        let listening = Listening {
            path,
            listener: UnixListener::from(fd),
            queue,
        };
        std::fs::set_permissions(&listening.path, std::fs::Permissions::from_mode(0o600))
            .map_err(io)?;
        // Linux admits one pending connection at backlog zero. This limits
        // pending peers, not the memory a sender can put in the queue.
        net::listen(&listening.listener, 0).map_err(|err| io(err.into()))?;
        #[cfg(feature = "experimental-resident-transfer")]
        sophia_linux_peer::byte_stream::verify(listening.listener.as_fd()).map_err(io)?;
        Ok(listening)
    }

    pub(in crate::shell_transport) fn accept(self) -> Result<Accepted, ShellTransportError> {
        let queue = self.queue.clone();
        let (socket, _) = self.listener.accept().map_err(io)?;
        drop(self);
        socket.set_nonblocking(true).map_err(io)?;
        // No request has been issued. Refuse EOF or any bytes already
        // observable here. Later reads still require a matching request.
        if !matches!(
            net::recv(&socket, &mut [0u8; 1][..], net::RecvFlags::PEEK),
            Err(rustix::io::Errno::AGAIN)
        ) {
            return Err(ShellTransportError::WrongContentGrant);
        }
        Ok(Accepted { socket, queue })
    }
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

    /// Bind only the pre-launched source. No producer-facing pixel socket.
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    pub fn arm_panel_pull(
        &mut self,
        budget: PanelBudget,
        report: SyncSender<PanelFault>,
        lane: crate::private_transfer::PullPanel,
    ) -> Result<(), ShellTransportError> {
        let refused = || ShellTransportError::WrongContentGrant;
        let grant = self.content_grant().ok_or_else(refused)?;
        #[cfg(feature = "experimental-output-bindings")]
        if crate::shell_transport::negotiation_panel::output_bar(self.capabilities) {
            return Err(refused());
        }
        if !crate::shell_transport::negotiation_panel::pull_profile(self.capabilities)
            || lane.supports_popout()
                != crate::shell_transport::negotiation_panel::paired_bar(self.capabilities)
            || !self.authentication_required
            || self.peer_closed
            || lane.grant.scope.connection != grant.connection_epoch
            || lane.grant.scope.grant != grant.content_grant_epoch
        {
            return Err(refused());
        }
        let expected = self.endpoint.active_peer().ok_or_else(refused)?;
        if !lane.matches(expected.pid, &budget) {
            return Err(refused());
        }
        let wire = self.wire.as_mut().ok_or_else(refused)?;
        if wire.image.is_some() || wire.panel.is_some() || wire.listener.is_some() {
            return Err(refused());
        }
        wire.listener = Some(Pending {
            listening: Binding::Pull(Box::new(lane)),
            expected,
            observation: None,
            grant,
            budget,
            report,
        });
        Ok(())
    }

    /// Revision 22 only. Both already funded helpers join the same
    /// protected connection before either source can receive a request.
    #[cfg(all(feature = "experimental-output-bindings", target_arch = "x86_64"))]
    pub fn arm_output_pull(
        &mut self,
        budget: PanelBudget,
        report: SyncSender<PanelFault>,
        panels: crate::private_transfer::OutputPullPanels,
    ) -> Result<(), ShellTransportError> {
        let refused = || ShellTransportError::WrongContentGrant;
        if !crate::shell_transport::negotiation_panel::output_bar(self.capabilities)
            || !self.authentication_required
            || !self.endpoint.has_panel_listener()
            || self.peer_closed
        {
            return Err(refused());
        }
        let grant = self.content_grant().ok_or_else(refused)?;
        let expected = self.endpoint.active_peer().ok_or_else(refused)?;
        let wire = self.wire.as_mut().ok_or_else(refused)?;
        if wire.image.is_some()
            || wire.panel.is_some()
            || wire.listener.is_some()
            || wire.output_lanes.is_some()
            || !wire.export().disclose_transfer()
            || wire.export().output_owner().is_none()
        {
            return Err(refused());
        }
        let admission = wire
            .server
            .export_mut()
            .check_side_channel(wire.connection, Instant::now())
            .map_err(|_| refused())?;
        wire.output_lanes = Some(super::output::OutputLanes::bind(
            wire.export_mut(),
            grant,
            expected,
            admission,
            &budget,
            report,
            panels,
        )?);
        Ok(())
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
            || crate::shell_transport::negotiation_panel::pull_profile(self.capabilities)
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
        let budget = PanelBudget {
            // Attribute this stream and its images even while other grants
            // spend from the same parent.
            bytes: budget.bytes.within(u64::MAX),
            sources: budget.sources,
        };
        let listening = Listening::bind(path, &budget.bytes)?;
        let pending = Pending {
            listening: Binding::Stream(listening),
            expected,
            #[cfg(feature = "experimental-resident-transfer")]
            observation: None,
            grant,
            budget,
            report,
        };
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
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            if self.export().parked() {
                return self.reopen_launcher(epochs);
            }
            return Ok(());
        };
        let refused = || ShellTransportError::WrongContentGrant;
        let store = epochs.allocations(pending.grant).ok_or_else(refused)?;
        let count = expected_panels(epochs.profile(pending.grant), store);
        let panels = store.snapshots();
        if !matches!(count, 1 | 2) || panels.len() > count {
            return Err(refused());
        }
        if panels.len() < count {
            return Ok(());
        }
        let pending = self.listener.take().ok_or_else(refused)?;
        let listening = match pending.listening {
            Binding::Stream(listening) => listening,
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Binding::Pull(pull) => {
                if !pull.matches(pending.expected.pid, &pending.budget) {
                    return Err(refused());
                }
                let [p] = panels.as_slice() else {
                    return Err(refused());
                };
                let admission = self
                    .server
                    .export()
                    .admission_context()
                    .ok_or_else(refused)?;
                let config = PanelChannel {
                    grant: pending.grant,
                    admission,
                    channel: pending.grant.content_grant_epoch,
                    topology: store.facts_generation(),
                    outputs: vec![PanelOutput {
                        output: p.output,
                        allocation: p.allocation,
                        target: SurfaceId::new(0, 1),
                    }],
                    engine: EngineInstance::next().ok_or_else(refused)?,
                    budget: pending.budget,
                    report: pending.report,
                    socket: super::super::export::transfer::Feed::Pull(pull),
                };
                return self
                    .start_panel(epochs, config, Instant::now(), None)
                    .map_err(|_| refused());
            }
        };
        let accepted = listening.accept()?;
        #[cfg(feature = "experimental-resident-transfer")]
        sophia_linux_peer::byte_stream::verify(accepted.socket.as_fd()).map_err(io)?;
        let cred =
            rustix::net::sockopt::socket_peercred(&accepted.socket).map_err(|_| refused())?;
        if cred.uid.as_raw() != pending.expected.uid
            || cred.pid.as_raw_pid() as u32 != pending.expected.pid
        {
            return Err(refused());
        }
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
            PanelPlan::queue(&accepted.socket).map_err(|_| refused())?,
        )
        .map_err(|_| refused())?;
        #[cfg(feature = "experimental-resident-transfer")]
        let bytes =
            pending
                .budget
                .bytes
                .within(if matches!(pending.observation, Some((_, true))) {
                    plan.charge - plan.queue - 1
                } else {
                    plan.charge - plan.queue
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
                bytes,
                sources: pending.budget.sources,
            },
            report: pending.report,
            socket: accepted.socket,
        };
        let result = self.start_panel(epochs, config, Instant::now(), Some(accepted.queue.clone()));
        drop(accepted.queue);
        #[cfg(feature = "experimental-resident-transfer")]
        if let Some((evidence, _)) = &pending.observation {
            let charged = pending.budget.bytes.used();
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
