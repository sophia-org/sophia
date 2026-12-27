//! Private, inherited channel to the trusted local owner. No application,
//! relay or control export may supply the channel or hold its peer.
use super::*;
use sophia_backend_live::PresentedSessionNotice;
use sophia_protocol::{DeviceId, SeatId};
use std::io::{Read, Write};
use std::os::fd::AsFd;

mod button;
pub(super) use button::Button;

pub(super) fn review_keyboards<'a>(
    seat: SeatId,
    selected: &'a [DeviceId],
    inventory: &'a [sophia_backend_live::NativeLibinputDeviceRecord],
) -> impl Iterator<Item = (SeatId, DeviceId)> + 'a {
    inventory
        .iter()
        .filter(move |r| {
            r.device.raw() >= sophia_backend_live::NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW
                && r.capabilities.keyboard
                && r.capabilities.review_keys
                && r.origin == sophia_protocol::DeviceOrigin::Hardware
                && selected.contains(&r.device)
        })
        .map(move |r| (seat, r.device))
}

pub(super) struct Console {
    pub(super) channel: UnixStream,
    presenter: OwnedFd,
    pub(super) keyboards: Vec<(SeatId, DeviceId)>,
    keyboard_lost: bool,
    abandoned: Option<(Reply, u8)>,
    /// Observation only: why a local review ended without approval.
    #[cfg(feature = "operator-trial")]
    trial_review: Option<AssistantStage>,
}

impl Console {
    pub(super) fn live(&self) -> bool {
        OperatorCommands::check_peer(&self.presenter).is_ok()
    }

    pub(super) fn available(&self) -> bool {
        self.live() && quiet(&self.channel)
    }

    pub(super) fn abandon(&mut self, reply: Reply, expected: u8) {
        if reply.used < reply.bytes.len() {
            self.abandoned = Some((reply, expected));
        }
    }

    pub(super) fn ready_for_attempt(&mut self) -> bool {
        // Do not queue a second question behind an interrupted review.
        if let Some((reply, expected)) = &mut self.abandoned {
            match reply.read(&self.channel) {
                Ok(Some(answer)) if answer == b'D' || answer == *expected => self.abandoned = None,
                Ok(None) => return false,
                _ => {
                    let _ = self.channel.shutdown(std::net::Shutdown::Both);
                    return false;
                }
            }
        }
        self.available()
    }
}

pub enum OwnerEvent {
    Enrolled,
    Granted(Box<Indicator>, Box<OperatorStreams>),
}

pub(crate) struct Reply {
    receipt: [u8; 16],
    bytes: [u8; 17],
    used: usize,
    gesture: Gesture,
}

// libinput key timestamps are the low 32 bits of monotonic milliseconds.
// Every prompt expires within 30 seconds, including across clock wrap.
pub(super) enum Gesture {
    Waiting(u32),
    Pressed(DeviceId, u32),
    Confirmed,
}

pub(super) fn monotonic_ms() -> u32 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    (t.tv_sec as u32)
        .wrapping_mul(1000)
        .wrapping_add((t.tv_nsec / 1_000_000) as u32)
}

impl Gesture {
    pub(super) fn advance(
        &mut self,
        device: DeviceId,
        pressed: bool,
        at: u32,
        now: u32,
    ) -> Result<(), AssistantStage> {
        // Never accept an old queued event or one from the future.
        if now.wrapping_sub(at) > 500 {
            return Err(AssistantStage::HoldStale);
        }
        *self = match (&*self, pressed) {
            (Self::Waiting(opened), true) if (1..=30_000).contains(&at.wrapping_sub(*opened)) => {
                Self::Pressed(device, at)
            }
            (Self::Pressed(source, start), false) if *source == device => {
                match at.wrapping_sub(*start) {
                    0..=999 => return Err(AssistantStage::HoldTooShort),
                    1000..=5000 => Self::Confirmed,
                    _ => return Err(AssistantStage::HoldTooLong),
                }
            }
            _ => return Err(AssistantStage::InputInterrupted),
        };
        Ok(())
    }
}

pub(super) fn quiet(channel: &impl AsFd) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(channel, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

pub(super) const MAX_FRAME: usize = 4096;

pub(super) fn frame(s: &Statement, active: bool, receipt: [u8; 16]) -> io::Result<Vec<u8>> {
    use serde_json::json;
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
        #[cfg(feature = "remote-login")]
        Desktop::RemoteOnly => return Err(denied()),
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
    if s.desktop == Desktop::Personal {
        review["binding"] = json!(s.binding()?);
        if let Channel::Launch { launch, .. } = s.channel {
            review["source"]["launch"] = json!(launch);
        }
    }
    if p.desktop_access == Some(DesktopAccess::LaunchWitness) {
        review["launch_application"] = json!("launchproof");
    } else if p.desktop_access == Some(DesktopAccess::Capture) {
        review["capture"] = json!("once");
    } else if let Some(access) = p.desktop_access {
        review["desktop_access"] = json!({"input": access.input(), "frames": access.frames()});
    }
    if let Some(access) = p.window_access {
        // Each scope requires a presenter that understands that particular right.
        let (scope, toggle) = match access {
            WindowAccess::CopyFromWindow => ("copy_from_window", None),
            WindowAccess::PasteToWindow => ("paste_to_window", None),
            WindowAccess::Demo(_) => ("demo_steps", None),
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
        if let Some(application) = s.window.and_then(|w| w.demo) {
            review[scope]["application"] = json!(application.raw());
        }
        if let WindowAccess::Demo(steps) = access {
            review["demo_target"] = json!({
                "recipe": steps.recipe.as_str(), "size": steps.size, "steps": steps.records(),
            });
        }
    }
    review.sort_all_objects();
    let mut frame = serde_json::to_vec(&review)?;
    frame.push(b'\n');
    if frame.len() > MAX_FRAME {
        return Err(denied());
    }
    Ok(frame)
}

impl Reply {
    fn request(channel: &UnixStream, s: &Statement, active: bool) -> io::Result<Self> {
        Self::send(channel, |receipt| frame(s, active, receipt))
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn trial_lines(
        channel: &UnixStream,
        shown: PresentedSessionNotice<'_>,
    ) -> io::Result<Self> {
        Self::send(channel, |receipt| {
            let mut bytes = serde_json::to_vec(&(receipt, shown.presented_lines()))?;
            bytes.push(b'\n');
            if bytes.len() > MAX_FRAME {
                return Err(denied());
            }
            Ok(bytes)
        })
    }

    fn send(
        mut channel: &UnixStream,
        encode: impl FnOnce([u8; 16]) -> io::Result<Vec<u8>>,
    ) -> io::Result<Self> {
        let mut receipt = [0; 16];
        if !quiet(channel)
            || rustix::rand::getrandom(&mut receipt, rustix::rand::GetRandomFlags::NONBLOCK)?
                != receipt.len()
        {
            return Err(denied());
        }
        let frame = encode(receipt)?;
        // Never block the Session loop on the presenter or repeat a partial request.
        if channel.write(&frame)? != frame.len() {
            return Err(denied());
        }
        Ok(Self {
            receipt,
            bytes: [0; 17],
            used: 0,
            gesture: Gesture::Waiting(monotonic_ms()),
        })
    }

    pub(crate) fn read(&mut self, mut channel: &UnixStream) -> io::Result<Option<u8>> {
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
        #[cfg(feature = "remote-login")]
        if self.grants.desktop == Desktop::RemoteOnly {
            return Err(denied());
        }
        // Checkpoint restoration preserves attempt numbers across Sessions.
        if self.started || self.console.is_some() {
            return Err(denied());
        }
        let console = Console {
            presenter: sophia_linux_peer::socket_peer_pidfd(console.as_fd())?,
            channel: console,
            keyboards: Vec::new(),
            keyboard_lost: false,
            abandoned: None,
            #[cfg(feature = "operator-trial")]
            trial_review: None,
        };
        if !console.available() {
            return Err(denied());
        }
        rustix::io::fcntl_setfd(&console.channel, rustix::io::FdFlags::CLOEXEC)?;
        console.channel.set_nonblocking(true)?;
        self.console = Some(console);
        Ok(())
    }

    pub(crate) fn requires_local_review(&self) -> bool {
        self.local_review
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn require_trial_review(&mut self, node: std::fs::File) -> io::Result<()> {
        if !self.is_disposable() || self.started || self.console.is_none() || self.local_review {
            return Err(denied());
        }
        super::checkpoint::keyboard_directory(&node)?;
        self.owner_keyboard_node = Some(node);
        self.local_review = true;
        Ok(())
    }

    /// Startup only. Selection requires independent trust from the launcher.
    /// A device's presence in the native inventory cannot establish that trust.
    pub(crate) fn select_owner_keyboard(
        &mut self,
        seat: SeatId,
        native_scanout: bool,
        inventory: &[sophia_backend_live::NativeLibinputDeviceRecord],
        resolve: impl FnOnce(&std::fs::File) -> Vec<DeviceId>,
    ) -> io::Result<()> {
        let selected = self
            .owner_keyboard_node
            .take()
            .filter(|_| native_scanout)
            .map(|node| resolve(&node))
            .ok_or_else(denied)?;
        self.bind_owner_keyboards(seat, &selected, inventory)?;
        if self.is_disposable() {
            return Ok(());
        }
        self.announce_owner_startup().inspect_err(|_| {
            for device in selected {
                self.owner_device_removed(device);
            }
        })?;
        self.report_assistant(AssistantStage::Ready);
        Ok(())
    }

    pub(crate) fn bind_owner_keyboards(
        &mut self,
        seat: SeatId,
        selected: &[DeviceId],
        inventory: &[sophia_backend_live::NativeLibinputDeviceRecord],
    ) -> io::Result<()> {
        let console = self.console.as_mut().ok_or_else(denied)?;
        if !seat.is_valid()
            || self.started
            || !self.local_review
            || !console.keyboards.is_empty()
            || console.keyboard_lost
        {
            return Err(denied());
        }
        console
            .keyboards
            .extend(review_keyboards(seat, selected, inventory));
        if console.keyboards.is_empty() {
            return Err(denied());
        }
        Ok(())
    }

    fn owner_keyboard(&self, seat: SeatId, device: DeviceId) -> bool {
        self.console
            .as_ref()
            .is_some_and(|c| c.keyboards.contains(&(seat, device)))
    }

    pub(crate) fn interrupt_for_input(&mut self, reason: AssistantStage) {
        if self.pending.is_some() || self.button_pending() || self.holder.is_some() {
            #[cfg(feature = "operator-trial")]
            if self.holder.is_some() {
                self.trial_cut = Some(AssistantStage::InputInterrupted);
            } else if self.reviewing_locally() {
                // A refused gesture has already named itself in review_key.
                self.note_trial_review(AssistantStage::InputInterrupted);
            }
            self.report_assistant(AssistantStage::InputInterrupted);
        }
        // Keep the status readable while the user moves the pointer.
        if !self.unavailable_notice() {
            self.cancel_button(reason);
        }
        self.interrupt_access();
    }

    pub(crate) fn owner_device_removed(&mut self, device: DeviceId) {
        if let Some(console) = &mut self.console
            && let Some(i) = console.keyboards.iter().position(|&(_, id)| id == device)
        {
            console.keyboards.swap_remove(i);
            console.keyboard_lost = true;
        }
    }

    /// The first reason stands: a refused gesture names itself before the cancel.
    #[cfg(feature = "operator-trial")]
    fn note_trial_review(&mut self, stage: AssistantStage) {
        if let Some(console) = &mut self.console {
            console.trial_review.get_or_insert(stage);
        }
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn take_trial_review(&mut self) -> Option<AssistantStage> {
        self.console.as_mut()?.trial_review.take()
    }

    /// One deadline sample decides the report and the trial's record.
    pub(super) fn review_ended(&mut self, expired: bool) {
        #[cfg(feature = "operator-trial")]
        if expired {
            self.note_trial_review(AssistantStage::Expired);
        }
        self.report_assistant(if expired {
            AssistantStage::Expired
        } else {
            AssistantStage::Cancelled
        });
    }

    pub(crate) fn reviewing_locally(&self) -> bool {
        self.local_review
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
        if !self.reviewing_locally() || !self.owner_keyboard(seat, device) {
            return false;
        }
        let Some(reply) = self.pending.as_mut().and_then(|p| p.reply.as_mut()) else {
            return false;
        };
        let result = u32::try_from(time_msec)
            .map_err(|_| AssistantStage::HoldStale)
            .and_then(|at| reply.gesture.advance(device, pressed, at, monotonic_ms()));
        #[cfg(feature = "operator-trial")]
        if let (Err(stage), Some(console)) = (&result, &mut self.console) {
            console.trial_review = Some(match stage {
                AssistantStage::HoldTooShort => AssistantStage::HoldTooShort,
                AssistantStage::HoldTooLong => AssistantStage::HoldTooLong,
                AssistantStage::HoldStale => AssistantStage::HoldStale,
                _ => AssistantStage::InputInterrupted,
            });
        }
        result.is_ok()
    }

    /// Dispatch an external challenge or advance the local signer exchange.
    pub(crate) fn admission_turn(
        &mut self,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        shown: Option<PresentedSessionNotice<'_>>,
        inspection: Option<OperatorInspectionSource>,
        proof: Option<(u64, Vec<u8>)>,
        dispatch: impl FnOnce(Challenge) -> io::Result<()>,
    ) -> io::Result<Option<OwnerEvent>> {
        if let Some(shown) = shown {
            if proof.is_some() {
                self.interrupt();
                return Err(denied());
            }
            return self.poll_owner(shown, inspection, lock, catalog);
        }
        if let Some((attempt, bytes)) = proof {
            self.submit_proof(attempt, &bytes)?;
        }
        if let Some(Progress::Challenge(challenge)) = self.poll(lock, catalog)? {
            dispatch(challenge).inspect_err(|_| self.interrupt())?;
        }
        Ok(None)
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
        let reviewing = self.button.is_some() && self.pending.is_some();
        self.observe(lock, catalog.generation);
        if reviewing && self.pending.is_none() {
            return Ok(None);
        }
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
        if self.button.is_some() && answer == b'D' {
            self.report_assistant(AssistantStage::Refused);
            self.interrupt();
            return Ok(None);
        }
        if let Some(indicator) = p.indicator.take() {
            if answer != b'V' {
                return Err(denied());
            }
            let streams = self.issue_visible(shown, &indicator, inspection, lock, catalog)?;
            self.report_assistant(AssistantStage::Granted);
            return Ok(Some(OwnerEvent::Granted(indicator, Box::new(streams))));
        }
        let decision = match answer {
            b'E' if p.statement.purpose == Purpose::Enroll => Decision::ConfirmEnrollment,
            b'A' if p.statement.purpose == Purpose::Admit => Decision::ApproveOnce,
            b'S' if p.statement.desktop == Desktop::Personal
                && p.statement.purpose == Purpose::Admit
                && matches!(reply.gesture, Gesture::Waiting(_)) =>
            {
                Decision::InvokeStandingAssistant
            }
            _ => return Err(denied()),
        };
        if self.local_review
            && decision != Decision::InvokeStandingAssistant
            && !matches!(reply.gesture, Gesture::Confirmed)
        {
            return Ok(None);
        }
        let approved = p.statement.clone();
        match self.finish_review(&approved, decision, lock, catalog)? {
            None => {
                self.report_assistant(AssistantStage::Enrolled);
                Ok(Some(OwnerEvent::Enrolled))
            }
            Some(indicator) => {
                self.pending.as_mut().ok_or_else(denied)?.indicator = Some(Box::new(indicator));
                self.report_assistant(AssistantStage::Approved);
                Ok(None)
            }
        }
    }
}
