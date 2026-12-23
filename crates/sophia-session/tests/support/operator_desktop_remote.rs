//! The simulated console has its own lock, presenter and one-use seat.
//! The installed headless Session supplies only ordinary application frames.
use super::*;
use sophia_factotum::{client::SessionClient, operator::Proof};

// Shorter than the pending motion's two-second decision limit.
const EXPIRY_MS: u64 = 1500;

pub(super) fn expiry_trial() -> bool {
    std::env::var("SOPHIA_TRIAL_EXPIRE").as_deref() == Ok("1")
}

enum Step {
    Waiting,
    Enrolling,
    Confirm(Box<Statement>, TrialDecision),
    Arm(Box<remote::Review<'static>>, TrialDecision),
    Locked(Box<remote::Approval<'static>>),
    Verify(Box<remote::Attempt<'static>>),
}

pub(super) struct Entry {
    display: Option<TrialDisplay>,
    lock: SessionLockState,
    seat: Option<Box<AuthenticatedSeat>>,
    pam: Option<SessionClient>,
    windows: Option<(sophia_x_authority::XOffscreenWindows, u64)>,
    step: Option<Step>,
}

pub(super) struct Active {
    display: TrialDisplay,
    lock: SessionLockState,
    holder: remote::Offscreen<'static>,
    pub(super) disconnected: bool,
    pub(super) expiring: bool,
    stopped: bool,
    pub(super) generation: u64,
}

pub(super) fn verifier() -> TrialResult<(lock_authenticator::FactotumProcess, SessionClient)> {
    let timeout = Duration::from_secs(3);
    let config = SessionFactotum {
        agent: "/build/sophia-factotum".into(),
        user: "trial".into(),
        pam_helper: "/helper/pam".into(),
        pam_service: "sophia-remote".into(),
    };
    Ok(config.connect(timeout, Some(timeout))?)
}

impl Entry {
    pub(super) fn new(launches: &LaunchCoordinator, pam: SessionClient) -> TrialResult<Self> {
        Ok(Self {
            seat: Some(Box::new(AuthenticatedSeat::new(
                Desktop::Disposable,
                launches,
            )?)),
            display: Some(TrialDisplay::try_new()?),
            lock: SessionLockState::new(),
            pam: Some(pam),
            windows: None,
            step: Some(Step::Waiting),
        })
    }

    pub(super) fn attach(&mut self, broker: &sophia_x_authority::XServerFrontendRouteBroker) {
        // The isolated trial has no unlocked input phase or physical seat.
        let sender = broker.routed_input_sender();
        sender.set_synthetic_admitted(false);
        self.windows = Some((broker.offscreen_windows(), sender.control_epoch()));
    }

    pub(super) fn started(&self) -> bool {
        !matches!(self.step, Some(Step::Waiting))
    }

    pub(super) fn turn(
        &mut self,
        console: &UnixStream,
        catalog: &ControlCatalog,
        expires: u64,
        replies: &Receiver<Reply>,
        events: &SyncSender<Event>,
    ) -> TrialResult<Option<(frame::Reader, DesktopStreams)>> {
        let screen = self.display.as_mut().ok_or("console ended")?;
        let reply = match replies.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(e) => return Err(e.into()),
        };
        let lock = &mut self.lock;
        let next = match (self.step.take().ok_or("entry ended")?, reply) {
            (Step::Waiting, Some(Reply::Relay(facts))) => {
                let (peer, key) = *facts;
                let p = policy(
                    Principal::HumanDevice(NonZeroU64::new(42).unwrap()),
                    Some(DesktopAccess::InputAndFrames),
                    None,
                    key,
                    ControlCatalog {
                        generation: catalog.generation,
                        commands: vec![],
                    },
                    0,
                    expires,
                );
                self.seat
                    .as_mut()
                    .unwrap()
                    .begin(Request::Enroll(p), peer, lock, catalog)?;
                Step::Enrolling
            }
            (Step::Enrolling, answer @ (None | Some(Reply::Proof(..)))) => {
                let seat = self.seat.as_mut().unwrap();
                if let Some(Reply::Proof(attempt, armor)) = answer {
                    seat.submit_proof(attempt, &armor)?;
                }
                match seat.poll(lock, catalog)? {
                    Some(Progress::Challenge(ch)) => {
                        events.try_send(Event::Challenge(Box::new(ch)))?;
                        Step::Enrolling
                    }
                    Some(Progress::Verified(s)) => {
                        let shown = seat.present_on(screen)?.ok_or("enrollment not visible")?;
                        Step::Confirm(Box::new(s), TrialDecision::trial_lines(console, shown)?)
                    }
                    None => Step::Enrolling,
                }
            }
            (Step::Confirm(s, mut decision), None) => {
                let mut seat = self.seat.take().unwrap();
                let shown = seat.present_on(screen)?.ok_or("enrollment lost")?;
                match decision.read(console)? {
                    None => {
                        self.seat = Some(seat);
                        Step::Confirm(s, decision)
                    }
                    Some(b'E') => {
                        seat.settle_visible(shown, &s, Decision::ConfirmEnrollment, lock, catalog)?;
                        screen.set_notice(None)?;
                        let mut review = remote::Seat::Owned(seat).review_remote(
                            &s,
                            None,
                            lock,
                            if expiry_trial() { EXPIRY_MS } else { 10000 },
                            "trial".into(),
                            || {
                                self.pam
                                    .take()
                                    .ok_or_else(|| std::io::Error::other("PAM consumed"))
                            },
                        )?;
                        screen.set_notice(Some(review.notice()))?;
                        review.track(screen.presented().ok_or("review not visible")?)?;
                        let reply = TrialDecision::trial_lines(
                            console,
                            screen.presented().ok_or("review lost")?,
                        )?;
                        Step::Arm(Box::new(review), reply)
                    }
                    _ => return Err("enrollment refused".into()),
                }
            }
            (Step::Arm(review, mut decision), None) => {
                let shown = screen.presented().ok_or("review lost")?;
                match decision.read(console)? {
                    None => Step::Arm(review, decision),
                    Some(b'A') => {
                        let approval = review.confirm(lock, shown)?;
                        screen.set_notice(None)?;
                        lock.lock().map_err(|_| "cannot lock")?;
                        let cover = screen.lock(lock.cover_epoch().ok_or("missing epoch")?);
                        require(
                            lock.observe_covered(Some(cover.presented.epoch), true),
                            "uncovered",
                        )?;
                        events.try_send(Event::Enrolled)?;
                        Step::Locked(Box::new(approval))
                    }
                    _ => return Err("remote entry refused".into()),
                }
            }
            (Step::Locked(approval), Some(Reply::Relay(facts))) => {
                let (peer, _) = *facts;
                Step::Verify(Box::new(approval.begin(
                    peer,
                    lock,
                    screen.current_cover().ok_or("lock cover lost")?,
                    catalog,
                )?))
            }
            (Step::Verify(mut attempt), answer) => {
                require(console_connected(console), "owner lost")?;
                let response = match answer {
                    None => None,
                    Some(Reply::Proof(2, armor)) => Some(remote::Reply::Signature(Box::new(
                        Proof::new(&armor).ok_or("invalid proof")?,
                    ))),
                    Some(Reply::Pam(binding, secret)) => Some(remote::Reply::Pam(binding, secret)),
                    _ => return Err("unexpected remote reply".into()),
                };
                let cover = screen.current_cover().ok_or("lock cover lost")?;
                let submitting = matches!(response, Some(remote::Reply::Pam(..)));
                let event = attempt.turn(lock, Some(cover), catalog.generation, response)?;
                if submitting {
                    eprintln!("operator_trial remote_pam=submitted");
                }
                match event {
                    Some(remote::Event::Challenge(ch)) => {
                        require(
                            ch.agent.is_none() && ch.signer == remote::Signer::Human,
                            "unexpected recipient",
                        )?;
                        events.try_send(Event::Challenge(Box::new(Challenge {
                            statement: ch.statement,
                            nonce: ch.nonce,
                        })))?;
                    }
                    Some(remote::Event::Prompt(binding)) => {
                        events.try_send(Event::Prompt(binding))?
                    }
                    Some(remote::Event::Authenticated(notice)) => {
                        screen.set_notice(Some(notice))?;
                        let shown = screen.presented().ok_or("activity line missing")?;
                        let input = (
                            sophia_protocol::SeatId::from_raw(1),
                            sophia_protocol::DeviceId::from_raw(99),
                        );
                        let (mut holder, streams) =
                            attempt.open(lock, cover, catalog.generation, shown, input, None)?;
                        let (owner, epoch) = self.windows.take().ok_or("missing lock owner")?;
                        let ingress = holder.take_windows(owner, epoch)?;
                        let active = Active {
                            display: self.display.take().unwrap(),
                            lock: lock.clone(),
                            holder,
                            disconnected: false,
                            expiring: expiry_trial(),
                            stopped: false,
                            generation: catalog.generation,
                        };
                        eprintln!(
                            "operator_trial remote=active holder=human42 pam=fixture outputs={} heads={} console=locked",
                            cover.presented.outputs, cover.presented.heads
                        );
                        let reader = frame::Reader::locked(Box::new(active), ingress);
                        return Ok(Some((reader, streams.ok_or("no relay streams")?)));
                    }
                    None => (),
                }
                Step::Verify(attempt)
            }
            (waiting @ (Step::Waiting | Step::Locked(_)), None) => waiting,
            _ => return Err("out-of-order remote entry".into()),
        };
        self.step = Some(next);
        Ok(None)
    }
}

impl Active {
    pub(super) fn turn(
        &mut self,
        service: impl FnOnce(&mut DesktopControl) -> TrialResult,
    ) -> TrialResult {
        let cover = self.display.current_cover();
        if self.disconnected {
            self.stop();
            return Ok(());
        }
        let result = self
            .holder
            .turn(&self.lock, cover, self.generation, |control| {
                service(control).map_err(|e| std::io::Error::other(e.to_string()))
            });
        if let Err(error) = result {
            if self.holder.relay_live() {
                return Err(error.into());
            }
            self.disconnected = true;
            self.stop();
        }
        Ok(())
    }

    /// Leave the acknowledged motion pending. No local input or explicit stop.
    pub(super) fn wait_for_expiry(&mut self) -> TrialResult {
        let deadline = self.holder.lease_deadline();
        let cover = self.display.current_cover().ok_or("lost lock cover")?;
        let before = Instant::now();
        // The relay closes as soon as either stream ends. Sample it before the owner turn.
        require(self.holder.relay_live(), "relay lost before expiry")?;
        let service = self
            .holder
            .turn(&self.lock, Some(cover), self.generation, |_| Ok(()));
        if service.is_ok() {
            require(before < deadline, "remote service survived expiry")?;
            return Ok(());
        }
        require(before >= deadline, "remote holder failed before expiry")?;
        require(
            Instant::now() < deadline + Duration::from_millis(2000 - EXPIRY_MS),
            "remote closure could be a motion timeout",
        )?;
        require(self.lock.holds_input(), "expiry lost console lock")?;
        self.expiring = false;
        eprintln!("operator_trial remote=expired relay_live_at_deadline=true console=locked");
        Ok(())
    }

    pub(super) fn replace_display(&mut self, change: DisplayChange) -> TrialResult {
        let previous = self.display.current_cover().ok_or("missing initial lock")?;
        require(self.holder.relay_live(), "lost relay before display change")?;
        self.display.request.set(Some(change));
        require(
            self.display.presented().is_none() && self.display.request.get().is_none(),
            "display change did not retire activity",
        )?;
        let cover = self.display.current_cover();
        let next = self
            .holder
            .turn(&self.lock, cover, self.generation, |_| Ok(()));
        require(
            next.is_err()
                && self.lock.holds_input()
                && cover.is_some_and(|new| {
                    new.topology != previous.topology && new.presented == previous.presented
                }),
            "lock coverage or remote revocation failed on replacement",
        )?;
        eprintln!("operator_trial remote=interrupted console=locked");
        Ok(())
    }

    pub(super) fn preempt(
        &mut self,
        events: &mut Vec<sophia_protocol::InputEventPacket>,
    ) -> TrialResult {
        require(
            !self.disconnected && self.holder.relay_live(),
            "lost relay before takeover",
        )?;
        self.holder.preempt(&mut Default::default(), events);
        let next = self.holder.turn(
            &self.lock,
            self.display.current_cover(),
            self.generation,
            |_| Ok(()),
        );
        require(
            self.lock.holds_input() && next.is_err(),
            "remote service survived takeover",
        )?;
        eprintln!("operator_trial remote=interrupted console=locked");
        Ok(())
    }

    pub(super) fn stop(&mut self) -> bool {
        let drained = self.holder.stop();
        if drained && !self.stopped {
            self.stopped = true;
            if self.display.presented().is_some() {
                self.display
                    .set_notice(None)
                    .expect("remove trial indicator");
            }
            if self.lock.holds_input()
                && self
                    .display
                    .current_cover()
                    .is_some_and(|c| c.presented.heads == 4)
            {
                eprintln!("operator_trial remote=stopped console=locked");
            }
        }
        drained
    }
}
