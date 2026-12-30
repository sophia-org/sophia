//! A window's pull mailbox. Contract: `docs/sophia-pixel-pull-v1.md`.
//! AuthenticatedFiles checks the login on wire operations.
//! The owner checks live side-channel authority, Configure and record contents.
//! As for events, wake the connection after queueing a reply.
use super::{Client, EBUSY, PixelGrant, Window, WindowExport, pixel_channel::ChannelState};
use sophia_9p::{ConnectionId, Errno, ReadOutcome};
use sophia_protocol::{
    ContentReason, ShellContentRecord,
    application_files::WindowName,
    shell_files::{ShellFileKind, decode_shell_file_resource_status},
};
use std::collections::VecDeque;

pub(super) const NAME: &[u8] = b"pixel-pull-v1";
const LIMIT: usize = 4;

fn framed(bytes: &[u8], magic: &[u8; 4], length: usize) -> bool {
    bytes.len() == length && &bytes[..4] == magic && bytes[4..8] == (length as u32).to_le_bytes()
}

enum Phase {
    Idle,
    Offered([u8; 128]),
    Taken,
    Requested,
    Cancelled,
    Status,
}

pub(super) struct Pull {
    pub(super) open: bool,
    phase: Phase,
    replies: VecDeque<Vec<u8>>,
}

impl Pull {
    pub(super) fn offer(&mut self, data: &[u8]) -> Result<(), Errno> {
        if !matches!(self.phase, Phase::Idle) || !self.replies.is_empty() {
            return Err(Errno::EAGAIN);
        }
        if !framed(data, b"SP1O", 128) {
            return Err(Errno::EINVAL);
        }
        self.phase = Phase::Offered(data.try_into().expect("checked length"));
        Ok(())
    }

    pub(super) fn read(&mut self, count: u32) -> Result<ReadOutcome, Errno> {
        let Some(next) = self.replies.front() else {
            return Ok(ReadOutcome::Pending);
        };
        if (count as usize) < next.len() {
            return Err(Errno::EINVAL);
        }
        Ok(ReadOutcome::Ready(
            self.replies.pop_front().expect("checked front"),
        ))
    }

    fn push(&mut self, record: &[u8], next: Phase) -> Result<(), Errno> {
        if self.replies.len() >= LIMIT {
            return Err(Errno::EAGAIN);
        }
        self.replies.push_back(record.to_vec());
        self.phase = next;
        Ok(())
    }
}

impl Client {
    pub(super) fn has_pull(&self, name: WindowName) -> bool {
        self.windows.get(&name).is_some_and(|w| w.pull.is_some())
    }

    pub(super) fn pull(&mut self, name: WindowName) -> Result<&mut Pull, Errno> {
        self.windows
            .get_mut(&name)
            .and_then(|w| w.pull.as_deref_mut())
            .ok_or(Errno::ESTALE)
    }

    fn check_pull(&self, grant: PixelGrant) -> Result<(), Errno> {
        if self.channel.as_ref().is_some_and(|c| {
            c.state == ChannelState::Open && !c.grant.uses_ring() && c.grant == grant
        }) {
            Ok(())
        } else {
            Err(Errno::ESTALE)
        }
    }
}

impl WindowExport {
    fn pull_window(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
    ) -> Result<&mut Window, Errno> {
        let client = self.clients.get_mut(&id).ok_or(Errno::ESTALE)?;
        client.check_pull(grant)?;
        client.windows.get_mut(&name).ok_or(Errno::ESTALE)
    }

    /// Publish discovery once, after the first Configure was acknowledged. Later
    /// events may have been read since: the first size stays live until a frame
    /// is accepted.
    pub fn enable_pull(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
        discovery: [u8; 88],
    ) -> Result<(), Errno> {
        let window = self.pull_window(id, name, grant)?;
        if window.pull.is_some() {
            return Err(EBUSY);
        }
        if !window.queue.first_configure_acknowledged() || window.queue.configures.live(1).is_none()
        {
            return Err(Errno::ESTALE);
        }
        if !framed(&discovery, b"SP1D", 88) {
            return Err(Errno::EINVAL);
        }
        window.pull = Some(Box::new(Pull {
            open: false,
            phase: Phase::Idle,
            replies: VecDeque::from([discovery.to_vec()]),
        }));
        Ok(())
    }

    fn pull(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
    ) -> Result<&mut Pull, Errno> {
        self.pull_window(id, name, grant)?
            .pull
            .as_deref_mut()
            .ok_or(Errno::ESTALE)
    }

    /// Taking the offer does not authorize another write.
    pub fn take_pull_offer(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
    ) -> Result<Option<[u8; 128]>, Errno> {
        let pull = self.pull(id, name, grant)?;
        let Phase::Offered(bytes) = pull.phase else {
            return Ok(None);
        };
        pull.phase = Phase::Taken;
        Ok(Some(bytes))
    }

    /// Only framing and order live here. Session owns the codecs.
    pub fn queue_pull(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
        record: &[u8],
    ) -> Result<(), Errno> {
        let pull = self.pull(id, name, grant)?;
        match pull.phase {
            Phase::Taken if framed(record, b"SP1Q", 96) => pull.push(record, Phase::Requested),
            Phase::Taken
                if decode_shell_file_resource_status(record).is_ok_and(|r| {
                    matches!(r.record, ShellContentRecord::ResourceStatus(status)
                    if status.status == 4 && status.reason == ContentReason::Cancelled as u16
                    && status.admitted_bytes == 0 && status.next_ordinal == 0)
                }) =>
            {
                pull.push(record, Phase::Cancelled)
            }
            Phase::Requested
                if record.len() == 88
                    && record[..4] == 88u32.to_le_bytes()
                    && record[4..6] == 1u16.to_le_bytes()
                    && record[6..8] == (ShellFileKind::ResourceStatus as u16).to_le_bytes() =>
            {
                pull.push(record, Phase::Status)
            }
            _ => Err(Errno::EINVAL),
        }
    }

    /// A new offer is possible only once the peer reads this release.
    pub fn release_pull(
        &mut self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
        release: [u8; 96],
    ) -> Result<(), Errno> {
        let pull = self.pull(id, name, grant)?;
        let terminal = match pull.phase {
            Phase::Cancelled => release[88..] == (ContentReason::Cancelled as u64).to_le_bytes(),
            Phase::Status => true,
            _ => false,
        };
        if !terminal || !framed(&release, b"SP1R", 96) {
            return Err(Errno::EINVAL);
        }
        pull.push(&release, Phase::Idle)
    }

    /// All records have been taken by 9P reads. This is not a client ACK.
    pub fn pull_drained(
        &self,
        id: ConnectionId,
        name: WindowName,
        grant: PixelGrant,
    ) -> Result<bool, Errno> {
        let client = self.clients.get(&id).ok_or(Errno::ESTALE)?;
        client.check_pull(grant)?;
        let pull = client
            .windows
            .get(&name)
            .and_then(|w| w.pull.as_ref())
            .ok_or(Errno::ESTALE)?;
        Ok(pull.replies.is_empty())
    }
}
