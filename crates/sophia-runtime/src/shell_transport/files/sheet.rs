//! One listener on the protected role. Accept only the first queued peer,
//! before an allocation reply. Recheck authority on both sides of that reply.
//! The worker still owns the layout, deadline and debit before any send.
pub use super::export::sheet_offers::{SheetOffer, SheetOutcome};
use super::{ContentStoreProfile, PanelStop, export::Node};
use crate::{
    ContentAllocationSnapshot, ContentEpochRegistry, PolicyPeerIdentity, ShellComponentTransport,
};
use sophia_9p::{Access, ConnectionId, Epoch, Errno, Export, Operation};
use sophia_linux_peer::panel_sheet::{Listener, Peer};
use sophia_protocol::{ClientAdmissionContext, ContentGrant, ContentOutputFactsEntry};
use std::os::fd::AsFd;
use std::time::Instant;

/// Supplied by the renderer for a single LINEAR XR24 plane at offset zero.
/// Device identity comes from the newly opened render node, never from the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelSheetLayout {
    pub render_major: u32,
    pub render_minor: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bytes: u64,
}

impl PanelSheetLayout {
    fn valid(self) -> bool {
        self.render_major != 0
            && self.width > 0
            && self.height > 0
            && self.pitch.is_multiple_of(4)
            && self.width <= self.pitch / 4
            && u64::from(self.pitch) * u64::from(self.height) <= self.bytes
            && self.bytes <= 4 << 20
    }

    fn encode(self, bound: &PanelSheetBinding) -> Result<[u8; 128], PanelStop> {
        let p = &bound.snapshot;
        if p.pixel.width != self.width
            || p.pixel.height != self.height
            || p.scale_generation != bound.output.scale_generation
        {
            return Err(PanelStop::AllocationLost);
        }
        let grant = bound.owner.grant;
        let mut b = [0; 128];
        b[..4].copy_from_slice(b"SS1D");
        b[4..8].copy_from_slice(&128u32.to_le_bytes());
        let fields = [
            grant.connection_epoch,
            grant.content_grant_epoch,
            bound.topology,
            p.output.id,
            p.output.generation,
            p.allocation.id,
            p.allocation.generation,
            p.scale_generation,
            self.width.into(),
            self.height.into(),
            self.render_major.into(),
            self.render_minor.into(),
            self.pitch.into(),
            self.bytes,
            u32::from_le_bytes(*b"XR24").into(),
        ];
        for (dst, value) in b[8..].as_chunks_mut::<8>().0.iter_mut().zip(fields) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        Ok(b)
    }
}

pub(super) enum Slot {
    Idle,
    Listening(Box<(Control, Listener)>, Option<PanelSheetLayout>),
    Joined(Box<(PanelSheetBinding, PanelSheetLayout, Peer)>),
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
    wake: Option<sophia_wake::Notifier>,
}

impl PanelSheetBinding {
    pub fn notify_on_retirement(&mut self, wake: sophia_wake::Notifier) {
        self.wake = Some(wake);
    }
    pub(in crate::shell_transport) fn reader_wake(&self) -> Option<sophia_wake::Notifier> {
        self.wake.clone()
    }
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
            wake: None,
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
            Slot::Listening(Box::new((owner, listener)), None);
        Ok(())
    }

    /// Install the worker's actual geometry once, before granting the request.
    /// Do not publish an allocation on a refused or expired opening.
    pub fn stage_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
        layout: PanelSheetLayout,
    ) -> Result<(), PanelStop> {
        let Slot::Listening(pending, None) = self.spend_sheet_slot()? else {
            return Err(PanelStop::Custody(Errno::ESTALE));
        };
        if pending.0 != self.sheet_control(epochs)?
            || !layout.valid()
            || self
                .content_limits
                .as_ref()
                .is_none_or(|l| layout.bytes > l.max_resource_bytes)
        {
            return Err(PanelStop::AllocationLost);
        }
        self.wire.as_mut().ok_or(PanelStop::PeerClosed)?.sheet =
            Slot::Listening(pending, Some(layout));
        Ok(())
    }

    fn spend_sheet_slot(&mut self) -> Result<Slot, PanelStop> {
        let slot = &mut self.wire.as_mut().ok_or(PanelStop::PeerClosed)?.sheet;
        Ok(std::mem::replace(slot, Slot::Spent))
    }

    fn join_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
    ) -> Result<(PanelSheetBinding, PanelSheetLayout, Peer), PanelStop> {
        let Slot::Listening(pending, Some(layout)) = self.spend_sheet_slot()? else {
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
        Ok((binding, layout, peer))
    }

    pub(in crate::shell_transport) fn grant_panel_sheet(
        &mut self,
        epochs: &mut ContentEpochRegistry,
    ) -> Result<(), super::ShellTransportError> {
        let joined = self
            .join_panel_sheet(epochs)
            .map_err(|_| super::ShellTransportError::WrongContentGrant)?;
        // No allocation may be observed without discovery. Undo disclosure
        // on a failed publication before the owner can service any file.
        let refused = super::ShellTransportError::WrongContentGrant;
        let record = joined.1.encode(&joined.0).map_err(|_| refused)?;
        self.wire
            .as_mut()
            .ok_or(super::ShellTransportError::WrongContentGrant)?
            .export_mut()
            .install_sheet(joined.0.owner.grant, record)
            .map_err(|_| super::ShellTransportError::WrongContentGrant)?;
        if let Err(error) = self.flush_content_allocation_events(epochs) {
            if let Some(wire) = self.wire.as_mut() {
                wire.export_mut().end_sheet();
            }
            return Err(error);
        }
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
    ) -> Result<(PanelSheetBinding, PanelSheetLayout, Peer), PanelStop> {
        let Slot::Joined(joined) = self.spend_sheet_slot()? else {
            return Err(PanelStop::Custody(Errno::ESTALE));
        };
        let (binding, layout, peer) = *joined;
        if !self
            .wire
            .as_ref()
            .is_some_and(|wire| wire.export().has_sheet())
        {
            return Err(PanelStop::AllocationLost);
        }
        self.check_panel_sheet(epochs, &binding)?;
        peer.checked_socket().map_err(|_| PanelStop::PeerClosed)?;
        Ok((binding, layout, peer))
    }
}

/// Keep the live role and Session's one registry paired for the entire turn.
/// No peer or allocation supplied by another connection can be substituted.
impl crate::ShellTransportConnection<'_> {
    /// A live armed role is required before Session spends a renderer attempt.
    /// Recheck the same owner again when staging the actual allocation.
    pub fn check_sheet_opening(&mut self) -> Result<(), PanelStop> {
        let live = self.state.sheet_control(self.content_epochs)?;
        match &self.state.wire.as_ref().ok_or(PanelStop::PeerClosed)?.sheet {
            Slot::Listening(pending, None) if pending.0 == live => Ok(()),
            _ => Err(PanelStop::Custody(Errno::ESTALE)),
        }
    }

    pub fn stage_panel_sheet(&mut self, layout: PanelSheetLayout) -> Result<(), PanelStop> {
        self.state.stage_panel_sheet(self.content_epochs, layout)
    }

    pub fn take_panel_sheet(
        &mut self,
    ) -> Result<(PanelSheetBinding, PanelSheetLayout, Peer), PanelStop> {
        self.state.take_panel_sheet(self.content_epochs)
    }

    /// Match the immutable discovery actually served on this live role.
    /// A query about the original drawing turn cannot match after an offer.
    pub fn initial_sheet_matches(
        &mut self,
        binding: &PanelSheetBinding,
        record: &[u8; 128],
    ) -> Result<bool, PanelStop> {
        self.check_panel_sheet(binding)?;
        let wire = self.state.wire.as_ref().ok_or(PanelStop::PeerClosed)?;
        Ok(wire.export().initial_sheet_matches(record))
    }

    pub fn check_panel_sheet(&mut self, binding: &PanelSheetBinding) -> Result<(), PanelStop> {
        self.state.check_panel_sheet(self.content_epochs, binding)
    }

    pub fn request_panel_redraw(&mut self, binding: &PanelSheetBinding) -> Result<bool, PanelStop> {
        self.state
            .request_panel_redraw(self.content_epochs, binding)
    }

    pub fn poll_panel_sheet(
        &mut self,
        binding: &PanelSheetBinding,
    ) -> Result<Option<SheetOffer>, PanelStop> {
        self.state.poll_panel_sheet(self.content_epochs, binding)
    }

    pub fn release_panel_sheet(
        &mut self,
        binding: &PanelSheetBinding,
        offer: SheetOffer,
        outcome: SheetOutcome,
    ) -> Result<Option<crate::SheetKey>, PanelStop> {
        self.state
            .release_panel_sheet(self.content_epochs, binding, offer, outcome)
    }
}
