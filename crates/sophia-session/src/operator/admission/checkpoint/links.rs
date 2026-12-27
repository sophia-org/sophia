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

pub(super) fn pin_peer(channel: &UnixStream) -> io::Result<OwnedFd> {
    if sockopt::socket_domain(channel)? != AddressFamily::UNIX
        || sockopt::socket_type(channel)? != SocketType::STREAM
        || !channel.peer_addr()?.is_unnamed()
        || !channel.local_addr()?.is_unnamed()
        || !owner::quiet(channel)
    {
        return Err(denied());
    }
    let peer = sophia_linux_peer::socket_peer_pidfd(channel.as_fd())?;
    OperatorCommands::check_peer(&peer)?;
    Ok(peer)
}

pub(super) fn insert(
    links: &mut Vec<AssistantLink>,
    agent: NonZeroU64,
    key: [u8; 32],
    channel: UnixStream,
) -> io::Result<()> {
    if links.len() == MAX_ENROLLED || key == [0; 32] {
        return Err(denied());
    }
    let peer = pin_peer(&channel)?;
    let id = rustix::fs::fstat(&channel)?.st_ino;
    for l in links.iter() {
        if l.agent == agent || l.key == key || rustix::fs::fstat(&l.channel)?.st_ino == id {
            return Err(denied());
        }
    }
    links.push(AssistantLink {
        agent,
        key,
        channel,
        peer,
    });
    Ok(())
}

impl AssistantLink {
    #[cfg(feature = "operator-trial")]
    pub(super) fn agent(&self) -> NonZeroU64 {
        self.agent
    }

    #[cfg(feature = "operator-trial")]
    pub(super) fn key(&self) -> [u8; 32] {
        self.key
    }

    #[cfg(feature = "operator-trial")]
    pub(super) fn into_wire(self) -> io::Result<UnixStream> {
        OperatorCommands::check_peer(&self.peer)?;
        Ok(self.channel)
    }

    pub(super) fn send_to(
        self,
        parent: &UnixStream,
        instructions: Option<OwnedFd>,
    ) -> io::Result<()> {
        send_link(parent, self.agent, self.key, self.channel, instructions)
    }
}

pub(super) fn send_link(
    parent: &impl AsFd,
    agent: NonZeroU64,
    key: [u8; 32],
    channel: UnixStream,
    instructions: Option<OwnedFd>,
) -> io::Result<()> {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, sendmsg};
    let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = SendAncillaryBuffer::new(&mut storage);
    let mut fds = vec![channel.as_fd()];
    fds.extend(instructions.as_ref().map(AsFd::as_fd));
    if !control.push(SendAncillaryMessage::ScmRights(&fds))
        || sendmsg(
            parent,
            &[IoSlice::new(&agent.get().to_le_bytes()), IoSlice::new(&key)],
            &mut control,
            SendFlags::NOSIGNAL | SendFlags::DONTWAIT,
        )? != 40
    {
        return Err(denied());
    }
    Ok(())
}

pub(super) fn receive(
    channel: &UnixStream,
    count: usize,
) -> io::Result<(Vec<AssistantLink>, Option<OwnedFd>)> {
    let mut links = Vec::with_capacity(count);
    let mut instructions = None;
    for _ in 0..count {
        let (agent, key, wire) = receive_link(channel, (count == 1).then_some(&mut instructions))?;
        insert(&mut links, agent, key, wire)?;
    }
    Ok((links, instructions))
}

impl SessionHandoff {
    pub fn assistant_key(&self, agent: NonZeroU64) -> Option<[u8; 32]> {
        self.signers
            .iter()
            .find(|s| s.agent == agent)
            .map(|s| s.key)
    }
}

pub(super) fn receive_link(
    channel: &impl AsFd,
    optional: Option<&mut Option<OwnedFd>>,
) -> io::Result<(NonZeroU64, [u8; 32], UnixStream)> {
    let mut data = [0; 40];
    let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut data)?;
    if rights.bytes != data.len() || !matches!(rights.count, 1 | 2) {
        return Err(denied());
    }
    if rights.count == 2 {
        let fd = rights.descriptors[1].take().ok_or_else(denied)?;
        control::check_pair(&fd)?;
        *optional.ok_or_else(denied)? = Some(fd);
    }
    let agent = NonZeroU64::new(u64::from_le_bytes(
        data[..8].try_into().map_err(|_| denied())?,
    ))
    .ok_or_else(denied)?;
    let wire = UnixStream::from(rights.descriptors[0].take().ok_or_else(denied)?);
    Ok((agent, data[8..].try_into().map_err(|_| denied())?, wire))
}

// Only one exchange exists per seat. Taking its link out of the idle set
// makes cancellation terminal even in the middle of a record.
pub(crate) struct Exchange {
    pub(in crate::operator::admission) signer: AssistantLink,
    pub(super) intent: Vec<u8>,
    agent: UnixStream,
    request: Vec<u8>,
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

pub(super) fn send_once(channel: &UnixStream, bytes: &[u8]) -> io::Result<()> {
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
        if !s.policy.offered_by_login()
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
            intent: Vec::new(),
            signer: signers.swap_remove(index),
            request: Vec::new(),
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
        // Before dispatch a cancellation must leave the requester at a record boundary.
        let mut bytes = std::mem::take(&mut self.intent);
        bytes.extend(s.seat);
        let counters = bytes.len() + 8;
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
        // Only the last five counters are common to both recipients.
        self.request = [&bytes[counters..], &binding, &nonce].concat();
        // Both know from their own copy of the policy whether a window follows.
        if let Some(window) = s.window {
            bytes.extend(window.encode());
            self.request.extend(window.encode());
        }
        send_once(&self.agent, &bytes)?;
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
