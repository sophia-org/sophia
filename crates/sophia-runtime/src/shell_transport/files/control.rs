//! Ordered 9P carrier upgrade for an authenticated rev10 panel.
use super::{ShellFileWire, ShellTransportError, io_error};
use crate::{image_channel::ImageDatagram, owned_ring_protocol::Identity};
use sophia_ring_transport::{Local, Notification, RingStream, packet::Direction};
use std::{
    fs::File,
    io,
    os::fd::BorrowedFd,
    time::{Duration, Instant},
};

enum Phase {
    Budget,
    Declined,
    Admitted,
    Offer,
    Reply(RingStream, File),
    Prepared(RingStream),
    Draining(RingStream),
    Confirm,
}
pub(super) struct Upgrade {
    pub(super) open: u64,
    identity: Identity,
    deadline: Instant,
    phase: Phase,
}
impl Upgrade {
    pub(super) fn new(identity: Identity, open: u64) -> Self {
        Self {
            open,
            identity,
            deadline: Instant::now() + Duration::from_secs(2),
            phase: Phase::Budget,
        }
    }
    pub(super) fn prepare(&mut self) -> Result<sophia_9p::ReadOutcome, sophia_9p::Errno> {
        match self.phase {
            Phase::Budget => Ok(sophia_9p::ReadOutcome::Pending),
            Phase::Declined => Err(sophia_9p::Errno::EAGAIN),
            Phase::Admitted => {
                self.phase = Phase::Offer;
                Ok(sophia_9p::ReadOutcome::Ready(vec![b'P']))
            }
            _ => Err(sophia_9p::Errno::EACCES),
        }
    }
    pub(super) fn wait(&self, now: Instant) -> Duration {
        self.deadline.saturating_duration_since(now)
    }
    pub(super) fn ready(&self, identity: Identity) -> bool {
        self.identity == identity && matches!(self.phase, Phase::Prepared(_))
    }
    pub(super) fn commit(&mut self) {
        if let Phase::Prepared(ring) = std::mem::replace(&mut self.phase, Phase::Confirm) {
            self.phase = Phase::Draining(ring);
        }
    }
    pub(super) fn committing(&self) -> bool {
        matches!(self.phase, Phase::Draining(_))
    }
    fn words(&self) -> [u64; 5] {
        let i = self.identity;
        [
            i.grant.connection_epoch,
            i.grant.content_grant_epoch,
            i.channel,
            i.ring,
            i.generation,
        ]
    }
    pub(super) fn confirming(&self) -> bool {
        matches!(self.phase, Phase::Confirm)
    }
}
impl ShellFileWire {
    pub(in crate::shell_transport) fn begin_paired_read(&mut self) {
        if self.export().ring_installed {
            self.export_mut().paired_read = Some(Default::default());
        }
    }

    pub(in crate::shell_transport) fn end_paired_read(
        &mut self,
        input: Result<(), ShellTransportError>,
        epochs: &crate::ContentEpochRegistry,
        grant: sophia_protocol::ContentGrant,
    ) -> Result<(), ShellTransportError> {
        let read = self.export_mut().paired_read.take();
        input?;
        let Some(read) = read.filter(|r| r.waiting) else {
            return Ok(());
        };
        if read.retire {
            let ready = self.export().peek_content(|_| true).is_some_and(|(tx, record)| {
                matches!(record, sophia_protocol::ShellContentRecord::ResourceRetire(request)
                    if epochs.resources(grant).is_some_and(|store| store.can_release_on_retire(tx, request)))
            });
            if !ready {
                return self.service(true, false);
            }
        }
        // A withheld grant or interrupted role visit must leave the reader runnable.
        self.server.wake().wake();
        Ok(())
    }

    pub(in crate::shell_transport) fn reserve_control_memory(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some(u) = &self.export().upgrade else {
            if !self.export().ring_installed {
                self.control_charge = None;
            }
            return Ok(());
        };
        if !matches!(u.phase, Phase::Budget) {
            return Ok(());
        }
        // Both extents remain charged through confirmation and all mapped traffic.
        self.control_charge = match epochs.reserve_source_bytes(
            u.identity.grant,
            2 * sophia_ring_transport::MAPPING_BYTES as u64,
        ) {
            Ok(charge) => Some(charge),
            Err(crate::ContentStoreError::Budget) => None,
            Err(_) => return Err(ShellTransportError::NotConnected),
        };
        self.export_mut().upgrade.as_mut().unwrap().phase = if self.control_charge.is_some() {
            Phase::Admitted
        } else {
            Phase::Declined
        };
        self.image_publication_pending();
        Ok(())
    }
    pub(super) fn wants_mapping_send(&self) -> bool {
        self.export()
            .upgrade
            .as_ref()
            .is_some_and(|u| matches!(u.phase, Phase::Reply(..)))
    }
    pub(super) fn receive_mapping_offer(&mut self, mut packet: ImageDatagram) -> io::Result<()> {
        let u = self
            .export()
            .upgrade
            .as_ref()
            .ok_or(io::ErrorKind::InvalidData)?;
        if !matches!(u.phase, Phase::Offer)
            || self.export().owned_current_identity() != Some(u.identity)
            || packet.bytes() != Direction::Offer.packet(u.words())?
            || packet.descriptor_count() != 1
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let fd = File::from(
            packet
                .take_descriptor(0)
                .ok_or(io::ErrorKind::InvalidData)?,
        );
        let (local, file) = Local::create()?;
        let endpoint = local.connect(&fd)?;
        let bell = self.server.barrier_socket(self.connection)?.try_clone()?;
        self.export_mut().upgrade.as_mut().unwrap().phase = Phase::Reply(
            RingStream::new(endpoint, bell, Notification::WaitingPeer)?,
            file,
        );
        Ok(())
    }
    pub(super) fn send_mapping_reply(&mut self, socket: BorrowedFd<'_>) -> io::Result<()> {
        let Some(u) = self.export_mut().upgrade.as_mut() else {
            return Ok(());
        };
        if let Phase::Reply(_, file) = &u.phase {
            match Direction::Ready.send(socket, u.words(), file) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    return Ok(());
                }
                r => r?,
            }
            if let Phase::Reply(ring, _) = std::mem::replace(&mut u.phase, Phase::Confirm) {
                u.phase = Phase::Prepared(ring);
            }
        }
        Ok(())
    }
    pub(super) fn service_upgrade(&mut self) -> Result<(), ShellTransportError> {
        let Some(u) = self.export().upgrade.as_ref() else {
            return Ok(());
        };
        let id = u.identity;
        let draining = u.committing();
        let now = Instant::now();
        if u.wait(now).is_zero()
            || self.export().owned_current_identity() != Some(id)
            || self
                .server
                .export_mut()
                .check_side_channel(self.connection, now)
                .is_err()
        {
            return Err(ShellTransportError::NotConnected);
        }
        if draining {
            self.server.flush().map_err(io_error)?;
            if !self
                .server
                .barrier_output_drained(self.connection)
                .map_err(io_error)?
            {
                return Ok(());
            }
            let phase = &mut self.export_mut().upgrade.as_mut().unwrap().phase;
            if let Phase::Draining(ring) = std::mem::replace(phase, Phase::Confirm) {
                self.server
                    .install_ring_after_barrier(self.connection, ring)
                    .map_err(io_error)?;
                self.readiness = None;
            }
        }
        Ok(())
    }
}
