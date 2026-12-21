//! Private startup handoff. Each signer creates its own pair and keeps
//! its end. Neither end is an operator grant or reaches a client.
use super::*;
use rustix::net::{AddressFamily, SendFlags, SocketType, send, sockopt};
use sophia_factotum::operator::MAX_PROOF_BYTES;

pub(crate) struct AssistantLink {
    agent: NonZeroU64,
    key: [u8; 32],
    channel: UnixStream,
    peer: OwnedFd,
}

fn insert(
    links: &mut Vec<AssistantLink>,
    agent: NonZeroU64,
    key: [u8; 32],
    channel: UnixStream,
) -> io::Result<()> {
    if links.len() == MAX_ENROLLED
        || key == [0; 32]
        || sockopt::socket_domain(&channel)? != AddressFamily::UNIX
        || sockopt::socket_type(&channel)? != SocketType::STREAM
        || !channel.peer_addr()?.is_unnamed()
        || !channel.local_addr()?.is_unnamed()
        || !owner::quiet(&channel)
    {
        return Err(denied());
    }
    let id = rustix::fs::fstat(&channel)?.st_ino;
    for l in links.iter() {
        if l.agent == agent || l.key == key || rustix::fs::fstat(&l.channel)?.st_ino == id {
            return Err(denied());
        }
    }
    let peer = sophia_linux_peer::socket_peer_pidfd(channel.as_fd())?;
    OperatorCommands::check_peer(&peer)?;
    links.push(AssistantLink {
        agent,
        key,
        channel,
        peer,
    });
    Ok(())
}

impl CheckpointCustodian {
    /// The launcher checks the public key against independent provisioning.
    /// Supply one dedicated signer-created endpoint for this registration.
    pub fn attach_assistant(
        &mut self,
        agent: NonZeroU64,
        key: [u8; 32],
        channel: UnixStream,
    ) -> io::Result<()> {
        if self.scope.desktop != Desktop::Personal {
            return Err(denied());
        }
        insert(&mut self.signers, agent, key, channel)
    }
}

impl AssistantLink {
    pub(super) fn send_to(self, parent: &UnixStream) -> io::Result<()> {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, sendmsg};
        let channel = self.channel;
        let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut storage);
        let fds = [channel.as_fd()];
        if !control.push(SendAncillaryMessage::ScmRights(&fds))
            || sendmsg(
                parent,
                &[
                    IoSlice::new(&self.agent.get().to_le_bytes()),
                    IoSlice::new(&self.key),
                ],
                &mut control,
                SendFlags::NOSIGNAL | SendFlags::DONTWAIT,
            )? != 40
        {
            return Err(denied());
        }
        Ok(())
    }
}

pub(super) fn receive(channel: &UnixStream, count: usize) -> io::Result<Vec<AssistantLink>> {
    let mut links = Vec::with_capacity(count);
    for _ in 0..count {
        let mut data = [0; 40];
        let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut data)?;
        if rights.bytes != data.len() || rights.count != 1 {
            return Err(denied());
        }
        let agent = NonZeroU64::new(u64::from_le_bytes(
            data[..8].try_into().map_err(|_| denied())?,
        ))
        .ok_or_else(denied)?;
        let wire = UnixStream::from(rights.descriptors[0].take().ok_or_else(denied)?);
        insert(
            &mut links,
            agent,
            data[8..].try_into().map_err(|_| denied())?,
            wire,
        )?;
    }
    Ok(links)
}

impl SessionHandoff {
    pub fn assistant_key(&self, agent: NonZeroU64) -> Option<[u8; 32]> {
        self.signers
            .iter()
            .find(|s| s.agent == agent)
            .map(|s| s.key)
    }
}

// Only one exchange exists per seat. Taking its link out of the idle set
// makes cancellation terminal even in the middle of a record.
pub(crate) struct Exchange {
    pub(in crate::operator::admission) signer: AssistantLink,
    agent: UnixStream,
    request: [u8; 104],
    buffer: [u8; MAX_PROOF_BYTES],
    used: usize,
    stage: Stage,
}

enum Stage {
    Ready,
    Digest,
    Length,
    Armor(usize),
}

fn send_once(channel: &UnixStream, bytes: &[u8]) -> io::Result<()> {
    if !owner::quiet(channel)
        || send(channel, bytes, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != bytes.len()
    {
        return Err(denied());
    }
    Ok(())
}

impl Exchange {
    // One decision for the exact enrollment the signer just proved.
    pub(in crate::operator::admission) fn settle(
        &self,
        attempt: u64,
        accepted: bool,
    ) -> io::Result<()> {
        OperatorCommands::check_peer(&self.signer.peer)?;
        let mut bytes = [0; 9];
        bytes[..8].copy_from_slice(&attempt.to_le_bytes());
        bytes[8] = u8::from(accepted);
        send_once(&self.signer.channel, &bytes)
    }

    pub(in crate::operator::admission) fn cancel(&self) {
        // A late digest must not remain in the host's copy of the rendezvous.
        let _ = self.agent.shutdown(std::net::Shutdown::Both);
        let _ = self.signer.channel.shutdown(std::net::Shutdown::Both);
    }

    pub(in crate::operator::admission) fn new(
        signers: &mut Vec<AssistantLink>,
        wire: &UnixStream,
        s: &Statement,
    ) -> io::Result<Box<Self>> {
        if s.policy.profile != OperatorProfile::Assistant
            || !s.valid_personal_request()
            || !matches!(s.channel, Channel::Launch { .. })
            || sockopt::socket_domain(wire)? != AddressFamily::UNIX
            || sockopt::socket_type(wire)? != SocketType::STREAM
            || !owner::quiet(wire)
        {
            return Err(denied());
        }
        let index = signers
            .iter()
            .position(|l| {
                s.policy.principal == Principal::ConfinedAgent(l.agent) && s.policy.key == l.key
            })
            .ok_or_else(denied)?;
        OperatorCommands::check_peer(&signers[index].peer)?;
        Ok(Box::new(Self {
            agent: wire.try_clone()?,
            signer: signers.swap_remove(index),
            request: [0; 104],
            buffer: [0; MAX_PROOF_BYTES],
            used: 0,
            stage: Stage::Ready,
        }))
    }

    pub(in crate::operator::admission) fn start(
        &mut self,
        s: &Statement,
        binding: [u8; 32],
        nonce: [u8; 32],
    ) -> io::Result<()> {
        let Channel::Launch { launch, .. } = s.channel else {
            return Err(denied());
        };
        let mut bytes = Vec::with_capacity(80);
        bytes.extend(s.seat);
        for n in [
            s.session,
            launch,
            s.attempt,
            s.lock_epoch,
            s.policy.commands.generation,
            s.policy.inspection.map_or(0, NonZeroU64::get),
        ] {
            bytes.extend(n.to_le_bytes());
        }
        send_once(&self.agent, &bytes)?;
        // Only the middle five counters are common to both recipients.
        self.request[..40].copy_from_slice(&bytes[40..]);
        self.request[40..72].copy_from_slice(&binding);
        self.request[72..].copy_from_slice(&nonce);
        self.stage = Stage::Digest;
        Ok(())
    }

    // At most one nonblocking receive and one send per owner turn.
    pub(in crate::operator::admission) fn poll(&mut self) -> io::Result<Option<Proof>> {
        OperatorCommands::check_peer(&self.signer.peer)?;
        let (source, size) = match self.stage {
            Stage::Ready => return Err(denied()),
            Stage::Digest => (&self.agent, 32),
            Stage::Length => (&self.signer.channel, 4),
            Stage::Armor(size) => (&self.signer.channel, size),
        };
        match sophia_linux_peer::recv_plain(
            source.as_fd(),
            &mut self.buffer[self.used..size],
            false,
        ) {
            Ok(0) => return Err(denied()),
            Ok(n) => self.used += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }
        if self.used != size {
            return Ok(None);
        }
        self.used = 0;
        match self.stage {
            Stage::Ready => return Err(denied()),
            Stage::Digest => {
                if self.buffer[..32] != self.request[40..72] || !owner::quiet(&self.agent) {
                    return Err(denied());
                }
                send_once(&self.signer.channel, &self.request)?;
                self.stage = Stage::Length;
            }
            Stage::Length => {
                let len =
                    u32::from_le_bytes(self.buffer[..4].try_into().map_err(|_| denied())?) as usize;
                if !(1..=MAX_PROOF_BYTES).contains(&len) {
                    return Err(denied());
                }
                self.stage = Stage::Armor(len);
            }
            Stage::Armor(len) => {
                OperatorCommands::check_peer(&self.signer.peer)?;
                if !owner::quiet(&self.signer.channel) || !owner::quiet(&self.agent) {
                    return Err(denied());
                }
                return Proof::new(&self.buffer[..len]).map(Some).ok_or_else(denied);
            }
        }
        Ok(None)
    }
}
