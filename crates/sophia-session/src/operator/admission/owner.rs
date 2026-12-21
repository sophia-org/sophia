//! Private, inherited channel to the trusted local owner. No application,
//! relay or control export may supply the channel or hold its peer.
use super::*;
use sophia_backend_live::PresentedSessionNotice;
use sophia_protocol::{DeviceId, SeatId};
use std::io::{Read, Write};
use std::os::fd::AsFd;

pub(super) struct Console {
    pub(super) channel: UnixStream,
    presenter: OwnedFd,
    pub(super) keyboard: Option<(SeatId, DeviceId)>,
    keyboard_lost: bool,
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
    gesture: Gesture,
}

// libinput key timestamps are the low 32 bits of monotonic milliseconds.
// Every prompt expires within 30 seconds, including across clock wrap.
enum Gesture {
    Waiting(u32),
    Pressed(u32),
    Confirmed,
}

fn monotonic_ms() -> u32 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    (t.tv_sec as u32)
        .wrapping_mul(1000)
        .wrapping_add((t.tv_nsec / 1_000_000) as u32)
}

impl Gesture {
    fn advance(&mut self, pressed: bool, at: u32, now: u32) -> bool {
        // Never accept an old queued event or one from the future.
        if now.wrapping_sub(at) > 500 {
            return false;
        }
        *self = match (&*self, pressed) {
            (Self::Waiting(opened), true) if (1..=30_000).contains(&at.wrapping_sub(*opened)) => {
                Self::Pressed(at)
            }
            (Self::Pressed(start), false) if (1000..=5000).contains(&at.wrapping_sub(*start)) => {
                Self::Confirmed
            }
            _ => return false,
        };
        true
    }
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
        let mut review = json!({
            "stage": stage, "receipt": receipt, "principal": principal, "source": source,
            "session": s.session, "epoch": s.lock_epoch, "attempt": s.attempt,
            "credential": s.credential, "desktop": desktop,
            "profile": profile, "consent": consent,
            "key": sophia_factotum::operator::fingerprint(p.key),
            "expires": p.expires_unix, "lease": s.lease_ms,
            "catalog": p.commands.generation, "inspection": p.inspection,
            "commands": p.commands.commands.iter().map(|c| &c.name).collect::<Vec<_>>(),
        });
        if p.desktop_access == Some(DesktopAccess::LaunchWitness) {
            review["launch_application"] = json!("launchproof");
        } else if let Some(access) = p.desktop_access {
            review["desktop_access"] = json!({"input": access.input(), "frames": access.frames()});
        }
        if let Some(access) = p.window_access {
            // A presenter that knows only window input must refuse a toggle grant.
            let (scope, toggle) = match access {
                WindowAccess::Input => ("window_input", None),
                WindowAccess::ReadToggle => ("window_semantics", Some("read")),
                WindowAccess::ActivateToggle => ("window_semantics", Some("activate")),
            };
            if let Some(toggle) = toggle {
                review["toggle"] = json!(toggle);
            }
            review[scope] = match s.window {
                None => json!("ask-every-time"),
                Some(w) => json!({
                    "application_session": w.application_session,
                    "seat": w.seat.raw(), "target": w.window.name(), "namespace": w.namespace.raw(),
                    "driver": w.driver.raw(), "driver_namespace": w.driver_namespace.raw(),
                }),
            };
        }
        let mut frame = serde_json::to_vec(&review)?;
        frame.push(b'\n');
        // Never block the Session loop on the presenter or repeat a partial request.
        if frame.len() > 4096 || channel.write(&frame)? != frame.len() {
            return Err(denied());
        }
        Ok(Self {
            receipt,
            bytes: [0; 17],
            used: 0,
            gesture: Gesture::Waiting(monotonic_ms()),
        })
    }

    fn read(&mut self, mut channel: &UnixStream) -> io::Result<Option<u8>> {
        if self.used < self.bytes.len() {
            match channel.read(&mut self.bytes[self.used..]) {
                Ok(0) => return Err(denied()),
                Ok(n) => self.used += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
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
            keyboard: None,
            keyboard_lost: false,
        };
        if !console.available() {
            return Err(denied());
        }
        rustix::io::fcntl_setfd(&console.channel, rustix::io::FdFlags::CLOEXEC)?;
        console.channel.set_nonblocking(true)?;
        self.console = Some(console);
        Ok(())
    }

    /// Startup only. Selection requires independent trust from the launcher.
    /// A device's presence in the native inventory cannot establish that trust.
    pub(crate) fn bind_owner_keyboard(
        &mut self,
        seat: SeatId,
        selected: DeviceId,
        inventory: &[sophia_backend_live::NativeLibinputDeviceRecord],
    ) -> io::Result<()> {
        let console = self.console.as_mut().ok_or_else(denied)?;
        if !seat.is_valid()
            || self.started
            || self.grants.desktop != Desktop::Personal
            || console.keyboard.is_some()
            || console.keyboard_lost
            || selected.raw() < sophia_backend_live::NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW
            || !inventory
                .iter()
                .any(|r| r.device == selected && r.capabilities.keyboard && !r.virtual_bus)
        {
            return Err(denied());
        }
        console.keyboard = Some((seat, selected));
        Ok(())
    }

    pub(crate) fn owner_device_removed(&mut self, device: DeviceId) {
        if let Some(console) = &mut self.console
            && console.keyboard.is_some_and(|(_, id)| id == device)
        {
            console.keyboard = None;
            console.keyboard_lost = true;
        }
    }

    pub(crate) fn reviewing_locally(&self) -> bool {
        self.grants.desktop == Desktop::Personal
            && self.console.is_some()
            && self
                .pending
                .as_ref()
                .is_some_and(|p| matches!(p.state, State::Verified))
    }

    /// Called exclusively from the native input batch, before routing. Any
    /// false result cancels the attempt at the end of that same batch.
    pub(crate) fn review_key(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        pressed: bool,
        time_msec: u64,
    ) -> bool {
        if !self.reviewing_locally()
            || self.console.as_ref().and_then(|c| c.keyboard) != Some((seat, device))
        {
            return false;
        }
        let Some(reply) = self.pending.as_mut().and_then(|p| p.reply.as_mut()) else {
            return false;
        };
        u32::try_from(time_msec).is_ok_and(|at| reply.gesture.advance(pressed, at, monotonic_ms()))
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
            b'E' if p.statement.purpose == Purpose::Enroll => Decision::ConfirmEnrollment,
            b'A' if p.statement.purpose == Purpose::Admit => Decision::ApproveOnce,
            b'S' if p.statement.purpose == Purpose::Admit
                && matches!(reply.gesture, Gesture::Waiting(_)) =>
            {
                Decision::InvokeStandingAssistant
            }
            _ => return Err(denied()),
        };
        if p.statement.desktop == Desktop::Personal
            && decision != Decision::InvokeStandingAssistant
            && !matches!(reply.gesture, Gesture::Confirmed)
        {
            return Ok(None);
        }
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
