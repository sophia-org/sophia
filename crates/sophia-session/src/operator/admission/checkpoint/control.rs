//! The protected launcher chooses one signer operation at a time. This
//! inherited pair is never given to Session, the requester or a 9P client.
use super::*;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{self, AddressFamily, SendFlags, SocketType, sockopt},
};

const MAGIC: &[u8; 8] = b"SOPHSI01";

#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
pub(super) fn check_parent(channel: &OwnedFd) -> io::Result<()> {
    check_pair(channel)?;
    let parent = rustix::process::getppid().ok_or_else(denied)?;
    if sophia_linux_peer::socket_peer_uid(channel.as_fd(), parent.as_raw_pid() as u32)? != 0 {
        return Err(denied());
    }
    Ok(())
}

#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
pub(super) fn packet<const N: usize>(
    manager: &OwnedFd,
    peer: &OwnedFd,
    end: Instant,
    magic: &[u8; 8],
) -> io::Result<([OwnedFd; N], u8)> {
    wait(manager, Some(end), Some(peer))?;
    let mut header = [0; 9];
    let rights = sophia_linux_peer::receive_rights(manager.as_fd(), &mut header)?;
    if rights.bytes != header.len() || rights.count != N || &header[..8] != magic {
        return Err(denied());
    }
    let descriptors = rights.descriptors.into_iter().flatten().collect::<Vec<_>>();
    Ok((descriptors.try_into().map_err(|_| denied())?, header[8]))
}
// Only the Session instruction channel distinguishes the consent required.
pub(super) const STANDING_ONLY: u8 = 4;
// Leave time for Session to report a decision without extending review.
pub(super) const RESULT_WAIT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignerInstruction {
    Enroll,
    Admit { lease_ms: u64 },
    ReapproveCatalog,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignerOutcome {
    Idle,
    Declined,
    Enrolled,
    /// The signer sent a proof. It cannot report a grant.
    Signed,
}

enum Phase {
    Bound,
    Ready,
    Waiting(SignerInstruction),
}

// End pending instructions even if another copy of this endpoint survives.
struct LauncherChannel(OwnedFd);

impl Drop for LauncherChannel {
    fn drop(&mut self) {
        let _ = net::shutdown(&self.0, net::Shutdown::Both);
    }
}

/// Holds only the control endpoint, never a signing key or proof.
pub struct SignerControl {
    channel: Option<LauncherChannel>,
    session: Option<LauncherChannel>,
    button: bool,
    phase: Phase,
    enrolled: bool,
    sequence: u64,
}

pub(super) fn check_pair(fd: &OwnedFd) -> io::Result<()> {
    rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC)?;
    if sockopt::socket_type(fd)? != SocketType::SEQPACKET {
        return Err(denied());
    }
    for addr in [
        net::getsockname(fd)?,
        net::getpeername(fd)?.ok_or_else(denied)?,
    ] {
        // Linux returns only sa_family_t for an unnamed socket. Converting
        // to a pathname first appends a NUL and loses that distinction.
        if addr.address_family() != AddressFamily::UNIX
            || addr.addr_len() as usize != size_of::<u16>()
        {
            return Err(denied());
        }
    }
    Ok(())
}

pub(super) fn send(fd: &OwnedFd, bytes: &[u8]) -> io::Result<()> {
    if !owner::quiet(fd)
        || net::send(fd, bytes, SendFlags::DONTWAIT | SendFlags::NOSIGNAL)? != bytes.len()
    {
        return Err(denied());
    }
    Ok(())
}

pub(super) fn wait(
    fd: &impl AsFd,
    end: Option<Instant>,
    guard: Option<&OwnedFd>,
) -> io::Result<()> {
    let mut fds = [
        PollFd::new(fd, PollFlags::IN),
        PollFd::from_borrowed_fd(guard.map_or(fd.as_fd(), AsFd::as_fd), PollFlags::IN),
    ];
    let count = 1 + usize::from(guard.is_some());
    loop {
        let timeout = end
            .map(|d| Timespec::try_from(d.saturating_duration_since(Instant::now())))
            .transpose()
            .map_err(|_| denied())?;
        match poll(&mut fds[..count], timeout.as_ref()) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
            Ok(_) if !fds[1].revents().is_empty() => return Err(denied()),
            Ok(_) if end.is_some_and(|d| Instant::now() >= d) => {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Ok(_) => return Ok(()),
        }
    }
}

fn receive<const N: usize>(fd: &OwnedFd, end: Instant) -> io::Result<[u8; N]> {
    wait(fd, Some(end), None)?;
    let mut bytes = [0; N];
    if sophia_linux_peer::recv_plain(fd.as_fd(), &mut bytes, false)? != N || !owner::quiet(fd) {
        return Err(denied());
    }
    Ok(bytes)
}

// Use an absolute bound so a delayed instruction cannot acquire a fresh lifetime.
fn monotonic_ns() -> io::Result<u64> {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(i128::from(now.tv_sec) * 1_000_000_000 + i128::from(now.tv_nsec))
        .map_err(|_| denied())
}

impl CheckpointCustodian {
    /// Before transferring the selections to the presenter. The trusted
    /// caller supplies the registration independently of the signer's reply.
    pub fn attach_assistant(
        &mut self,
        agent: NonZeroU64,
        source: EnrollmentSource,
        channel: OwnedFd,
        deadline: Instant,
    ) -> io::Result<SignerControl> {
        self.attach(agent, source, None, channel, deadline)
    }

    /// For the personal Session entry. The launcher owns the registration
    /// independently of the program, signer, selection and checkpoint.
    pub fn attach_registered_assistant(
        &mut self,
        registration: AssistantRegistration,
        channel: OwnedFd,
        deadline: Instant,
    ) -> io::Result<SignerControl> {
        self.attach(
            registration.agent,
            registration.source,
            Some(registration),
            channel,
            deadline,
        )
    }

    fn attach(
        &mut self,
        agent: NonZeroU64,
        source: EnrollmentSource,
        registration: Option<AssistantRegistration>,
        channel: OwnedFd,
        deadline: Instant,
    ) -> io::Result<SignerControl> {
        check_pair(&channel)?;
        let channel = LauncherChannel(channel);
        let principal = Principal::ConfinedAgent(agent);
        if self.instructions.is_some()
            || (registration.is_some() && !self.signers.is_empty())
            || self.scope.desktop != Desktop::Personal
            || !matches!(source, EnrollmentSource::Launch { .. })
        {
            return Err(denied());
        }
        let (policy, generation) = match self
            .selected
            .as_ref()
            .ok_or_else(denied)?
            .iter()
            .find(|s| s.principal() == principal)
        {
            Some(selection) => {
                let (policy, chosen) = selection.signer_policy()?;
                if chosen != source {
                    return Err(denied());
                }
                // Zero is only a new selection on this pair. A checkpoint
                // always requires a committed credential generation.
                (policy, 0)
            }
            None => self.restored_policy(principal, source)?,
        };
        if policy.profile != OperatorProfile::Assistant || Instant::now() >= deadline {
            return Err(denied());
        }
        let mut bytes = MAGIC.to_vec();
        encode_record(&mut bytes, &policy, source, generation)?;
        let route = registration
            .map(|r| r.prepare(&bytes[8..], self.assistant_button))
            .transpose()?;
        send(&channel.0, &bytes)?;
        wait(&channel.0, Some(deadline), None)?;
        let (id, key, wire) = links::receive_link(&channel.0, None)?;
        if agent != id || policy.key != key || !owner::quiet(&channel.0) {
            return Err(denied());
        }
        links::insert(&mut self.signers, id, key, wire)?;
        Ok(SignerControl {
            channel: Some(channel),
            button: self.assistant_button,
            session: route.map(|(owner, session)| {
                self.instructions = Some(session);
                LauncherChannel(owner)
            }),
            phase: Phase::Bound,
            enrolled: generation != 0,
            sequence: 0,
        })
    }
}

impl SignerControl {
    pub(super) fn next_button(&self) -> Option<&OwnedFd> {
        self.session.as_ref().filter(|_| self.button).map(|s| &s.0)
    }

    #[cfg(feature = "assistant-login")]
    pub(super) fn button_request(&self, manager: &OwnedFd) -> io::Result<u8> {
        let session = self.next_button().ok_or_else(denied)?;
        wait(session, None, Some(manager))?;
        let mut request = [0];
        if sophia_linux_peer::recv_plain(session.as_fd(), &mut request, false)? != 1
            || !owner::quiet(session)
        {
            return Err(denied());
        }
        Ok(request[0])
    }

    /// Take startup from the protected presenter, never the requesting agent.
    pub fn start(
        &mut self,
        startup: OwnerStartup,
        epoch: u64,
        deadline: Instant,
    ) -> io::Result<()> {
        if !matches!(self.phase, Phase::Bound) || Instant::now() >= deadline {
            return Err(denied());
        }
        let fd = self.channel.take().ok_or_else(denied)?;
        let mut bytes = startup.seat.to_vec();
        for n in [startup.session, startup.last_attempt, epoch] {
            bytes.extend(n.to_le_bytes());
        }
        send(&fd.0, &bytes)?;
        if receive::<1>(&fd.0, deadline)? != [1] {
            return Err(denied());
        }
        self.phase = Phase::Ready;
        self.channel = Some(fd);
        Ok(())
    }

    /// Issue one independent intent. A later call cannot replace it.
    pub fn arm(&mut self, instruction: SignerInstruction, deadline: Instant) -> io::Result<()> {
        self.arm_instruction(instruction, deadline, false)
    }

    pub(super) fn arm_instruction(
        &mut self,
        instruction: SignerInstruction,
        deadline: Instant,
        standing_only: bool,
    ) -> io::Result<()> {
        if !matches!(self.phase, Phase::Ready)
            || (standing_only
                && (self.session.is_none()
                    || !matches!(instruction, SignerInstruction::Admit { .. })))
        {
            return Err(denied());
        }
        let (kind, lease) = instruction.fields(self.enrolled)?;
        let now = monotonic_ns()?;
        let left = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(CHALLENGE_MSEC));
        if left.is_zero() {
            return Err(denied());
        }
        let until = now.checked_add(left.as_nanos() as u64).ok_or_else(denied)?;
        let seq = self.sequence.checked_add(1).ok_or_else(denied)?;
        // A spent button request may never reach the signer. End its proof
        // window within one minimum hold, independently of the local review.
        let proof = if self.button {
            left.min(Duration::from_secs(1))
        } else {
            left
        };
        let mut bytes = vec![kind];
        for n in [seq, lease, now + proof.as_nanos() as u64] {
            bytes.extend(n.to_le_bytes());
        }
        let fd = self.channel.take().ok_or_else(denied)?;
        send(&fd.0, &bytes)?;
        if let Some(session) = &self.session {
            bytes[17..].copy_from_slice(&until.to_le_bytes());
            if standing_only {
                bytes[0] = STANDING_ONLY;
            }
            send(&session.0, &bytes)?;
        }
        self.channel = Some(fd);
        self.sequence = seq;
        self.phase = Phase::Waiting(instruction);
        Ok(())
    }

    /// Serve the enrollment review before collecting its result. A timeout
    /// leaves the operation pending. Never arm a replacement or retry it.
    pub fn collect(&mut self, deadline: Instant) -> io::Result<SignerOutcome> {
        let Phase::Waiting(instruction) = self.phase else {
            return Err(denied());
        };
        let fd = self.channel.take().ok_or_else(denied)?;
        let reply = match receive::<9>(&fd.0, deadline) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                self.channel = Some(fd);
                return Err(e);
            }
            other => other?,
        };
        if reply[..8] != self.sequence.to_le_bytes() {
            return Err(denied());
        }
        let admit = matches!(instruction, SignerInstruction::Admit { .. });
        let outcome = match reply[8] {
            0 => SignerOutcome::Idle,
            1 if !admit => SignerOutcome::Declined,
            2 if !admit => {
                self.enrolled = true;
                SignerOutcome::Enrolled
            }
            3 if admit => SignerOutcome::Signed,
            _ => return Err(denied()),
        };
        self.phase = Phase::Ready;
        self.channel = Some(fd);
        Ok(outcome)
    }
}

impl SignerInstruction {
    pub(super) fn decode_session(
        mut packet: [u8; 25],
        seq: u64,
    ) -> io::Result<(Self, bool, Duration)> {
        let standing_only = packet[0] == STANDING_ONLY;
        if standing_only {
            packet[0] = 2;
        }
        let (op, left) = Self::decode(&packet, seq)?;
        Ok((op, standing_only, left))
    }

    pub(super) fn fields(self, enrolled: bool) -> io::Result<(u8, u64)> {
        match self {
            Self::Enroll if !enrolled => Ok((1, 0)),
            Self::Admit { lease_ms }
                if enrolled && lease_ms > 0 && Duration::from_millis(lease_ms) <= MAX_LEASE =>
            {
                Ok((2, lease_ms))
            }
            Self::ReapproveCatalog if enrolled => Ok((3, 0)),
            _ => Err(denied()),
        }
    }

    pub(super) fn decode(command: &[u8; 25], seq: u64) -> io::Result<(Self, Duration)> {
        let mut bytes = command.as_slice();
        let [kind] = read(&mut bytes)?;
        if u64::from_le_bytes(read(&mut bytes)?) != seq {
            return Err(denied());
        }
        let lease_ms = u64::from_le_bytes(read(&mut bytes)?);
        let end = u64::from_le_bytes(read(&mut bytes)?);
        let instruction = match kind {
            1 if lease_ms == 0 => Self::Enroll,
            2 => Self::Admit { lease_ms },
            3 if lease_ms == 0 => Self::ReapproveCatalog,
            _ => return Err(denied()),
        };
        let left = Duration::from_nanos(end.saturating_sub(monotonic_ns()?));
        if left > Duration::from_millis(CHALLENGE_MSEC) {
            return Err(denied());
        }
        Ok((instruction, left))
    }
}

#[cfg(any(test, feature = "assistant-signer"))]
impl AssistantKey {
    /// Run only in the protected child. The launcher keeps the other end
    /// and must supervise this process through Session shutdown. The initial
    /// deadline covers both the registration and Session startup.
    pub fn serve(self, control: OwnedFd, deadline: Instant) -> io::Result<()> {
        check_pair(&control)?;
        wait(&control, Some(deadline), None)?;
        let mut buffer = vec![0; ADMIN_CATALOG_MAX_BYTES + 128];
        let size = sophia_linux_peer::recv_plain(control.as_fd(), &mut buffer, false)?;
        let mut bytes = &buffer[..size];
        if read::<8>(&mut bytes)? != *MAGIC {
            return Err(denied());
        }
        let (policy, source, generation) = decode_record(&mut bytes)?;
        let Principal::ConfinedAgent(agent) = policy.principal else {
            return Err(denied());
        };
        if !bytes.is_empty()
            || !matches!(source, EnrollmentSource::Launch { .. })
            || !source.supports(policy.principal)
            || policy.key != self.public_key()
            || policy.profile != OperatorProfile::Assistant
            || !policy.eligible(Desktop::Personal)
            || !owner::quiet(&control)
        {
            return Err(denied());
        }
        remaining(policy.expires_unix)?;
        let (wire, peer) = UnixStream::pair()?;
        links::send_link(&control, agent, policy.key, peer, None)?;
        let start = receive::<56>(&control, deadline)?;
        let mut bytes = start.as_slice();
        let startup = OwnerStartup {
            seat: read(&mut bytes)?,
            session: u64::from_le_bytes(read(&mut bytes)?),
            last_attempt: u64::from_le_bytes(read(&mut bytes)?),
        };
        let epoch = u64::from_le_bytes(read(&mut bytes)?);
        let credential = NonZeroU64::new(generation);
        let mut signer =
            AssistantSigner::open(self, wire, startup, policy, source, epoch, credential)?;
        send(&control, &[1])?;
        let mut enrolled = credential.is_some();
        for seq in 1..=u64::MAX {
            wait(&control, None, None)?;
            let mut command = [0; 25];
            match sophia_linux_peer::recv_plain(control.as_fd(), &mut command, false)? {
                0 => return Ok(()),
                25 if owner::quiet(&control) => (),
                _ => return Err(denied()),
            }
            let now = Instant::now();
            let (instruction, left) = SignerInstruction::decode(&command, seq)?;
            let (kind, lease_ms) = instruction.fields(enrolled)?;
            let purpose = if kind == 2 {
                Purpose::Admit
            } else {
                Purpose::Enroll
            };
            let result = if left.is_zero() {
                Err(io::ErrorKind::TimedOut.into())
            } else {
                signer.answer(purpose, lease_ms, now + left, Some(&control))
            };
            let mut reply = seq.to_le_bytes().to_vec();
            reply.push(match result {
                Err(e) if e.kind() == io::ErrorKind::TimedOut => 0,
                Err(e) => return Err(e),
                Ok(false) => 1,
                Ok(true) if purpose == Purpose::Admit => 3,
                Ok(true) => {
                    enrolled = true;
                    2
                }
            });
            send(&control, &reply)?;
        }
        Err(denied())
    }
}
