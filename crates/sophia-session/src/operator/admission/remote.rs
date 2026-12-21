//! One remote-only human verification on a disposable locked seat.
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

mod offscreen;
pub use offscreen::Offscreen;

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
    seat: &'a mut AuthenticatedSeat,
    enrollment: Statement,
    next_epoch: u64,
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
        self,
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
        Ok(self.approval)
    }
}

impl AuthenticatedSeat {
    /// Run before locking, off the owner loop (private Factotum handshake).
    /// The trusted launcher supplies a fresh, dedicated socket and login name.
    /// Ordinary enrollment alone never arms remote access.
    pub fn review_remote<'a>(
        &'a mut self,
        enrollment: &Statement,
        lock: &SessionLockState,
        lease_ms: u64,
        user: String,
        pam: UnixStream,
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
        if lock.holds_input()
            || self.console.is_some()
            || self.grants.desktop != Desktop::Disposable
            || self.pending.is_some()
            || self.holder.is_some()
            || self.grants.active.is_some()
            || !self.ingress.is_open()
            || lease_ms == 0
            || Duration::from_millis(lease_ms) > MAX_LEASE
            || access == DesktopAccess::LaunchWitness
            || !p.eligible(Desktop::Disposable)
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
        let notice = LiveSessionNotice::new(vec![
            format!("Remote access on the next lock  |  Disposable  |  Human device {id}"),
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
            "No agents, clipboard, commands or inspection  |  Local console stays locked".into(),
        ])
        .ok_or_else(denied)?;
        let deadline = record.expires.min(Instant::now() + Duration::from_secs(30));
        let approval = Approval {
            seat: self,
            enrollment: enrollment.clone(),
            next_epoch: lock.last_lock_epoch().checked_add(1).ok_or_else(denied)?,
            lease_ms,
            user,
            pam: SessionClient::over(pam, Duration::from_secs(5)).map_err(|_| denied())?,
        };
        Ok(Review {
            approval,
            notice,
            coverage: None,
            deadline,
        })
    }
}

fn binding(statement: &Statement) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(b"sophia-operator-remote-v1\0");
    hash.update(statement.binding()?);
    Ok(hash.finalize().into())
}

pub struct RemoteChallenge {
    pub statement: Statement,
    pub nonce: [u8; 32],
}

impl RemoteChallenge {
    /// Sign only after independently checking this request and SSH transport.
    pub fn signing_input(&self, expected: &Statement) -> io::Result<(&'static str, Vec<u8>)> {
        if self.statement != *expected || expected.purpose != Purpose::Admit {
            return Err(denied());
        }
        Ok((
            namespace(Purpose::Admit),
            message(Purpose::Admit, binding(expected)?, self.nonce),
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
    deadline: Instant,
    phase: Phase,
}

impl<'a> Approval<'a> {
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
        if epoch.raw() != self.next_epoch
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
        let deadline = expires.min(now + remaining(s.policy.expires_unix)?.min(ttl));
        let channel = seat.channel(&peer, s.policy.key)?;
        if channel.source() != s.channel.source() {
            return Err(denied());
        }
        s.channel = channel;
        s.purpose = Purpose::Admit;
        s.attempt = seat.last.checked_add(1).ok_or_else(denied)?;
        s.lock_epoch = epoch.raw();
        s.lease_ms = self.lease_ms;
        let binding = binding(s)?;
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
            deadline,
            phase: Phase::Beginning(ticket),
        })
    }
}

/// Only the authenticated relay supplies these responses. A local lock
/// submission can never answer a remote prompt.
pub enum Reply {
    Signature(Box<Proof>),
    Pam([u8; 32], SecretBytes),
}

impl Attempt<'_> {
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
            || now >= self.deadline
            || !owner.seat.ingress.is_open()
            || !self.peer.live(&owner.seat.ingress)
            || remaining(owner.enrollment.policy.expires_unix).is_err()
        {
            return Err(denied());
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
                        nonce: nonce.0,
                    }))))
                }
                Some(Response::Done) if matches!(self.phase, Phase::Verifying(_)) => {
                    self.phase = Phase::WaitingForPam;
                    Ok(Some(Event::Prompt(self.binding)))
                }
                _ => Err(denied()),
            },
            Phase::CheckingPam => match owner.pam.take_login(now).map_err(|_| denied())? {
                None => Ok(None),
                Some(LoginVerdict::Accepted) => {
                    let notice = self.activity_notice()?;
                    self.phase = Phase::Holder(notice.clone());
                    Ok(Some(Event::Authenticated(notice)))
                }
                _ => Err(denied()),
            },
            Phase::Ended => Err(denied()),
            _ => Ok(None),
        }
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
