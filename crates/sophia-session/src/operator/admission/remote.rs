//! One remote-only human verification on a locked seat.
//! The local unlock path never receives this PAM client's verdict.
use super::*;
use crate::session_lock::SessionLockPhase;
use sha2::{Digest, Sha256};
use sophia_backend_live::{
    LiveSessionLockCoverage, LiveSessionNotice, PresentedSessionNotice, SessionNoticeCoverage,
};
use sophia_factotum::{
    client::{LoginVerdict, SessionClient},
    operator::{message, namespace},
    secret::SecretBytes,
};
use std::fmt::Write;

mod dependent;
use dependent::Dependent;
mod offscreen;
#[cfg(feature = "remote-login")]
pub(crate) mod pair;
pub use offscreen::Offscreen;
mod view;
pub use view::View;
#[cfg(feature = "remote-login")]
pub(crate) mod registered;

/// Fresh owner observations, never a cached coverage log or a relay assertion.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Cover {
    pub topology: NonZeroU64,
    pub owner: NonZeroU64,
    pub presented: LiveSessionLockCoverage,
}

/// One explicit owner approval, consumed even on failed entry. Holding it
/// excludes other admissions and policy mutations. Drop it before withdrawal.
#[must_use]
pub struct Approval<'a> {
    seat: Seat<'a>,
    enrollment: Statement,
    agent: Option<Dependent>,
    next_epoch: u64,
    arm_deadline: Instant,
    lease_ms: u64,
    user: String,
    pam: SessionClient,
}

#[must_use]
pub struct Review<'a> {
    approval: Approval<'a>,
    notice: LiveSessionNotice,
    coverage: Option<SessionNoticeCoverage>,
    deadline: Instant,
}

impl<'a> Review<'a> {
    #[cfg(feature = "remote-login")]
    pub(crate) fn presented(&mut self, display: &mut dyn OperatorDisplay) -> io::Result<bool> {
        if Instant::now() >= self.deadline {
            return Err(denied());
        }
        let Some(shown) = display.presented() else {
            return if self.coverage.is_none() {
                Ok(false)
            } else {
                Err(denied())
            };
        };
        if let Some(coverage) = &self.coverage {
            return shown.continues(coverage).then_some(true).ok_or_else(denied);
        }
        self.track(shown)?;
        Ok(true)
    }
    pub fn notice(&self) -> LiveSessionNotice {
        self.notice.clone()
    }

    /// Start listening for the local decision only after all heads retired it.
    pub fn track(&mut self, shown: PresentedSessionNotice<'_>) -> io::Result<()> {
        if self.coverage.is_some() || !shown.confirms(&self.notice) {
            return Err(denied());
        }
        self.coverage = Some(shown.track());
        Ok(())
    }

    /// Only the trusted owner may confirm. Discard the review on refusal.
    pub fn confirm(
        mut self,
        lock: &SessionLockState,
        shown: PresentedSessionNotice<'_>,
    ) -> io::Result<Approval<'a>> {
        if lock.holds_input()
            || lock.last_lock_epoch().checked_add(1) != Some(self.approval.next_epoch)
            || Instant::now() >= self.deadline
            || !shown.continues(self.coverage.as_ref().ok_or_else(denied)?)
        {
            return Err(denied());
        }
        // This bounds entry into the next lock only. It cannot extend either
        // the credential or the admission lease, which includes verification.
        self.approval.arm_deadline = Instant::now() + Duration::from_secs(30);
        Ok(self.approval)
    }
}

/// Keep one seat exclusively across owner-loop turns. A short-lived
/// caller can instead lend its existing seat for the entire attempt.
pub(crate) enum Seat<'a> {
    #[cfg(feature = "remote-login")]
    Registered(registered::Registration),
    #[cfg(feature = "operator-trial")]
    Owned(Box<AuthenticatedSeat>),
    Borrowed(&'a mut AuthenticatedSeat),
}

impl std::ops::Deref for Seat<'_> {
    type Target = AuthenticatedSeat;
    fn deref(&self) -> &AuthenticatedSeat {
        match self {
            Self::Borrowed(s) => s,
            #[cfg(feature = "remote-login")]
            Self::Registered(s) => s,
            #[cfg(feature = "operator-trial")]
            Self::Owned(s) => s,
        }
    }
}

impl std::ops::DerefMut for Seat<'_> {
    fn deref_mut(&mut self) -> &mut AuthenticatedSeat {
        match self {
            Self::Borrowed(s) => s,
            #[cfg(feature = "remote-login")]
            Self::Registered(s) => s,
            #[cfg(feature = "operator-trial")]
            Self::Owned(s) => s,
        }
    }
}

impl AuthenticatedSeat {
    /// Run before locking, off the owner loop (private Factotum handshake).
    pub fn review_remote<'a>(
        &'a mut self,
        enrollment: &Statement,
        agent: Option<(Principal, WorkerAuthority)>,
        lock: &SessionLockState,
        lease_ms: u64,
        user: String,
        pam: UnixStream,
    ) -> io::Result<Review<'a>> {
        Seat::Borrowed(self).review_remote(enrollment, agent, lock, lease_ms, user, || {
            SessionClient::over(pam, Duration::from_secs(5)).map_err(|_| denied())
        })
    }
}

impl<'a> Seat<'a> {
    /// The trusted launcher supplies a fresh, dedicated client and login name.
    /// Complete the private Factotum handshake off the owner loop.
    /// Ordinary enrollment alone never arms remote access.
    pub fn review_remote(
        self,
        enrollment: &Statement,
        agent: Option<(Principal, WorkerAuthority)>,
        lock: &SessionLockState,
        lease_ms: u64,
        user: String,
        pam: impl FnOnce() -> io::Result<SessionClient>,
    ) -> io::Result<Review<'a>> {
        let p = &enrollment.policy;
        let Principal::HumanDevice(id) = p.principal else {
            return Err(denied());
        };
        let EnrollmentSource::Ssh(host) = enrollment.channel.source() else {
            return Err(denied());
        };
        let access = p.desktop_access.ok_or_else(denied)?;
        let record = self.record(p.principal).ok_or_else(denied)?;
        let label = match self.grants.desktop {
            Desktop::Disposable => "Disposable",
            #[cfg(feature = "remote-login")]
            Desktop::RemoteOnly
                if matches!(self, Self::Registered(_))
                    && self.records.len() == 1 + usize::from(agent.is_some()) =>
            {
                "Remote only"
            }
            _ => return Err(denied()),
        };
        if lock.holds_input()
            || self.console.is_some()
            || self.pending.is_some()
            || self.holder.is_some()
            || self.grants.active.is_some()
            || !self.ingress.is_open()
            || lease_ms == 0
            || Duration::from_millis(lease_ms) > MAX_LEASE
            || (!access.frames() && !access.input())
            || !p.eligible(self.grants.desktop)
            || enrollment.purpose != Purpose::Enroll
            || enrollment.seat != self.seat
            || enrollment.session != self.session
            || enrollment.desktop != self.grants.desktop
            || enrollment.credential != record.generation
            || enrollment.attempt != record.generation
            || enrollment.window.is_some()
            || enrollment.lease_ms != 0
            || enrollment.channel.source() != record.source
            || record.policy != *p
            || Instant::now() >= record.expires
            || remaining(p.expires_unix).is_err()
            || user.is_empty()
            || user.len() > 64
            || !user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(denied());
        }
        let mut fingerprint = String::from("SSH host SHA256 (hex)  |  ");
        for byte in host {
            write!(fingerprint, "{byte:02x}").expect("format into String");
        }
        let mut lines = vec![
            format!("Remote access on the next lock  |  {label}  |  Human device {id}"),
            format!(
                "Key fingerprint  |  {}",
                sophia_factotum::operator::fingerprint(p.key)
            ),
            fingerprint,
            format!(
                "Credential {}  |  Expires at Unix time {}",
                enrollment.credential, p.expires_unix
            ),
            format!("Fresh PAM verification for {user}  |  Once, up to {lease_ms} ms"),
            "Human device permission ceiling".into(),
            if access.input() {
                "Desktop input with account authority"
            } else {
                "No input"
            }
            .into(),
            if access.frames() {
                "Desktop frames can be saved"
            } else {
                "No frames"
            }
            .into(),
            "No clipboard, commands or inspection  |  Local console stays locked".into(),
        ];
        let mut deadline = record.expires.min(Instant::now() + Duration::from_secs(30));
        let agent = if let Some((principal, worker)) = agent {
            let agent = Dependent::review(&self, principal, worker, enrollment, &mut lines)?;
            deadline = deadline.min(agent.expires);
            Some(agent)
        } else {
            lines.push("Human device only  |  No agents".into());
            None
        };
        #[cfg(feature = "remote-login")]
        if self.grants.desktop == Desktop::RemoteOnly {
            lines.push(
                "Hold F12 for 2 seconds to approve, then lock within 30 seconds  |  Pause cancels"
                    .into(),
            );
        }
        let notice = LiveSessionNotice::new(lines).ok_or_else(denied)?;
        let approval = Approval {
            seat: self,
            enrollment: enrollment.clone(),
            agent,
            next_epoch: lock.last_lock_epoch().checked_add(1).ok_or_else(denied)?,
            arm_deadline: deadline,
            lease_ms,
            user,
            pam: pam()?,
        };
        Ok(Review {
            approval,
            notice,
            coverage: None,
            deadline,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Signer {
    Human,
    Agent,
}

fn binding(
    statement: &Statement,
    agent: Option<&Statement>,
    signer: Signer,
) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    match (signer, agent) {
        (Signer::Human, None) => hash.update(b"sophia-operator-remote-v1\0"),
        (Signer::Human, Some(_)) => hash.update(b"sophia-operator-enable-v1\0"),
        (Signer::Agent, Some(_)) => hash.update(b"sophia-operator-dependent-v1\0"),
        _ => return Err(denied()),
    }
    hash.update(statement.binding()?);
    if let Some(agent) = agent {
        hash.update(agent.binding()?);
    }
    Ok(hash.finalize().into())
}

pub struct RemoteChallenge {
    pub statement: Statement,
    pub agent: Option<Statement>,
    pub signer: Signer,
    pub nonce: [u8; 32],
}

impl RemoteChallenge {
    /// Sign only after independently checking this request and SSH transport.
    pub fn signing_input(
        &self,
        expected: &Statement,
        agent: Option<&Statement>,
        signer: Signer,
    ) -> io::Result<(&'static str, Vec<u8>)> {
        if self.statement != *expected
            || expected.purpose != Purpose::Admit
            || self.agent.as_ref() != agent
            || self.signer != signer
        {
            return Err(denied());
        }
        Ok((
            namespace(Purpose::Admit),
            message(
                Purpose::Admit,
                binding(expected, agent, signer)?,
                self.nonce,
            ),
        ))
    }
}

enum Phase {
    Beginning(Ticket),
    Challenged,
    Verifying(Ticket),
    WaitingForPam,
    CheckingPam,
    Holder(LiveSessionNotice),
    Ended,
}

pub enum Event {
    Challenge(Box<RemoteChallenge>),
    /// Only the same human transport may supply a response for this binding.
    Prompt([u8; 32]),
    /// The lock stays in force. This event itself grants no streams.
    Authenticated(LiveSessionNotice),
}

#[must_use]
pub struct Attempt<'a> {
    owner: Approval<'a>,
    peer: Peer,
    lock: SessionLockState,
    cover: Cover,
    binding: [u8; 32],
    signer: Signer,
    deadline: Instant,
    phase: Phase,
}

impl<'a> Approval<'a> {
    #[cfg(feature = "remote-login")]
    pub(crate) fn armed_until(&mut self) -> io::Result<Instant> {
        let now = Instant::now();
        let record = self
            .seat
            .record(self.enrollment.policy.principal)
            .ok_or_else(denied)?;
        let end = self.arm_deadline.min(record.expires);
        self.pam.poll(now).map_err(|_| denied())?;
        remaining(self.enrollment.policy.expires_unix)?;
        (self.seat.ingress.is_open() && now < end)
            .then_some(end)
            .ok_or_else(denied)
    }
    pub fn begin(
        mut self,
        peer: Peer,
        lock: &SessionLockState,
        cover: Cover,
        catalog: &ControlCatalog,
    ) -> io::Result<Attempt<'a>> {
        let SessionLockPhase::Locked {
            epoch,
            attempt: None,
        } = lock.phase()
        else {
            return Err(denied());
        };
        let s = &mut self.enrollment;
        let seat = &mut self.seat;
        let now = Instant::now();
        let ttl = Duration::from_millis(self.lease_ms);
        let record = seat.record(s.policy.principal).ok_or_else(denied)?;
        let expires = record.expires;
        if now >= self.arm_deadline
            || epoch.raw() != self.next_epoch
            || cover.presented.epoch != epoch
            || cover.presented.outputs == 0
            || cover.presented.heads < cover.presented.outputs
            || !matches!(peer.origin, Origin::Relay { .. })
            || !peer.live(&seat.ingress)
            || !current(&s.policy.commands, catalog)
            || validate_control_catalog(catalog).is_err()
            || now >= expires
        {
            return Err(denied());
        }
        let mut deadline = expires.min(now + remaining(s.policy.expires_unix)?.min(ttl));
        let channel = seat.channel(&peer, s.policy.key, Purpose::Admit)?;
        if channel.source() != s.channel.source() {
            return Err(denied());
        }
        s.channel = channel;
        s.purpose = Purpose::Admit;
        s.attempt = seat.last.checked_add(1).ok_or_else(denied)?;
        s.lock_epoch = epoch.raw();
        s.lease_ms = self.lease_ms;
        if let Some(agent) = self.agent.as_mut() {
            deadline = deadline.min(agent.bind(s, now)?);
            if !agent.live(&seat.ingress) || now >= deadline {
                return Err(denied());
            }
        }
        let binding = binding(s, self.agent.as_ref().map(|a| &a.statement), Signer::Human)?;
        let ticket = seat
            .ingress
            .submit(
                Command::OperatorBegin {
                    purpose: Purpose::Admit,
                    binding,
                    key: s.policy.key,
                },
                now,
                deadline.min(now + Duration::from_millis(CHALLENGE_MSEC)),
            )
            .map_err(|_| denied())?;
        seat.last = s.attempt;
        Ok(Attempt {
            owner: self,
            peer,
            lock: lock.clone(),
            cover,
            binding,
            signer: Signer::Human,
            deadline,
            phase: Phase::Beginning(ticket),
        })
    }
}

/// Route each signature from the challenged peer and PAM only from the
/// human relay. Local lock submissions never answer remote prompts.
pub enum Reply {
    Signature(Box<Proof>),
    Pam([u8; 32], SecretBytes),
}

/// Read one response off the owner loop, on the challenged transport only.
pub(crate) fn read_verification(
    input: &mut impl io::Read,
    binding: &[u8; 32],
) -> io::Result<SecretBytes> {
    let mut header = [0; 34];
    input.read_exact(&mut header)?;
    let len = usize::from(u16::from_le_bytes([header[32], header[33]]));
    let mut bytes = zeroize::Zeroizing::new([0; sophia_factotum::pam_wire::MAX_SECRET]);
    if header[..32] != *binding || len == 0 || len > bytes.len() {
        return Err(denied());
    }
    input.read_exact(&mut bytes[..len])?;
    if bytes[..len].contains(&0) {
        return Err(denied());
    }
    Ok(SecretBytes::from_slice(&bytes[..len]))
}

impl Attempt<'_> {
    #[cfg(feature = "remote-login")]
    pub(crate) fn expires(&self) -> Instant {
        self.deadline
    }
    /// Call before any remote work, including while idle. A missing observation
    /// or a local attempt (even one already rejected) permanently ends this holder.
    pub fn turn(
        &mut self,
        lock: &SessionLockState,
        cover: Option<Cover>,
        generation: u64,
        reply: Option<Reply>,
    ) -> io::Result<Option<Event>> {
        let result = self.advance(lock, cover, generation, reply);
        if result.is_err() {
            self.end();
        }
        result
    }

    fn advance(
        &mut self,
        lock: &SessionLockState,
        cover: Option<Cover>,
        generation: u64,
        reply: Option<Reply>,
    ) -> io::Result<Option<Event>> {
        let now = Instant::now();
        let owner = &mut self.owner;
        if *lock != self.lock
            || cover != Some(self.cover)
            || generation != owner.enrollment.policy.commands.generation
            || !owner.seat.ingress.is_open()
            || !self.peer.live(&owner.seat.ingress)
            || owner
                .agent
                .as_ref()
                .is_some_and(|a| !a.live(&owner.seat.ingress))
            || remaining(owner.enrollment.policy.expires_unix).is_err()
        {
            return Err(denied());
        }
        if now >= self.deadline {
            // Only the owner of an authenticated holder needs the expiry reason.
            return Err(if matches!(self.phase, Phase::Holder(_)) {
                io::ErrorKind::TimedOut.into()
            } else {
                denied()
            });
        }
        owner.pam.poll(now).map_err(|_| denied())?;
        if let Some(reply) = reply {
            self.phase = match (&self.phase, reply) {
                (Phase::Challenged, Reply::Signature(proof)) => {
                    let command = Command::OperatorVerify {
                        binding: self.binding,
                        proof: *proof,
                    };
                    Phase::Verifying(
                        owner
                            .seat
                            .ingress
                            .submit(command, now, self.deadline)
                            .map_err(|_| denied())?,
                    )
                }
                (Phase::WaitingForPam, Reply::Pam(binding, secret))
                    if self.binding == binding && !secret.is_empty() =>
                {
                    owner
                        .pam
                        .begin_login(
                            "sophia-remote",
                            &owner.user,
                            secret.as_slice(),
                            now,
                            self.deadline,
                        )
                        .map_err(|_| denied())?;
                    Phase::CheckingPam
                }
                _ => return Err(denied()),
            };
            return Ok(None);
        }
        match &mut self.phase {
            Phase::Beginning(t) | Phase::Verifying(t) => match t.take(now).map_err(|_| denied())? {
                None => Ok(None),
                Some(Response::Challenge(nonce)) if matches!(self.phase, Phase::Beginning(_)) => {
                    self.phase = Phase::Challenged;
                    Ok(Some(Event::Challenge(Box::new(RemoteChallenge {
                        statement: owner.enrollment.clone(),
                        agent: owner.agent.as_ref().map(|a| a.statement.clone()),
                        signer: self.signer,
                        nonce: nonce.0,
                    }))))
                }
                Some(Response::Done) if matches!(self.phase, Phase::Verifying(_)) => {
                    if self.signer == Signer::Agent {
                        return self.authenticated();
                    }
                    self.phase = Phase::WaitingForPam;
                    Ok(Some(Event::Prompt(self.binding)))
                }
                _ => Err(denied()),
            },
            Phase::CheckingPam => match owner.pam.take_login(now).map_err(|_| denied())? {
                None => Ok(None),
                Some(LoginVerdict::Accepted) => {
                    let Some(agent) = &owner.agent else {
                        return self.authenticated();
                    };
                    self.signer = Signer::Agent;
                    self.binding = binding(&owner.enrollment, Some(&agent.statement), self.signer)?;
                    let command = Command::OperatorBegin {
                        purpose: Purpose::Admit,
                        binding: self.binding,
                        key: agent.statement.policy.key,
                    };
                    self.phase = Phase::Beginning(
                        owner
                            .seat
                            .ingress
                            .submit(
                                command,
                                now,
                                self.deadline
                                    .min(now + Duration::from_millis(CHALLENGE_MSEC)),
                            )
                            .map_err(|_| denied())?,
                    );
                    Ok(None)
                }
                _ => Err(denied()),
            },
            Phase::Ended => Err(denied()),
            _ => Ok(None),
        }
    }

    fn authenticated(&mut self) -> io::Result<Option<Event>> {
        let notice = self.activity_notice()?;
        self.phase = Phase::Holder(notice.clone());
        Ok(Some(Event::Authenticated(notice)))
    }

    pub fn end(&mut self) {
        if matches!(self.phase, Phase::Challenged | Phase::Verifying(_)) {
            let now = Instant::now();
            let _ = self.owner.seat.ingress.submit(
                Command::OperatorCancel {
                    binding: self.binding,
                },
                now,
                now + Duration::from_secs(1),
            );
        }
        self.phase = Phase::Ended;
        self.owner.seat.grants.interrupt();
        self.owner.pam.close();
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        self.end();
    }
}
