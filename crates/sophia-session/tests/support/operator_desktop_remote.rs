//! The owner approves a one-use seat. The application runtime keeps the
//! physical view covered throughout verification and the remote stream.
use super::*;
use sophia_backend_live::{
    LiveLockedOffscreen, session_policy_presentation_fixture::SessionPolicyPresentationFixture,
};
use sophia_engine::HeadlessOutput;
use sophia_factotum::{client::SessionClient, operator::Proof};
use sophia_x_authority::XOffscreenWindows;
use std::sync::atomic::Ordering;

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
    Armed(Box<remote::Approval<'static>>),
}

pub(super) struct Entry {
    display: TrialDisplay,
    seat: Option<Box<AuthenticatedSeat>>,
    pam: Option<SessionClient>,
    windows: Option<XOffscreenWindows>,
    step: Option<Step>,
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
            display: TrialDisplay::try_new()?,
            pam: Some(pam),
            windows: None,
            step: Some(Step::Waiting),
        })
    }

    pub(super) fn attach(&mut self, broker: &sophia_x_authority::XServerFrontendRouteBroker) {
        self.windows = Some(broker.offscreen_windows());
    }

    pub(super) fn started(&self) -> bool {
        !matches!(self.step, Some(Step::Waiting))
    }

    pub(super) fn turn(
        &mut self,
        console: &UnixStream,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        expires: u64,
        replies: &Receiver<Reply>,
        events: &SyncSender<Event>,
    ) -> TrialResult {
        let screen = &mut self.display;
        let reply = match replies.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(e) => return Err(e.into()),
        };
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
                        Step::Armed(Box::new(approval))
                    }
                    _ => return Err("remote entry refused".into()),
                }
            }
            (Step::Waiting, None) => Step::Waiting,
            _ => return Err("out-of-order remote entry".into()),
        };
        self.step = Some(next);
        Ok(())
    }
}

pub(in crate::live_session) struct Armed {
    approval: Box<remote::Approval<'static>>,
    windows: XOffscreenWindows,
    client: Client,
}

struct Client {
    events: SyncSender<Event>,
    completed: SyncSender<End>,
    replies: Receiver<Reply>,
    console: UnixStream,
    interrupt: bool,
    change: Option<DisplayChange>,
}

impl Armed {
    pub(super) fn take(trial: &mut Trial) -> TrialResult<Option<Box<Self>>> {
        let Some(entry) = trial
            .locked
            .as_mut()
            .filter(|e| matches!(e.step, Some(Step::Armed(_))))
        else {
            return Ok(None);
        };
        let Some(Step::Armed(approval)) = entry.step.take() else {
            unreachable!()
        };
        let windows = entry.windows.take().ok_or("missing X owner")?;
        trial.locked = None;
        trial.phase = Phase::Stopped;
        Ok(Some(Box::new(Self {
            approval,
            windows,
            client: Client {
                events: trial.events.clone(),
                completed: trial.completed.clone(),
                replies: std::mem::replace(&mut trial.replies, sync_channel(0).1),
                console: trial.console.try_clone()?,
                interrupt: trial.stop_during == "drag",
                change: trial.display_change,
            },
        })))
    }

    pub(in crate::live_session) fn cover(
        self,
        cover: sophia_engine::SessionLockCover,
        input_epoch: u64,
        output: HeadlessOutput,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
    ) -> TrialResult<Box<Locked>> {
        let mut screen = Screen {
            target: SessionPolicyPresentationFixture::new(&[output]),
            output,
            topology: NonZeroU64::MIN,
        };
        require(
            screen.target.lock(runtime, scene, Some(cover))?,
            "cover refused",
        )?;
        screen.flip(runtime)?;
        Ok(Box::new(Locked {
            client: self.client,
            state: Some(State::Covering(self.approval)),
            windows: Some(self.windows),
            screen,
            input_epoch,
        }))
    }
}

struct Screen {
    target: SessionPolicyPresentationFixture,
    output: HeadlessOutput,
    topology: NonZeroU64,
}

impl Screen {
    fn flip(&mut self, runtime: &mut LiveProductionVisualRuntime) -> TrialResult {
        require(self.target.queued(self.output.id), "lock repaint deferred")?;
        self.target.simulate_submit(self.output.id);
        for head in 0..2 {
            self.target
                .simulate_head_completion(runtime, self.output.id, head);
        }
        Ok(())
    }

    fn coverage(&self, runtime: &LiveProductionVisualRuntime) -> TrialResult<remote::Cover> {
        let (owner, presented) = self
            .target
            .lock_coverage(runtime)
            .ok_or("offscreen lock lost")?;
        require(
            presented.heads == 2 && presented.outputs == 1,
            "incomplete mirrored cover",
        )?;
        Ok(remote::Cover {
            topology: self.topology,
            owner: owner.try_into()?,
            presented,
        })
    }

    fn clear(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
    ) -> TrialResult {
        if self.target.lock_coverage(runtime).is_some()
            && self.target.presented_notice(runtime).is_some()
        {
            self.target.notice(runtime, scene, None)?;
            self.flip(runtime)?;
        }
        require(
            self.target.presented_notice(runtime).is_none(),
            "activity survived stop",
        )?;
        Ok(())
    }
}

enum State {
    Covering(Box<remote::Approval<'static>>),
    Locked(Box<remote::Approval<'static>>),
    Verify(Box<remote::Attempt<'static>>),
    Presenting(
        Box<remote::Attempt<'static>>,
        sophia_backend_live::LiveSessionNotice,
    ),
    Active(Box<Active>),
    Closing(Box<Active>, bool),
}

struct Active {
    holder: remote::Offscreen<'static>,
    view: LiveLockedOffscreen,
    state: frame::State,
    dirty: bool,
    interrupted: bool,
    expired: bool,
    disconnected: bool,
}

pub(in crate::live_session) struct Locked {
    client: Client,
    state: Option<State>,
    windows: Option<XOffscreenWindows>,
    screen: Screen,
    input_epoch: u64,
}

pub(in crate::live_session) struct Turn<'a> {
    pub lock: &'a SessionLockState,
    pub catalog: &'a ControlCatalog,
    pub input: &'a FrontendInput,
    pub runtime: &'a mut LiveProductionVisualRuntime,
    pub scene: &'a mut LiveProductionCpuScene,
    pub routes: &'a AuthorityClientSurfaceRoutes,
    pub focus: &'a InputFocusState,
}

impl Locked {
    pub(in crate::live_session) fn presented(
        &self,
        runtime: &LiveProductionVisualRuntime,
    ) -> Option<sophia_engine::SessionLockEpoch> {
        Some(self.screen.coverage(runtime).ok()?.presented.epoch)
    }

    /// A production cycle can update application pixels without repainting the lock.
    pub(in crate::live_session) fn produced(&mut self) {
        if let Some(State::Active(active)) = &mut self.state {
            active.dirty = true;
        }
    }

    pub(in crate::live_session) fn advance_after_loss(&self) -> bool {
        matches!(&self.state, Some(State::Active(active)) if active.interrupted && active.state.busy.is_some())
    }

    pub(in crate::live_session) fn preempt(
        &mut self,
        held: &mut std::collections::BTreeSet<(DeviceId, u32)>,
        events: &mut Vec<sophia_protocol::InputEventPacket>,
    ) {
        if !events.is_empty() {
            match &mut self.state {
                Some(State::Active(active)) => active.holder.preempt(held, events),
                Some(State::Verify(attempt) | State::Presenting(attempt, _)) => {
                    attempt.preempt(held, events)
                }
                _ => (),
            }
            self.stop();
        }
    }

    pub(in crate::live_session) fn stop(&mut self) {
        self.state = match self.state.take() {
            Some(State::Active(mut active)) | Some(State::Closing(mut active, _)) => {
                active.holder.stop();
                Some(State::Closing(active, false))
            }
            _ => None,
        };
    }

    pub(in crate::live_session) fn turn(&mut self, mut ctx: Turn<'_>) -> TrialResult<bool> {
        if !matches!(self.state, None | Some(State::Closing(..)))
            && let Err(error) = self.progress(&mut ctx)
        {
            eprintln!("operator_trial status=failed reason={error}");
            self.stop();
        }
        // Cleanup is independent of the lost proof, owner channel and input epoch.
        let success = match &mut self.state {
            Some(State::Closing(active, ok)) => {
                if !active.holder.stop() {
                    if let Some(gate) = &active.state.busy {
                        gate.store(false, Ordering::Relaxed);
                    }
                    return Ok(false);
                }
                if let Some(gate) = &active.state.busy {
                    require(
                        !*ok && !gate.load(Ordering::Relaxed)
                            && ctx.lock.holds_input()
                            && self.screen.target.lock_coverage(ctx.runtime).is_none()
                            && ctx.input.frontend_sender().control_epoch() != self.input_epoch,
                        "cleanup fault was not exercised",
                    )?;
                    eprintln!(
                        "operator_trial remote_cleanup=pass release=retried cover=lost epoch=advanced"
                    );
                }
                *ok
            }
            None => false,
            _ => return Ok(false),
        };
        let cleared = self.screen.clear(ctx.runtime, ctx.scene);
        if success && cleared.is_ok() && self.covered(&ctx).is_ok() {
            let Some(State::Closing(active, _)) = self.state.take() else {
                unreachable!()
            };
            active
                .state
                .finish(self.client.interrupt, self.client.change)?;
            eprintln!("operator_trial remote=stopped console=locked");
            self.client.events.try_send(Event::Stopped)?;
            self.client.completed.try_send(End::Completed)?;
        } else {
            self.client.completed.try_send(End::Refused)?;
        }
        Ok(true)
    }

    fn covered(&self, ctx: &Turn<'_>) -> TrialResult<remote::Cover> {
        let cover = self.screen.coverage(ctx.runtime)?;
        let sender = ctx.input.frontend_sender();
        require(
            matches!(ctx.lock.phase(), crate::session_lock::SessionLockPhase::Locked { epoch, attempt: None }
                if epoch == cover.presented.epoch)
                && !sender.synthetic_admitted()
                && sender.control_epoch() == self.input_epoch
                && sender.applied_control_epoch() == self.input_epoch,
            "lock or X epoch lost",
        )?;
        Ok(cover)
    }

    fn progress(&mut self, ctx: &mut Turn<'_>) -> TrialResult {
        require(console_connected(&self.client.console), "owner lost")?;
        if matches!(self.state, Some(State::Covering(_))) {
            if matches!(
                ctx.lock.phase(),
                crate::session_lock::SessionLockPhase::Locked { .. }
            ) {
                self.covered(ctx)?;
                let Some(State::Covering(approval)) = self.state.take() else {
                    unreachable!()
                };
                self.client.events.try_send(Event::Enrolled)?;
                self.state = Some(State::Locked(approval));
                eprintln!(
                    "operator_trial remote_cover=pass runtime=session input_epoch=applied ordinary_injection=closed"
                );
            }
            return Ok(());
        }
        let cover = self.covered(ctx)?;
        let reply = match self.client.replies.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(e) => return Err(e.into()),
        };
        if let Some(State::Active(active)) = &mut self.state {
            let Some(reply) = reply else {
                return active.turn(ctx, &mut self.screen, &self.client, cover);
            };
            let line = match reply {
                Reply::Stop if !active.disconnected => "stopped",
                Reply::Disconnected if active.disconnected => "disconnected",
                _ => return Err("unexpected relay exit".into()),
            };
            require(
                !expiry_trial() || active.expired,
                "peer ended before expiry",
            )?;
            active.holder.stop();
            writeln!(self.client.console, "{line}")?;
            eprintln!("operator_trial status={line}");
            let Some(State::Active(active)) = self.state.take() else {
                unreachable!()
            };
            self.state = Some(State::Closing(active, true));
            return Ok(());
        }
        let state = self.state.take().ok_or("missing owner state")?;
        let next = match (state, reply) {
            (State::Locked(approval), Some(Reply::Relay(facts))) => {
                let (peer, _) = *facts;
                State::Verify(Box::new(approval.begin(
                    peer,
                    ctx.lock,
                    cover,
                    ctx.catalog,
                )?))
            }
            (State::Locked(approval), None) => State::Locked(approval),
            (State::Verify(mut attempt), answer) => {
                let response = match answer {
                    None => None,
                    Some(Reply::Proof(2, armor)) => Some(remote::Reply::Signature(Box::new(
                        Proof::new(&armor).ok_or("invalid proof")?,
                    ))),
                    Some(Reply::Pam(binding, secret)) => Some(remote::Reply::Pam(binding, secret)),
                    _ => return Err("unexpected remote reply".into()),
                };
                let submitting = matches!(response, Some(remote::Reply::Pam(..)));
                let event =
                    attempt.turn(ctx.lock, Some(cover), ctx.catalog.generation, response)?;
                if submitting {
                    eprintln!("operator_trial remote_pam=submitted");
                }
                match event {
                    Some(remote::Event::Challenge(ch)) => {
                        require(
                            ch.agent.is_none() && ch.signer == remote::Signer::Human,
                            "unexpected recipient",
                        )?;
                        self.client
                            .events
                            .try_send(Event::Challenge(Box::new(Challenge {
                                statement: ch.statement,
                                nonce: ch.nonce,
                            })))?;
                    }
                    Some(remote::Event::Prompt(binding)) => {
                        self.client.events.try_send(Event::Prompt(binding))?
                    }

                    Some(remote::Event::Authenticated(notice)) => {
                        let target = &mut self.screen;
                        target
                            .target
                            .notice(ctx.runtime, ctx.scene, Some(notice.clone()))?;
                        require(
                            target.target.queued(target.output.id),
                            "activity repaint deferred",
                        )?;
                        target.target.simulate_submit(target.output.id);
                        target
                            .target
                            .simulate_head_completion(ctx.runtime, target.output.id, 0);
                        require(
                            target.target.presented_notice(ctx.runtime).is_none(),
                            "one mirror approved activity",
                        )?;
                        self.state = Some(State::Presenting(attempt, notice));
                        return Ok(());
                    }
                    None => (),
                }
                State::Verify(attempt)
            }
            (State::Presenting(mut attempt, notice), None) => {
                attempt.turn(ctx.lock, Some(cover), ctx.catalog.generation, None)?;
                let target = &mut self.screen;
                target
                    .target
                    .simulate_head_completion(ctx.runtime, target.output.id, 1);
                let view = target
                    .target
                    .begin_locked_offscreen(
                        ctx.runtime,
                        &notice,
                        cover.owner.get(),
                        cover.presented,
                    )
                    .ok_or("wrong offscreen cover")?;
                let shown = target
                    .target
                    .presented_notice(ctx.runtime)
                    .ok_or("activity line missing")?;
                let input = (SeatId::from_raw(1), DeviceId::from_raw(99));
                let (mut holder, streams) =
                    attempt.open(ctx.lock, cover, ctx.catalog.generation, shown, input, None)?;
                let windows = self.windows.take().ok_or("missing lock owner")?;
                let ingress = holder.take_windows(windows, self.input_epoch)?;
                let mut state = frame::State::new(
                    NonZeroU64::MIN,
                    DesktopAccess::InputAndFrames,
                    Some(ingress),
                );
                if self.client.interrupt
                    && !expiry_trial()
                    && self.client.change.is_none()
                    && std::path::Path::new("/probe/cleanup-busy").is_file()
                {
                    state.busy = Some(Arc::default());
                }
                self.client.console.write_all(b"active\n")?;
                self.client
                    .events
                    .try_send(Event::Desktop(streams.ok_or("missing relay streams")?))?;
                eprintln!(
                    "operator_trial remote=active holder=human42 pam=fixture outputs={} heads={} console=locked",
                    cover.presented.outputs, cover.presented.heads
                );
                State::Active(Box::new(Active {
                    holder,
                    view,
                    state,
                    dirty: true,
                    interrupted: false,
                    expired: false,
                    disconnected: false,
                }))
            }
            _ => return Err("out-of-order remote entry".into()),
        };
        self.state = Some(next);
        Ok(())
    }
}

impl Active {
    fn turn(
        &mut self,
        ctx: &mut Turn<'_>,
        screen: &mut Screen,
        client: &Client,
        cover: remote::Cover,
    ) -> TrialResult {
        let generation = ctx.catalog.generation;
        if self.disconnected || self.expired || (self.interrupted && !expiry_trial()) {
            self.holder.stop();
            return Ok(());
        }
        if self.interrupted {
            let deadline = self.holder.lease_deadline();
            let before = Instant::now();
            // Expiry closes the streams, which can end the relay inside turn.
            require(self.holder.relay_live(), "relay lost before expiry")?;
            let result = self
                .holder
                .turn(ctx.lock, Some(cover), generation, |_| Ok(()));
            let after = Instant::now();
            let Err(error) = result else {
                require(before < deadline, "remote service survived expiry")?;
                return Ok(());
            };
            // The turn can cross the deadline at either the holder or the input
            // lease. An unrelated refusal is never evidence of expiry.
            require(
                error.kind() == std::io::ErrorKind::TimedOut && after >= deadline,
                "remote holder ended without lease expiry",
            )?;
            require(
                after < deadline + Duration::from_millis(2000 - EXPIRY_MS),
                "remote closure could be a motion timeout",
            )?;
            self.expired = true;
            eprintln!("operator_trial remote=expired relay_live_at_deadline=true console=locked");
            return Ok(());
        }
        let lock = ctx.lock;
        let result = self.holder.turn(lock, Some(cover), generation, |control| {
            let frame = if self.dirty {
                use sophia_backend_live::LiveLockedOffscreenRefusal::{Ended, Unavailable};
                match screen
                    .target
                    .compose_locked_offscreen(ctx.runtime, ctx.scene, &mut self.view)
                {
                    Ok(view) => {
                        self.dirty = false;
                        Some(view)
                    }
                    Err(Unavailable(_)) => {
                        control.pump()?;
                        return Ok(false);
                    }
                    Err(Ended) => return Err(std::io::Error::other("offscreen view ended")),
                }
            } else {
                None
            };
            self.state
                .offscreen(control, ctx, cover.topology, frame, client.interrupt)
                .map_err(|e| std::io::Error::other(e.to_string()))
        });
        self.interrupted = match result {
            Ok(flag) => flag,
            Err(e) if self.holder.relay_live() => return Err(e.into()),
            Err(_) => {
                self.disconnected = true;
                return Ok(());
            }
        };
        if !self.interrupted || expiry_trial() {
            return Ok(());
        }
        require(self.holder.relay_live(), "lost relay before interruption")?;
        if let Some(gate) = &self.state.busy {
            gate.store(true, Ordering::Relaxed);
            screen.target = SessionPolicyPresentationFixture::new(&[screen.output]);
            return Ok(());
        }
        if let Some(change) = client.change {
            screen.target.replace_notice_outputs(
                ctx.runtime,
                ctx.scene,
                &[screen.output],
                matches!(change, DisplayChange::Suspend),
            )?;
            screen.topology = screen.topology.checked_add(1).ok_or("epoch exhausted")?;
            require(
                screen.target.presented_notice(ctx.runtime).is_none()
                    && screen.coverage(ctx.runtime)?.presented == cover.presented,
                "cover lost on replacement",
            )?;
        } else {
            let motion = frame::supplied_motion();
            let mut events = vec![motion.clone()];
            self.holder.preempt(&mut Default::default(), &mut events);
            require(events == [motion], "lock motion swallowed")?;
        }
        let next = self.holder.turn(
            ctx.lock,
            Some(screen.coverage(ctx.runtime)?),
            generation,
            |_| Ok(()),
        );
        require(
            next.is_err() && ctx.lock.holds_input(),
            "remote survived interruption",
        )?;
        eprintln!("operator_trial remote=interrupted console=locked");
        Ok(())
    }
}
