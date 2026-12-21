//! Private, inherited channel to the trusted local owner. No application,
//! relay or control export may supply the channel or hold its peer.
use super::*;
use sophia_backend_live::PresentedSessionNotice;
use std::io::{Read, Write};
use std::os::fd::AsFd;

pub(super) struct Console {
    pub(super) channel: UnixStream,
    presenter: OwnedFd,
}

impl Console {
    pub(super) fn live(&self) -> bool {
        OperatorCommands::check_peer(&self.presenter).is_ok()
    }

    pub(super) fn available(&self) -> bool {
        self.live() && quiet(&self.channel)
    }
}

pub enum OwnerEvent {
    Enrolled,
    Granted(Box<Indicator>, OperatorStreams),
}

pub(super) struct Reply {
    receipt: [u8; 16],
    bytes: [u8; 17],
    used: usize,
}

fn quiet(channel: &UnixStream) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(channel, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

impl Reply {
    fn request(mut channel: &UnixStream, s: &Statement, active: bool) -> io::Result<Self> {
        use serde_json::json;
        let mut receipt = [0; 16];
        if !quiet(channel)
            || rustix::rand::getrandom(&mut receipt, rustix::rand::GetRandomFlags::NONBLOCK)?
                != receipt.len()
        {
            return Err(denied());
        }
        let stage = if active {
            "active"
        } else if s.purpose == Purpose::Enroll {
            "enroll"
        } else {
            "admit"
        };
        let p = &s.policy;
        let principal = match p.principal {
            Principal::ConfinedAgent(id) => json!({"agent": id}),
            Principal::HumanDevice(id) => json!({"device": id}),
        };
        let source = match s.channel.source() {
            EnrollmentSource::Ssh(host) => json!({"ssh_host_sha256": host}),
            EnrollmentSource::Launch {
                principal,
                namespace,
                audience,
            } => json!({"principal": principal, "namespace": namespace, "audience": audience}),
        };
        let desktop = match s.desktop {
            Desktop::Disposable => "Disposable",
            Desktop::Personal => "Personal",
        };
        let profile = match p.profile {
            OperatorProfile::Isolated => "Isolated",
            OperatorProfile::Assistant => "Assistant",
            OperatorProfile::Operator => "Operator",
        };
        let consent = match p.consent {
            AssistantConsent::AskEveryTime => "AskEveryTime",
            AssistantConsent::AlwaysAllowWhileUnlocked => "AlwaysAllowWhileUnlocked",
        };
        let mut frame = serde_json::to_vec(&json!({
            "stage": stage, "receipt": receipt, "principal": principal, "source": source,
            "session": s.session, "epoch": s.lock_epoch, "attempt": s.attempt,
            "credential": s.credential, "desktop": desktop,
            "profile": profile, "consent": consent,
            "key": sophia_factotum::operator::fingerprint(p.key),
            "expires": p.expires_unix, "lease": s.lease_ms,
            "catalog": p.commands.generation, "inspection": p.inspection,
            "commands": p.commands.commands.iter().map(|c| &c.name).collect::<Vec<_>>(),
        }))?;
        frame.push(b'\n');
        // Never block the Session loop on the presenter or repeat a partial request.
        if frame.len() > 4096 || channel.write(&frame)? != frame.len() {
            return Err(denied());
        }
        Ok(Self {
            receipt,
            bytes: [0; 17],
            used: 0,
        })
    }

    fn read(&mut self, mut channel: &UnixStream) -> io::Result<Option<u8>> {
        match channel.read(&mut self.bytes[self.used..]) {
            Ok(0) => return Err(denied()),
            Ok(n) => self.used += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }
        if self.used < self.bytes.len() {
            return Ok(None);
        }
        if self.bytes[1..] != self.receipt || !quiet(channel) {
            return Err(denied());
        }
        Ok(Some(self.bytes[0]))
    }
}

impl AuthenticatedSeat {
    /// Supply a dedicated pair under trusted launcher custody at startup.
    /// No switch to in-process approval after binding, even on EOF.
    pub fn bind_owner(&mut self, console: UnixStream) -> io::Result<()> {
        // Checkpoint restoration preserves attempt numbers across Sessions.
        if self.started || self.console.is_some() {
            return Err(denied());
        }
        let console = Console {
            presenter: sophia_linux_peer::socket_peer_pidfd(console.as_fd())?,
            channel: console,
        };
        if !console.available() {
            return Err(denied());
        }
        rustix::io::fcntl_setfd(&console.channel, rustix::io::FdFlags::CLOEXEC)?;
        console.channel.set_nonblocking(true)?;
        self.console = Some(console);
        Ok(())
    }

    /// Called on the owner turn with a fresh receipt for the visible stage.
    /// Only the admission statement retained by Session can be approved.
    pub fn poll_owner(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<OwnerEvent>> {
        self.observe(lock, catalog.generation);
        self.confirm_notice(&shown)?;
        let result = self.advance_owner(shown, inspection, lock, catalog);
        if result.is_err() {
            self.interrupt();
        }
        result
    }

    fn advance_owner(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<OwnerEvent>> {
        let console = &self.console.as_ref().ok_or_else(denied)?.channel;
        let p = self.pending.as_mut().ok_or_else(denied)?;
        let Some(reply) = &mut p.reply else {
            p.reply = Some(Reply::request(
                console,
                &p.statement,
                p.indicator.is_some(),
            )?);
            return Ok(None);
        };
        let Some(answer) = reply.read(console)? else {
            return Ok(None);
        };
        if let Some(indicator) = p.indicator.take() {
            if answer != b'V' {
                return Err(denied());
            }
            let streams = self.issue_visible(shown, &indicator, inspection, lock, catalog)?;
            return Ok(Some(OwnerEvent::Granted(indicator, streams)));
        }
        let decision = match answer {
            b'E' => Decision::ConfirmEnrollment,
            b'A' => Decision::ApproveOnce,
            b'S' => Decision::InvokeStandingAssistant,
            _ => return Err(denied()),
        };
        let approved = p.statement.clone();
        match self.finish_review(&approved, decision, lock, catalog)? {
            None => Ok(Some(OwnerEvent::Enrolled)),
            Some(indicator) => {
                self.pending.as_mut().ok_or_else(denied)?.indicator = Some(Box::new(indicator));
                Ok(None)
            }
        }
    }
}
