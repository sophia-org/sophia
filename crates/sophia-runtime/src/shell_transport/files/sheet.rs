//! Continuity of an admitted panel only. This does not authorize a GPU handoff.
use super::{ContentStoreProfile, PanelStop, export::Node};
use crate::{
    ContentAllocationSnapshot, ContentEpochRegistry, PolicyPeerIdentity, ShellComponentTransport,
};
use sophia_9p::{Access, ConnectionId, Epoch, Errno, Export, Operation};
use sophia_protocol::{ClientAdmissionContext, ContentGrant, ContentOutputFactsEntry};
use std::os::fd::AsFd;
use std::time::Instant;

/// One attached panel and its exact placement. Recheck before each use.
pub struct PanelSheetBinding {
    peer: PolicyPeerIdentity,
    connection: ConnectionId,
    control: (u64, u64),
    admission: ClientAdmissionContext,
    grant: ContentGrant,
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
    pub fn bind_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<PanelSheetBinding, PanelStop> {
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
        let store = epochs.allocations(grant).ok_or(denied)?;
        let [output] = store.outputs() else {
            return Err(PanelStop::OutputChange);
        };
        let [snapshot] = store
            .snapshots()
            .try_into()
            .map_err(|_| PanelStop::AllocationLost)?;
        if snapshot.output != output.output
            || snapshot.role != 1
            || snapshot.edge != 1
            || snapshot.native_opening.is_some()
        {
            return Err(PanelStop::AllocationLost);
        }
        Ok(PanelSheetBinding {
            peer,
            connection,
            control: (stat.st_dev, stat.st_ino),
            admission,
            grant,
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
        if current.peer != binding.peer
            || current.connection != binding.connection
            || current.control != binding.control
            || current.admission != binding.admission
            || current.grant != binding.grant
        {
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
}
