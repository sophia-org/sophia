//! One listener on the protected role. Accept only the first queued peer,
//! before an allocation reply. Recheck authority on both sides of that reply.
//! The worker still owns the layout, deadline and debit before any send.
use super::{ContentStoreProfile, PanelStop, export::Node};
use crate::{
    ContentAllocationSnapshot, ContentEpochRegistry, PolicyPeerIdentity, ShellComponentTransport,
};
use sophia_9p::{Access, ConnectionId, Epoch, Errno, Export, Operation};
use sophia_linux_peer::panel_sheet::{Listener, Peer};
use sophia_protocol::{ClientAdmissionContext, ContentGrant, ContentOutputFactsEntry};
use std::os::fd::AsFd;
use std::time::Instant;

pub(super) enum Slot {
    Idle,
    Listening(Box<(Control, Listener)>),
    Joined(Box<(PanelSheetBinding, Peer)>),
    Spent,
}

#[derive(PartialEq)]
pub(super) struct Control {
    peer: PolicyPeerIdentity,
    connection: ConnectionId,
    control: (u64, u64),
    admission: ClientAdmissionContext,
    grant: ContentGrant,
}

/// One attached panel and its exact placement. Recheck before each use.
pub struct PanelSheetBinding {
    owner: Control,
    topology: u64,
    output: ContentOutputFactsEntry,
    snapshot: ContentAllocationSnapshot,
}

impl PanelSheetBinding {
    pub fn snapshot(&self) -> &ContentAllocationSnapshot {
        &self.snapshot
    }
}

impl ShellComponentTransport {
    fn sheet_control(&mut self, epochs: &ContentEpochRegistry) -> Result<Control, PanelStop> {
        let denied = PanelStop::Custody(Errno::EACCES);
        if self.peer_closed {
            return Err(PanelStop::PeerClosed);
        }
        let grant = self.content_grant.ok_or(denied)?;
        if !self.authentication_required
            || !self.endpoint.has_panel_listener()
            || self.capabilities != crate::shell_transport::negotiation_panel::SHEET_WELCOME
            || self.image_config.is_some()
            || grant != self.store_grant
            || grant.connection_epoch != self.connection_epoch
            || self
                .content_limits
                .as_ref()
                .is_none_or(|l| l.grant != grant)
            || epochs.profile(grant) != Some(ContentStoreProfile::Legacy)
        {
            return Err(denied);
        }
        let peer = self.endpoint.active_peer().ok_or(denied)?;
        let wire = self.wire.as_mut().ok_or(denied)?;
        if wire.panel.is_some()
            || wire.listener.is_some()
            || wire.image.is_some()
            || wire.export().disclose_transfer()
        {
            return Err(denied);
        }
        let connection = wire.connection;
        let socket = wire
            .server
            .barrier_socket(connection)
            .map_err(|_| PanelStop::PeerClosed)?;
        sophia_linux_peer::byte_stream::verify(socket.as_fd()).map_err(|_| denied)?;
        let cred = rustix::net::sockopt::socket_peercred(socket).map_err(|_| denied)?;
        if cred.uid.as_raw() != peer.uid || cred.pid.as_raw_pid() as u32 != peer.pid {
            return Err(denied);
        }
        if sophia_linux_peer::peer_gone(socket.as_fd()).unwrap_or(true) {
            return Err(PanelStop::PeerClosed);
        }
        // Connection IDs are local to a server. Keep the accepted socket identity too.
        let stat = rustix::fs::fstat(socket).map_err(|_| denied)?;
        // Side-channel custody alone does not check the attached root for revocation.
        wire.export_mut()
            .check(&Access {
                connection,
                epoch: Epoch(grant.connection_epoch),
                node: &Node::Root,
                operation: Operation::Getattr,
            })
            .map_err(PanelStop::Custody)?;
        let admission = wire
            .server
            .export_mut()
            .check_side_channel(connection, Instant::now())
            .map_err(PanelStop::Custody)?;
        Ok(Control {
            peer,
            connection,
            control: (stat.st_dev, stat.st_ino),
            admission,
            grant,
        })
    }

    pub fn bind_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<PanelSheetBinding, PanelStop> {
        let owner = self.sheet_control(epochs)?;
        let store = epochs
            .allocations(owner.grant)
            .ok_or(PanelStop::AllocationLost)?;
        let [output] = store.outputs() else {
            return Err(PanelStop::OutputChange);
        };
        let [snapshot] = store
            .snapshots()
            .try_into()
            .map_err(|_| PanelStop::AllocationLost)?;
        if store.panel_allocation(snapshot.allocation).is_none()
            || snapshot.output != output.output
            || snapshot.role != 1
            || snapshot.edge != 1
            || snapshot.native_opening.is_some()
        {
            return Err(PanelStop::AllocationLost);
        }
        Ok(PanelSheetBinding {
            owner,
            topology: store.facts_generation(),
            output: output.clone(),
            snapshot,
        })
    }

    pub fn check_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
        binding: &PanelSheetBinding,
    ) -> Result<(), PanelStop> {
        let current = self.bind_panel_sheet(epochs)?;
        if current.owner != binding.owner {
            return Err(PanelStop::Custody(Errno::ESTALE));
        }
        if current.topology != binding.topology || current.output != binding.output {
            return Err(PanelStop::OutputChange);
        }
        if current.snapshot != binding.snapshot {
            return Err(PanelStop::AllocationLost);
        }
        Ok(())
    }

    /// Arm after the authenticated welcome and before publishing the facts.
    /// A failed bind also consumes this connection's one opening.
    pub fn arm_panel_sheet(&mut self, epochs: &ContentEpochRegistry) -> Result<(), PanelStop> {
        let slot = &mut self.wire.as_mut().ok_or(PanelStop::PeerClosed)?.sheet;
        if !matches!(slot, Slot::Idle) {
            return Err(PanelStop::Custody(Errno::ESTALE));
        }
        *slot = Slot::Spent;
        let owner = self.sheet_control(epochs)?;
        let store = epochs
            .allocations(owner.grant)
            .ok_or(PanelStop::AllocationLost)?;
        if store.facts_generation() != 0 || !store.outputs().is_empty() {
            return Err(PanelStop::OutputChange);
        }
        let path = self.socket_path().with_file_name("t533.sheet");
        let listener = Listener::bind(&path).map_err(|_| PanelStop::Transfer(Errno::EIO))?;
        self.wire.as_mut().ok_or(PanelStop::PeerClosed)?.sheet =
            Slot::Listening(Box::new((owner, listener)));
        Ok(())
    }

    fn spend_sheet_slot(&mut self) -> Result<Slot, PanelStop> {
        let slot = &mut self.wire.as_mut().ok_or(PanelStop::PeerClosed)?.sheet;
        Ok(std::mem::replace(slot, Slot::Spent))
    }

    fn join_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<(PanelSheetBinding, Peer), PanelStop> {
        let Slot::Listening(pending) = self.spend_sheet_slot()? else {
            return Err(PanelStop::Custody(Errno::ESTALE));
        };
        let (expected, listener) = *pending;
        let binding = self.bind_panel_sheet(epochs)?;
        if binding.owner != expected {
            return Err(PanelStop::Custody(Errno::ESTALE));
        }
        let wire = self.wire.as_mut().ok_or(PanelStop::PeerClosed)?;
        let control = wire
            .server
            .barrier_socket(wire.connection)
            .map_err(|_| PanelStop::PeerClosed)?;
        let peer = listener
            .join(control.as_fd())
            .map_err(|_| PanelStop::Custody(Errno::EACCES))?;
        Ok((binding, peer))
    }

    pub(in crate::shell_transport) fn grant_panel_sheet(
        &mut self,
        epochs: &mut ContentEpochRegistry,
    ) -> Result<(), super::ShellTransportError> {
        let joined = self
            .join_panel_sheet(epochs)
            .map_err(|_| super::ShellTransportError::WrongContentGrant)?;
        // No peer may leave here if publishing the allocation failed.
        self.flush_content_allocation_events(epochs)?;
        let wire = self
            .wire
            .as_mut()
            .ok_or(super::ShellTransportError::WrongContentGrant)?;
        wire.sheet = Slot::Joined(Box::new(joined));
        Ok(())
    }

    /// One consuming take immediately before replying to the copy worker.
    /// Stop the lane if this fails or the attached control later ends.
    pub fn take_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<(PanelSheetBinding, Peer), PanelStop> {
        let Slot::Joined(joined) = self.spend_sheet_slot()? else {
            return Err(PanelStop::Custody(Errno::ESTALE));
        };
        let (binding, peer) = *joined;
        self.check_panel_sheet(epochs, &binding)?;
        peer.checked_socket().map_err(|_| PanelStop::PeerClosed)?;
        Ok((binding, peer))
    }
}
