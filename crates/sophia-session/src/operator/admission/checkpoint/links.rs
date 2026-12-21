//! Private startup handoff. Each signer creates its own pair and keeps
//! its end. Neither end is an operator grant or reaches a client.
use super::*;
use rustix::net::{AddressFamily, SendFlags, SocketType, send, sockopt};
use sophia_factotum::operator::MAX_PROOF_BYTES;

pub(super) fn read_record(
    channel: &mut UnixStream,
    mut dst: &mut [u8],
    deadline: Instant,
) -> io::Result<()> {
    while !dst.is_empty() {
        let n = presenter::read_before(channel, dst, deadline)?;
        dst = &mut dst[n..];
    }
    Ok(())
}

pub struct AssistantLink {
    agent: NonZeroU64,
    key: [u8; 32],
    channel: Option<UnixStream>,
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
        if l.agent == agent
            || l.key == key
            || rustix::fs::fstat(l.channel.as_ref().ok_or_else(denied)?)?.st_ino == id
        {
            return Err(denied());
        }
    }
    let peer = sophia_linux_peer::socket_peer_pidfd(channel.as_fd())?;
    OperatorCommands::check_peer(&peer)?;
    links.push(AssistantLink {
        agent,
        key,
        channel: Some(channel),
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
        let channel = self.channel.ok_or_else(denied)?;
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

    pub fn public_key(&self) -> [u8; 32] {
        self.key
    }

    /// Worker only. A failed exchange permanently closes this endpoint.
    /// Session still has to submit the returned proof to Factotum.
    pub fn request(
        &mut self,
        ch: &Challenge,
        requested: [u8; 32],
        deadline: Instant,
    ) -> io::Result<Proof> {
        let mut channel = self.channel.take().ok_or_else(denied)?;
        let s = &ch.statement;
        let ttl = remaining(s.policy.expires_unix)?.min(Duration::from_millis(CHALLENGE_MSEC));
        let deadline = deadline.min(Instant::now() + ttl);
        let Channel::Launch { launch, .. } = s.channel else {
            return Err(denied());
        };
        if s.policy.principal != Principal::ConfinedAgent(self.agent)
            || s.policy.profile != OperatorProfile::Assistant
            || s.policy.key != self.key
            || !s.valid_personal_request()
            || s.binding()? != requested
            || !owner::quiet(&channel)
            || Instant::now() >= deadline
        {
            return Err(denied());
        }
        OperatorCommands::check_peer(&self.peer)?;
        let mut bytes = Vec::with_capacity(104);
        for n in [
            launch,
            s.attempt,
            s.lock_epoch,
            s.policy.commands.generation,
            s.policy.inspection.map_or(0, NonZeroU64::get),
        ] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(requested);
        bytes.extend(ch.nonce);
        if send(&channel, &bytes, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != bytes.len() {
            return Err(denied());
        }
        let mut len = [0; 4];
        read_record(&mut channel, &mut len, deadline)?;
        let mut armor = [0; MAX_PROOF_BYTES];
        let input = armor
            .get_mut(..u32::from_le_bytes(len) as usize)
            .ok_or_else(denied)?;
        read_record(&mut channel, input, deadline)?;
        let proof = Proof::new(input).ok_or_else(denied)?;
        OperatorCommands::check_peer(&self.peer)?;
        if Instant::now() >= deadline || !owner::quiet(&channel) {
            return Err(denied());
        }
        self.channel = Some(channel);
        Ok(proof)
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
    pub fn take_assistant(&mut self, agent: NonZeroU64) -> Option<AssistantLink> {
        let i = self.signers.iter().position(|s| s.agent == agent)?;
        Some(self.signers.swap_remove(i))
    }
}
