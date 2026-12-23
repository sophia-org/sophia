//! One input or command grant held open until the caller names how it ends.
//! The driver never supplies the cause. Records are fixed by the fixture.
use super::super::*;
use super::Windows;
use crate::live_session::{operator_trial_display::pause, preempt_operator};

// Longer than the application's own one-second quiet period.
const QUIET: Duration = Duration::from_millis(1500);
// Leaves the rest of the ten-second lease for the cut.
const CHOICE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq)]
pub(in super::super) enum Cause {
    Pause,
    Motion,
    Revoke,
    Lock,
}

impl Cause {
    fn parse(code: u8) -> TrialResult<Self> {
        Ok(match code {
            1 => Self::Pause,
            2 => Self::Motion,
            3 => Self::Revoke,
            4 => Self::Lock,
            _ => return Err("unknown hold cause".into()),
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Motion => "motion",
            Self::Revoke => "revoke",
            Self::Lock => "lock",
        }
    }

    /// Only a local interruption leaves the enrollment able to ask again.
    fn renews(self) -> bool {
        matches!(self, Self::Pause | Self::Motion)
    }
}

pub(in super::super) fn requested() -> String {
    std::env::var("SOPHIA_TRIAL_HOLD").unwrap_or_default()
}

pub(in super::super) struct Hold {
    name: &'static str,
    applied: u64,
    commands: u8,
    cause: Option<Cause>,
    cut: bool,
    lock: bool,
    renewed: bool,
    quiet: Option<Instant>,
}

impl Hold {
    pub(in super::super) fn from_trial(bridge: &str) -> TrialResult<Option<Self>> {
        let (name, applied) = match (bridge, requested().as_str()) {
            ("hold", "key") => ("key", 1),
            ("hold", "drag") => ("drag", 3),
            // Nothing is applied. The first command is queued after the choice.
            ("invoke", "command") => ("command", 0),
            ("hold", _) => return Err("unknown hold".into()),
            (_, "") => return Ok(None),
            _ => return Err("a hold needs its own trial".into()),
        };
        Ok(Some(Self {
            name,
            applied,
            commands: 0,
            cause: None,
            cut: false,
            lock: false,
            renewed: false,
            quiet: None,
        }))
    }

    pub(in super::super) fn application(&self) -> &'static str {
        if self.name == "drag" {
            "--session-app=terminal=/windows-hold-drag"
        } else {
            "--session-app=terminal=/windows-hold-key"
        }
    }

    fn ended(&mut self, cause: Cause) {
        self.cut = true;
        self.lock = cause == Cause::Lock;
    }

    pub(in super::super) fn take_lock(&mut self) -> bool {
        std::mem::take(&mut self.lock)
    }

    /// True once the application has had time to see a late event.
    pub(in super::super) fn quiet(&self) -> bool {
        self.quiet.is_some_and(|end| Instant::now() >= end)
    }
}

impl Windows {
    fn outstanding(&self, seat: &AuthenticatedSeat, applied: u64) -> TrialResult {
        require(
            seat.needs_notice() && !self.revoked && !self.service.pending(),
            "no quiet live grant",
        )?;
        self.delivered(applied)
    }

    /// The next record is queued behind the held input and cannot commit.
    fn blocked(&self) -> bool {
        let applied = self.service.journal().1.count() - self.journal_start;
        !self.revoked && self.service.pending() && self.stop_after == Some(applied)
    }

    fn settle(&mut self, applied: u64) -> TrialResult {
        require(!self.service.pending(), "input survived the grant")?;
        self.delivered(applied)?;
        self.retire()?;
        self.revoked = false;
        self.stop_after = None;
        Ok(())
    }
}

/// Supplied local events, removal or a request for Session's own lock.
fn end_grant(seat: &mut AuthenticatedSeat, cause: Cause) -> TrialResult {
    match cause {
        Cause::Pause => {
            let mut held = Default::default();
            let mut events = vec![pause(256, true)];
            preempt_operator(Some(seat), &mut held, &mut events);
            require(events.is_empty() && held.len() == 1, "Pause escaped")?;
            events.push(pause(256, false));
            preempt_operator(None, &mut held, &mut events);
            require(
                events.is_empty() && held.is_empty(),
                "Pause release escaped",
            )?;
        }
        Cause::Motion => {
            let motion = frame::supplied_motion();
            let mut events = vec![motion.clone()];
            preempt_operator(Some(seat), &mut Default::default(), &mut events);
            require(events == [motion], "local motion swallowed")?;
        }
        Cause::Revoke => seat.remove(PRINCIPAL),
        // Session takes the seat on its next pass.
        Cause::Lock => (),
    }
    require(
        seat.needs_notice() == (cause == Cause::Lock),
        "cause did not end the grant",
    )?;
    Ok(())
}

impl Trial {
    /// Cut after the owner queues the command and before the WM can see it.
    pub(in super::super) fn hold_command(&mut self, seat: &mut AuthenticatedSeat) -> TrialResult {
        let hold = self.hold.as_mut().ok_or("missing hold")?;
        let cause = hold.cause.ok_or("command before the choice")?;
        if hold.renewed {
            hold.commands += 1;
            return Ok(());
        }
        require(seat.needs_notice() && !hold.cut, "command without a grant")?;
        end_grant(seat, cause)?;
        hold.ended(cause);
        Ok(())
    }

    pub(in super::super) fn hold_turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        scene: Option<DriverScene<'_>>,
    ) -> TrialResult {
        let hold = self.hold.as_mut().ok_or("missing hold")?;
        if self.phase == Phase::Active {
            require(console_connected(&self.console), "operator console closed")?;
            match self.replies.try_recv() {
                Ok(Reply::Held) => {
                    match &self.windows {
                        Some(windows) => windows.outstanding(seat, hold.applied)?,
                        None => require(seat.needs_notice(), "no live grant")?,
                    }
                    eprintln!(
                        "operator_trial hold=outstanding grant=1 held={} applied={}",
                        hold.name, hold.applied
                    );
                    self.events.try_send(Event::Held)?;
                }
                Ok(Reply::Cut(cause)) => {
                    require(hold.cause.replace(cause).is_none(), "second hold cause")?;
                    self.events.try_send(Event::Held)?;
                }
                Ok(Reply::Stop) => return self.hold_stopped(seat),
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                _ => return Err("operator disconnected".into()),
            }
        }
        let Some(windows) = &mut self.windows else {
            return Ok(());
        };
        if hold.cut && hold.cause == Some(Cause::Lock) {
            // A locked seat has no driver scene. Only retirement can proceed.
            require(
                scene.is_none() && !seat.needs_notice(),
                "grant survived lock",
            )?;
            windows.service.turn()?;
            return Ok(());
        }
        windows.turn(scene, seat, false, None, &self.change_request, &self.events)?;
        if let Some(cause) = hold.cause.filter(|_| !hold.cut && windows.blocked()) {
            end_grant(seat, cause)?;
            windows.revoked = true;
            hold.ended(cause);
        }
        Ok(())
    }

    fn hold_stopped(&mut self, seat: &mut AuthenticatedSeat) -> TrialResult {
        let hold = self.hold.as_mut().ok_or("missing hold")?;
        let windows = self.windows.as_mut();
        let cause = hold.cause.ok_or("grant ended without a cause")?;
        let again = if hold.renewed {
            require(seat.stop_current(), "second grant ended early")?;
            let applied = if let Some(windows) = windows {
                windows.settle(2)?;
                2
            } else {
                require(hold.commands == 1, "second command not queued once")?;
                1
            };
            eprintln!("operator_trial hold=renewed grant=2 applied={applied}");
            false
        } else {
            require(hold.cut && !seat.needs_notice(), "hold was not cut")?;
            if let Some(windows) = windows {
                windows.settle(hold.applied)?;
            } else {
                seat.command_budget = Some(1);
            }
            eprintln!(
                "operator_trial hold=ended grant=1 held={} applied={} cause={} pending=grant_ended",
                hold.name,
                hold.applied,
                cause.name()
            );
            cause.renews()
        };
        self.indicator.take();
        self.console.write_all(b"stopped\n")?;
        hold.quiet = Some(Instant::now() + QUIET);
        hold.renewed = again;
        self.events.try_send(Event::Stopped)?;
        if again || cause == Cause::Revoke {
            self.phase = Phase::Waiting;
            return Ok(());
        }
        self.hold_finished()
    }

    fn hold_finished(&mut self) -> TrialResult {
        self.windows.take();
        self.phase = Phase::Stopped;
        self.completed.try_send(End::Completed)?;
        Ok(())
    }

    /// True while the hold, not the ordinary admission path, owns this pass.
    pub(in super::super) fn hold_owns(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> TrialResult<bool> {
        let hold = self.hold.as_ref().ok_or("missing hold")?;
        if self.phase != Phase::Waiting || hold.quiet.is_none() {
            return Ok(self.phase == Phase::Active);
        }
        if !hold.quiet() {
            return Ok(true);
        }
        if hold.renewed {
            return Ok(false);
        }
        self.hold_refused(seat, lock, catalog)?;
        self.events.try_send(Event::Stopped)?;
        self.hold_finished()?;
        Ok(true)
    }

    /// The request that worked before the removal, then every way around it.
    fn hold_refused(
        &self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> TrialResult {
        require(
            !seat.needs_notice() && !seat.admission_pending() && !lock.holds_input(),
            "unexpected grant or lock",
        )?;
        let (worker, key) = self.agent.as_ref().ok_or("missing agent")?;
        let admit = match self.windows.as_ref().and_then(Windows::scope) {
            Some(window) => Request::Drive {
                principal: PRINCIPAL,
                lease_ms: 10_000,
                window,
            },
            None => request(PRINCIPAL),
        };
        let fresh = ssh_key::private::Ed25519Keypair::from_seed(&[44; 32])
            .public
            .0;
        require(fresh != *key, "replacement key is not fresh")?;
        let enroll = |principal, key| {
            let mut commands = catalog.clone();
            commands
                .commands
                .retain(|c| c.owner == ControlOwner::Policy && self.scope.contains(&c.name));
            Request::Enroll(policy(
                principal,
                None,
                self.window_access,
                key,
                commands,
                0,
                self.expires_unix,
            ))
        };
        for attempt in [
            admit,
            enroll(PRINCIPAL, *key),
            enroll(PRINCIPAL, fresh),
            enroll(Principal::ConfinedAgent(NonZeroU64::new(45).unwrap()), *key),
        ] {
            let peer = seat.protected_peer(worker.clone())?;
            require(
                seat.begin(attempt, peer, lock, catalog)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
                    && !seat.admission_pending()
                    && !seat.needs_notice(),
                "removed agent was not denied",
            )?;
        }
        eprintln!(
            "operator_trial hold=refused admission=denied reenroll=denied replacement=denied rename=denied"
        );
        Ok(())
    }
}

/// Run outside the owner loop. Every wait is bounded and fails closed.
pub(in super::super) fn serve(
    rx: &Receiver<Event>,
    replies: &SyncSender<Reply>,
    console: &UnixStream,
) -> TrialResult {
    let next = || rx.recv_timeout(Duration::from_secs(8));
    let Event::Launched(supervisor, mut wire, launch) = next()? else {
        return Err("missing hold agent".into());
    };
    let prove = |wire: &mut UnixStream| -> TrialResult {
        let Event::Challenge(ch) = next()? else {
            return Err("missing hold challenge".into());
        };
        answer(wire, Some(launch), &ch, replies)
    };
    prove(&mut wire)?;
    let mut again = true;
    let mut removed = false;
    for grant in 1..=2 {
        prove(&mut wire)?;
        deliver(&wire, next()?)?;
        let mut caller = choice::decision(console)?;
        if grant == 1 {
            require(read::<1>(&mut wire)? == [3], "nothing is held")?;
            replies.send(Reply::Held)?;
            require(matches!(next()?, Event::Held), "hold not confirmed")?;
            caller.set_read_timeout(Some(CHOICE))?;
            caller.write_all(&[1])?;
            let cause = Cause::parse(read::<1>(&mut caller)?[0])?;
            again = cause.renews();
            removed = cause == Cause::Revoke;
            // The owner learns the cause before the agent can queue its record.
            replies.send(Reply::Cut(cause))?;
            require(matches!(next()?, Event::Held), "choice not recorded")?;
            wire.write_all(&[4])?;
        } else {
            again = false;
        }
        require(read::<1>(&mut wire)? == [1], "missing agent completion")?;
        replies.send(Reply::Stop)?;
        require(
            matches!(next()?, Event::Stopped),
            "missing stop confirmation",
        )?;
        wire.write_all(&[2])?;
        if removed {
            // A dead process would be refused anyway. Keep it until the denials.
            require(matches!(next()?, Event::Stopped), "missing denials")?;
        }
        wire.write_all(&[u8::from(again)])?;
        if !again {
            break;
        }
    }
    require(!again, "hold did not finish")?;
    wait_success(*supervisor)?;
    if requested() == "command" {
        // The focus witness must still see one place after the quiet period.
        std::thread::sleep(QUIET);
        std::fs::write("/tmp/end-focus", [])?;
    }
    eprintln!("operator_trial stop=pass");
    Ok(())
}
