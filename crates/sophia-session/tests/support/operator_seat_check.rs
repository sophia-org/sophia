//! One confined application on a supervised disposable login. Only the post-PAM
//! supervisor owns the approval socket. There is no listener or enrollment store.
use super::*;
use crate::diagnostics::assistant::Stage;
use sophia_9p_authority::driver::Outcome;

struct Seat {
    trial: Trial,
    keyboard: Option<std::fs::File>,
    applied: u64,
    lock: bool,
    requested: bool,
    deadline: Option<Instant>,
    ended: Option<Instant>,
}

impl OperatorHost for Seat {
    fn validate(&self, c: &PersistentXtermSessionConfig) -> TrialResult {
        require(
            c.native_scanout
                && c.input_seat.as_deref() == Some("seat0")
                && !c.admit_xtest
                && c.factotum.is_some()
                && c.lock_provider.is_none()
                && c.namespace_profile == sophia_protocol::NamespaceProfile::Confined
                && c.control_access != sophia_config::DesktopControlAccess::HostAdmin
                && c.inspection_access != sophia_config::DesktopInspectionAccess::HostAdmin
                && c.max_runtime.is_some_and(|d| d <= Duration::from_secs(90)),
            "unsafe test seat",
        )?;
        Ok(())
    }

    fn connect(
        &mut self,
        launches: &mut LaunchCoordinator,
        namespace: sophia_protocol::NamespaceId,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        wake: sophia_wake::Notifier,
        bubblewrap: &std::path::Path,
    ) -> TrialResult<AuthenticatedSeat> {
        let mut seat = self
            .trial
            .connect(launches, namespace, registry, wake, bubblewrap)?;
        seat.require_trial_review(self.keyboard.take().ok_or("missing pinned keyboard")?)?;
        self.trial.windows.as_mut().ok_or("missing driver")?.single = true;
        Ok(seat)
    }

    fn window_driver(&mut self) -> Option<&mut sophia_9p_authority::driver::DriverService> {
        self.trial.window_driver()
    }

    fn attach_x(&mut self, broker: &sophia_x_authority::XServerFrontendRouteBroker) {
        self.trial.attach_x(broker);
    }

    fn service(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    ) {
        if matches!(self.trial.phase, Phase::Waiting | Phase::Proving) {
            self.trial.service(seat, lock, catalog, public, shown);
        }
    }

    fn take_trial_lock(&mut self) -> bool {
        self.lock
            && self.deadline.is_some()
            && self.trial.phase == Phase::Active
            && !std::mem::replace(&mut self.requested, true)
    }

    fn window_turn(&mut self, seat: &mut AuthenticatedSeat, scene: Option<DriverScene<'_>>) {
        // Tell the supervisor why a review ended, by fixed name only.
        if let Some(stage) = seat.trial_review.take() {
            let name = match stage {
                Stage::HoldTooShort => "hold-too-short",
                Stage::HoldTooLong => "hold-too-long",
                Stage::HoldStale => "hold-stale",
                Stage::Expired => "expired",
                _ => "input-interrupted",
            };
            let _ = writeln!(self.trial.console, "review {name}");
        }
        if self.trial.phase == Phase::Stopped {
            self.ended.get_or_insert_with(Instant::now);
        } else if let Err(e) = self.turn(seat, scene) {
            self.trial.failed(seat, e);
        }
    }

    // The run limit now leaves room for a person's approvals. Leave time to
    // unlock and to sample the released witness, then log out.
    fn disposable_complete(&self) -> bool {
        self.ended
            .is_some_and(|ended| ended.elapsed() >= Duration::from_secs(12))
    }
}

impl Seat {
    fn turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        scene: Option<DriverScene<'_>>,
    ) -> TrialResult {
        let t = &mut self.trial;
        let w = t.windows.as_mut().ok_or("missing driver")?;
        if let Some(target) = w.target()
            && (seat.needs_notice() || !self.requested)
        {
            require(
                scene.as_ref().and_then(|s| s.only_window(w.service.seat())) == Some(target),
                "lost exclusive window presentation",
            )?;
        }
        if let Some(deadline) = self.deadline {
            require(console_connected(&t.console), "lost supervisor")?;
            if Instant::now() >= deadline {
                t.console.write_all(b"expired\n")?;
                return Err("expired before interruption".into());
            }
            if seat.needs_notice() {
                return Ok(());
            }
            require(
                matches!(
                    (self.lock, scene.is_some(), &seat.trial_cut),
                    (true, false, Some(Stage::SeatChanged))
                        | (false, true, Some(Stage::InputInterrupted))
                ),
                "wrong interruption",
            )?;
            w.service.turn()?;
            if w.service.pending() {
                return Ok(());
            }
            require(
                w.cancellation() == Some(Outcome::GrantEnded) && w.service.deadline().is_none(),
                "pending input survived",
            )?;
            w.revoked = true;
            w.delivered(self.applied)?;
            w.retire()?;
            t.indicator.take();
            t.console.write_all(if self.lock {
                b"locked\n"
            } else {
                b"interrupted\n"
            })?;
            t.phase = Phase::Stopped;
            t.completed.try_send(End::Completed)?;
            return Ok(());
        }
        let Some(scene) = scene.filter(|s| s.head.frame_completed) else {
            require(w.scope().is_none(), "lost native presentation")?;
            return Ok(());
        };
        w.composed(std::slice::from_ref(scene.head));
        w.turn(Some(scene), seat, false, None, &t.change_request, &t.events)?;
        if t.phase == Phase::Active
            && w.service.pending()
            && w.service.journal().1.count() == self.applied as usize
        {
            require(seat.needs_notice(), "grant ended before queued record")?;
            w.delivered(self.applied)?;
            self.deadline = Some(w.service.deadline().ok_or("missing pending deadline")?);
            t.console.write_all(b"pending\n")?;
        }
        Ok(())
    }
}

fn serve(events: Receiver<Event>, replies: SyncSender<Reply>) -> TrialResult {
    // Longer than one 30 s approval, so a person can give each F12 hold.
    let next = || events.recv_timeout(Duration::from_secs(40));
    let Event::Launched(supervisor, mut wire, launch) = next()? else {
        return Err("missing agent".into());
    };
    for _ in 0..2 {
        let Event::Challenge(ch) = next()? else {
            return Err("missing challenge".into());
        };
        answer(&mut wire, Some(launch), &ch, &replies)?;
    }
    deliver(&wire, next()?)?;
    require(read::<1>(&mut wire)? == [3], "input not held")?;
    wire.write_all(&[4])?;
    require(read::<1>(&mut wire)? == [1], "missing stop")?;
    wire.write_all(&[2, 0])?;
    wait_success(*supervisor)?;
    Ok(())
}

pub(super) fn run(console: UnixStream) -> TrialResult {
    let peer = rustix::net::sockopt::socket_peercred(&console)?;
    require(
        !rustix::process::getuid().is_root()
            && rustix::process::geteuid() == rustix::process::getuid()
            && peer.uid.is_root()
            && Some(peer.pid) == rustix::process::getppid(),
        "requires the login supervisor",
    )?;
    let mut tag = [0];
    let mut rights = sophia_linux_peer::receive_rights(console.as_fd(), &mut tag)?;
    require(
        tag == *b"K" && rights.bytes == 1 && rights.count == 1,
        "missing keyboard handoff",
    )?;
    let applied = match hold::requested().as_str() {
        "key" => 1,
        "drag" => 3,
        _ => return Err("unknown hold".into()),
    };
    let (events, rx) = sync_channel(4);
    let (tx, replies) = sync_channel(2);
    let (completed, stopped) = sync_channel(1);
    let trial = Trial {
        handoff: None,
        bridge: "hold".into(),
        renewals: 0,
        single_surface: true,
        clients: None,
        followup: None,
        capture_target: None,
        enrolled: false,
        console,
        indicator: None,
        agent: None,
        writer: None,
        scope: vec![],
        expires_unix: std::env::var("TRIAL_EXPIRES")?.parse()?,
        events,
        completed,
        replies,
        wake: None,
        phase: Phase::Waiting,
        windows: None,
        hold: None,
        window_access: Some(WindowAccess::Input),
        desktop: None,
        edit: false,
        reader: None,
        remote_pam: None,
        locked: None,
        application: None,
        ingress: None,
        stop_during: String::new(),
        display_change: None,
        change_request: Default::default(),
        native: false,
    };
    let host = Seat {
        trial,
        keyboard: rights.descriptors[0].take().map(std::fs::File::from),
        applied,
        requested: false,
        lock: std::env::var("SEAT_CAUSE")? == "lock",
        deadline: None,
        ended: None,
    };
    let args = [
        "--session-mode=normal",
        "--display=:89",
        "--native-scanout",
        "--input-seat=seat0",
        "--namespace-profile=confined",
        "--desktop-profile=/opt/sophia-window-trial/desktop.kdl",
        "--wm-interface=sophia_wm_v1",
        "--wm-transport=9p2000.L",
        "--wm-process=/opt/sophia-window-trial/wm",
        "--factotum-agent=/opt/sophia-window-trial/sophia-factotum",
        "--factotum-pam-helper=/opt/sophia-window-trial/sophia-factotum-pam",
        "--session-app=witness=/opt/sophia-window-trial/seat-witness",
        "--session-start=witness",
        "--max-runtime-ms=90000",
    ]
    .map(String::from);
    let worker = std::thread::spawn(move || serve(rx, tx).map_err(|e| e.to_string()));
    let result = run_session(
        &args,
        &mut crate::diagnostics::SessionRunStage::Startup,
        SessionEntry::Local(Some(Box::new(host))),
        |bubblewrap| {
            LiveMetadataBroker::start_executable(
                std::path::Path::new("/opt/sophia-window-trial/sophia"),
                bubblewrap,
            )
        },
    );
    let outcome = worker.join().map_err(|_| "driver panic")?;
    result?;
    outcome?;
    require(
        matches!(stopped.try_recv(), Ok(End::Completed)),
        "missing cancellation",
    )?;
    Ok(())
}
