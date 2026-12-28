//! Standalone signer and supervised requester with disposable policy roots.
//! Only the display, keyboard and WM catalog here are supplied.
use super::*;
use crate::live_session::assistant::Agent as RegisteredAgent;
use rustix::{
    fs::{Mode, OFlags, open},
    net::{AddressFamily, SocketFlags, SocketType, socketpair},
};
use sha2::{Digest, Sha256};
use std::{
    os::fd::{AsFd, OwnedFd},
    process::Command,
};

const PROGRAM: &str = "/assistant";

#[test]
#[ignore = "requires SOPHIA_ASSISTANT_SIGNER_PEER and SOPHIA_ASSISTANT_REQUESTER_PEER"]
fn registered_executables() {
    run_launcher("registered_launcher");
}

fn run_launcher(launcher: &str) {
    let module = module_path!().split_once("::").unwrap().1;
    let mut sandbox = Command::new("/usr/bin/timeout");
    let focus = matches!(
        launcher,
        "manager::focus_manager" | "manager::withdrawal_manager" | "manager::takeover_manager"
    );
    // Three reviews of the focus agent run out, at 30 seconds each.
    let limit = if focus { "180s" } else { "55s" };
    sandbox.args([limit, "/usr/bin/bwrap"]);
    if launcher.starts_with("manager::") {
        sandbox.args(["--cap-add", "CAP_SYS_ADMIN"]);
    }
    let requester = match launcher {
        "manager::action_manager" => "SOPHIA_ASSISTANT_ACTION_PEER",
        "manager::takeover_manager" => "SOPHIA_ASSISTANT_TAKEOVER_PEER",
        "manager::demo_manager" => "SOPHIA_ASSISTANT_DEMO_PEER",
        _ if focus => "SOPHIA_ASSISTANT_FOCUS_PEER",
        _ => "SOPHIA_ASSISTANT_REQUESTER_PEER",
    };
    let result = sandbox
        .args([
            "--cap-add",
            "CAP_SETFCAP",
            "--die-with-parent",
            "--unshare-all",
            "--uid",
            "0",
            "--gid",
            "0",
            "--clearenv",
            "--perms",
            "0755",
            "--tmpfs",
            "/",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib",
            "/lib64",
            "--ro-bind",
            "/etc/ld.so.cache",
            "/etc/ld.so.cache",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--perms",
            "0700",
            "--tmpfs",
            "/tmp",
            "--chdir",
            "/tmp",
            "--ro-bind",
            &std::env::var("SOPHIA_ASSISTANT_SIGNER_PEER").unwrap(),
            isolated::BINARY,
            "--ro-bind",
            &std::env::var(requester).unwrap(),
            PROGRAM,
            "--setenv",
            "TEST_SIGNER",
            "1",
            "--ro-bind",
        ])
        .arg(std::env::current_exe().unwrap())
        .args([
            "/test",
            "/test",
            "--ignored",
            &format!("{module}::{launcher}"),
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

#[path = "operator_registered_demo.rs"]
mod demo;
#[cfg(feature = "assistant-login")]
#[path = "operator_manager.rs"]
mod manager;

fn pair() -> (OwnedFd, OwnedFd) {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap()
}

#[test]
#[ignore = "private registered launcher in a disposable root"]
fn registered_launcher() {
    let (policies, receipts) = presenter::roots();
    let scope = checkpoint_scope(Desktop::Personal);
    let public = isolated::provision();
    let source = EnrollmentSource::Launch {
        principal: 77,
        namespace: 2,
        audience: 2,
    };
    let mut hash = Sha256::new();
    io::copy(&mut File::open(PROGRAM).unwrap(), &mut hash).unwrap();
    let digest = hash.finalize().into();
    let registration = |path: &str, sha256| AssistantRegistration {
        agent: NonZeroU64::new(77).unwrap(),
        source,
        program: path.into(),
        sha256,
    };
    std::os::unix::fs::symlink(PROGRAM, "alias").unwrap();
    let principal = Principal::ConfinedAgent(NonZeroU64::new(77).unwrap());
    for resumed in [false, true] {
        let (mut owner, file) = if resumed {
            scope.resume(&policies, &receipts)
        } else {
            scope.create(&policies, &receipts)
        }
        .unwrap();
        let restored = if resumed {
            Some(owner.restored_policy(principal, source).unwrap())
        } else {
            let mut selected = selection::selection(public);
            selected["consent"] = serde_json::json!("AlwaysAllowWhileUnlocked");
            let json = serde_json::to_vec(&selected).unwrap();
            owner.select_assistant(selection::stored(&json)).unwrap();
            None
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        for invalid in [
            registration("/tmp/alias", digest),
            registration(PROGRAM, [0; 32]),
        ] {
            let (control, other) = pair();
            assert!(
                owner
                    .attach_registered_assistant(invalid, control, deadline)
                    .is_err()
            );
            assert_eq!(
                sophia_linux_peer::recv_plain(other.as_fd(), &mut [0; 1], false).unwrap(),
                0
            );
        }
        let (control, child) = pair();
        let mut process = isolated::spawn(false, child);
        let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let (login, mut parent) = owner
            .prepare_login(
                file,
                node.into(),
                registration(PROGRAM, digest),
                control,
                deadline,
            )
            .unwrap();
        let (stopped, signal) = UnixStream::pair().unwrap();
        let worker = std::thread::spawn(move || {
            let startup = parent.start(deadline).unwrap();
            assert_eq!(startup.last_attempt, if resumed { 3 } else { 0 });
            if let Some((prior, _)) = restored {
                assert!(prior.consent == AssistantConsent::AskEveryTime);
                assert!(
                    parent
                        .invoke(10_000, Decision::InvokeStandingAssistant, deadline)
                        .is_err()
                );
                // A stale invocation spends the instruction but never reaches
                // the requester. Catalog approval needs its own operation.
                let short = Instant::now() + Duration::from_millis(500);
                assert!(
                    parent
                        .invoke(10_000, Decision::ApproveOnce, short)
                        .unwrap()
                        .is_none()
                );
                let s = parent
                    .enroll(SignerInstruction::ReapproveCatalog, deadline)
                    .unwrap()
                    .unwrap();
                assert_eq!(s.attempt, 4);
                assert_eq!(s.policy.commands.generation, 6);
            } else {
                assert!(
                    parent
                        .invoke(10_000, Decision::ApproveOnce, deadline)
                        .is_err()
                );
                let s = parent
                    .enroll(SignerInstruction::Enroll, deadline)
                    .unwrap()
                    .unwrap();
                assert!(s.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked);
                let active = parent
                    .invoke(10_000, Decision::InvokeStandingAssistant, deadline)
                    .unwrap()
                    .unwrap();
                assert!(active.channel == s.channel);
                // Fixture barrier only. No second intent until stop has finished.
                assert_eq!(read::<1>(&mut bounded(stopped)), *b"!");
                // The presenter has not learned about withdrawal yet. Session
                // must spend this instruction without spending attempt 3.
                let short = Instant::now() + Duration::from_millis(500);
                assert!(
                    parent
                        .invoke(10_000, Decision::InvokeStandingAssistant, short)
                        .unwrap()
                        .is_none()
                );
            }
            let active = parent
                .invoke(10_000, Decision::ApproveOnce, deadline)
                .unwrap()
                .unwrap();
            assert!(active.policy.consent == AssistantConsent::AskEveryTime);
            assert_eq!(active.attempt, if resumed { 5 } else { 3 });
            assert!(
                parent
                    .invoke(10_000, Decision::InvokeStandingAssistant, deadline)
                    .is_err()
            );
            parent
        });
        let module = module_path!().split_once("::").unwrap().1;
        let mut cmd = checkpoint_command(&format!("{module}::registered_session"));
        if !resumed {
            cmd.stderr(OwnedFd::from(signal));
        }
        login.run_prepared(cmd).unwrap();
        drop(worker.join().unwrap());
        assert!(process.wait().unwrap().success());
    }
}

fn publish_focus(service: &sophia_runtime::inspection::InspectionService, turn: usize) {
    use sophia_protocol::inspection::*;
    let geometry = InspectionRect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    let surfaces = [1, 2].map(|index| InspectionSurface {
        id: InspectionSurfaceId {
            index,
            generation: 1,
        },
        output: Some(1),
        state_generation: 1,
        geometry,
    });
    let snapshot = InspectionSnapshot {
        session_generation: 1,
        wm_epoch: 9,
        scene_generation: turn as u64 + 1,
        selected_capabilities: 0,
        wire: InspectionWire::Files,
        state: InspectionState::Ready,
        outputs: vec![InspectionOutput {
            id: 1,
            generation: 1,
            geometry,
            work_area: geometry,
            focus: Some(surfaces[turn % 2].id),
        }],
        surfaces: surfaces.into(),
    };
    assert!(matches!(
        service.publisher().publish(snapshot, None).unwrap(),
        sophia_runtime::inspection::PublishOutcome::Published { .. }
    ));
}

enum Miss {
    BeforeProof,
    BeforeDisplay,
    Tap,
    Timeout,
    BeforeIndicator,
    AtIndicator,
}

fn inspection_service() -> sophia_runtime::inspection::InspectionService {
    let mut service = sophia_runtime::inspection::InspectionService::private().unwrap();
    service.fence(9, None).unwrap();
    publish_focus(&service, 0);
    service
}

// Keep the real button manager, signer and requester connected between holds.
fn missed_reviews(
    seat: &mut AuthenticatedSeat,
    agent: &mut RegisteredAgent,
    f: &mut Fixture,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
    inspection: &sophia_runtime::inspection::InspectionService,
    cases: &[Miss],
) {
    use Miss::*;
    for case in cases {
        let (prior, credential) = seat.idle_assistant_state();
        let mut display = TrialDisplay::new();
        if matches!(case, BeforeProof) && credential.is_none() {
            // The owner keeps servicing the seat between separate input batches.
            owner::review::hold_key(seat, 67, |seat| {
                let until = Instant::now() + Duration::from_secs(2);
                assert!(!seat.needs_notice());
                while Instant::now() < until {
                    seat.observe(lock, catalog.generation);
                    if seat.needs_notice() {
                        assert!(seat.present_on(&mut display).unwrap().is_none());
                    }
                    agent
                        .turn(seat, lock, catalog, None, inspection.operator_source())
                        .unwrap();
                    assert_eq!(seat.idle_assistant_state(), (prior, credential));
                    assert!(seat.try_request(lock, catalog.generation).is_none());
                    f.tick();
                }
                assert_eq!(display.receipt().presented_lines(), ["Release F9 now"]);
                // Each of the two fixture outputs has a mirror.
                assert_eq!(display.receipt().head_count(), 4);
            });
            assert!(!seat.needs_notice());
            display.clear();
        } else {
            owner::review::local_request(seat);
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while !seat.reviewing_locally() {
            assert!(
                Instant::now() < deadline,
                "no fresh review after cancellation"
            );
            agent
                .turn(seat, lock, catalog, None, inspection.operator_source())
                .unwrap();
            if matches!(case, BeforeProof) && seat.admission_pending() {
                break;
            }
            f.tick();
        }
        let mut turn = |seat: &mut AuthenticatedSeat| {
            let shown = seat.present_on(&mut display).unwrap().unwrap();
            agent
                .turn(
                    seat,
                    lock,
                    catalog,
                    Some(shown),
                    inspection.operator_source(),
                )
                .unwrap();
        };
        match case {
            BeforeProof | BeforeDisplay => seat.interrupt(),
            Tap => {
                turn(seat);
                // The answer can still be in flight when a short F12 cancels.
                owner::review::local_key(seat, 88);
            }
            Timeout => {
                let start = Instant::now();
                while seat.admission_pending() {
                    assert!(start.elapsed() < Duration::from_secs(31));
                    turn(seat);
                    f.tick();
                    seat.observe(lock, catalog.generation);
                }
                assert!(start.elapsed() > Duration::from_secs(27));
            }
            BeforeIndicator | AtIndicator => {
                while seat.reviewing_locally() {
                    assert!(Instant::now() < deadline);
                    turn(seat);
                    f.tick();
                }
                assert!(seat.admission_pending());
                if matches!(case, AtIndicator) {
                    turn(seat);
                }
                seat.interrupt();
            }
        }
        assert_eq!(seat.idle_assistant_state(), (prior + 1, credential));
        assert!(seat.try_request(lock, catalog.generation).is_none());
    }
}

#[test]
#[ignore = "private seat started by registered_launcher"]
fn registered_session() {
    match std::env::var("TEST_ACTION").as_deref() {
        Ok("demo") => return demo::session(false),
        Ok("demo-again") => return demo::session(true),
        _ => (),
    }
    if std::env::var("TEST_FOCUS").as_deref() != Ok("1") {
        return session(None);
    }
    let stages = status::recorded(|status| session(Some(status)));
    assert!(
        stages.starts_with("Ready\n") && stages.ends_with("End\n"),
        "{stages}"
    );
    if std::env::var("TEST_SKIP_ENROLLMENT").as_deref() == Ok("1") {
        assert_eq!(stages, "Ready\nEnd\n");
        return;
    }
    let mode = std::env::var("TEST_ACTION").unwrap();
    let restart = mode == "restart";
    let review =
        "Requested\nWaitingForOwner\nProofStarted\nReviewQueued\nReviewPresented heads=4\n";
    let granted = format!(
        "{review}Approved\nIndicatorQueued\nIndicatorPresented heads=4\nGranted\nCommandReceived\nGrantEnded\n"
    );
    // The attended check in tools/assistant_login/guide.py, then its restart.
    if mode == "takeover" {
        let active = granted.strip_suffix("GrantEnded\n").unwrap();
        assert_eq!(
            stages,
            format!("Ready\n{review}Enrolled\n{active}Withdrawn\nGrantEnded\nEnd\n")
        );
        return;
    }
    if mode == "withdraw" {
        assert_eq!(
            stages,
            format!("Ready\n{review}Enrolled\n{granted}Withdrawn\nEnd\n")
        );
        return;
    }
    if mode == "withdrawn" {
        assert_eq!(stages, format!("Ready\n{review}Expired\nEnd\n"));
        return;
    }
    assert!(stages.contains(&format!("{review}Expired\n")), "{stages}");
    if restart {
        assert!(!stages.contains("Enrolled"));
        assert!(stages.contains("GrantEnded\nWithdrawn\n"));
    } else {
        assert!(stages.contains(&format!("{review}Enrolled\n")), "{stages}");
        assert!(
            stages.ends_with("GrantEnded\nRequested\nRequestRejected\nEnd\n"),
            "{stages}"
        );
    }
    let expected = if restart { 2 } else { 1 };
    assert_eq!(stages.matches(&granted).count(), expected, "{stages}");
    assert_eq!(stages.matches("Granted\n").count(), expected, "{stages}");
}

fn session(status: Option<crate::diagnostics::assistant::Recorder>) {
    use Miss::*;
    let handoff = presenter::handoff();
    let resumed = handoff.resumed();
    let mut f = Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let (mut seat, mut agent) = RegisteredAgent::connect(
        handoff,
        &mut f.coordinator,
        2,
        wake.notifier(),
        std::path::Path::new("/usr/bin/bwrap"),
    )
    .unwrap();
    if let Some(status) = status {
        seat.record_assistant(status).unwrap();
    }
    owner::review::pin_handoff(&mut seat);
    assert!(!std::path::Path::new("/tmp/assistant").exists());
    if std::env::var("TEST_SKIP_ENROLLMENT").as_deref() == Ok("1") {
        assert!(!resumed);
        seat.finish_session().unwrap();
        return;
    }
    let mut display = TrialDisplay::new();
    let lock = SessionLockState::new();
    let mut catalog = restart::catalog();
    if resumed {
        catalog.generation += 1;
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut gestures = 0;
    let action_mode = std::env::var("TEST_ACTION");
    let restart = action_mode.as_deref() == Ok("restart");
    let takeover = action_mode.as_deref() == Ok("takeover");
    let withdraw = takeover || action_mode.as_deref() == Ok("withdraw");
    let withdrawn = action_mode.as_deref() == Ok("withdrawn");
    let action = restart || withdraw || withdrawn || action_mode.as_deref() == Ok("1");
    let mut standing = !resumed || action;
    let mut confirmed = false;
    let button = std::env::var("TEST_BUTTON").as_deref() == Ok("1");
    // The attended check records exact stages. Leave out the routing check's tap.
    if !withdraw && !withdrawn {
        owner::review::check_button_routing(&mut seat, button);
    }
    let mut enrolled = restart;
    if restart {
        assert!(resumed && button);
        assert!(!seat.needs_notice() && !seat.admission_pending());
        assert!(seat.try_request(&lock, catalog.generation).is_none());
    }
    let focus = std::env::var("TEST_FOCUS").as_deref() == Ok("1");
    if action {
        // Restart in the ordinary profile to exercise withdrawal and fresh approval.
        let key = if focus && !restart {
            RequestKey::F9
        } else {
            RequestKey::ScrollLock
        };
        seat.set_request_key(key).unwrap();
        owner::review::check_button_routing(&mut seat, false);
    }
    let inspection = focus.then(inspection_service);
    // Session runs the service in every login with an agent, wanted or not.
    let unwanted = inspection.is_none().then(inspection_service);
    let deadline = if inspection.is_some() {
        deadline + Duration::from_secs(41)
    } else {
        deadline
    };
    let mut committed = 0;
    if withdrawn {
        // Standing consent would grant this request without F12.
        assert!(resumed);
        missed_reviews(
            &mut seat,
            &mut agent,
            &mut f,
            &lock,
            &catalog,
            inspection.as_ref().unwrap(),
            &[Timeout],
        );
        seat.finish_session().unwrap();
        return;
    }
    if button {
        if let Some(service) = &inspection
            && !restart
            && !withdraw
        {
            missed_reviews(
                &mut seat,
                &mut agent,
                &mut f,
                &lock,
                &catalog,
                service,
                &[BeforeProof, BeforeDisplay, Tap, Timeout],
            );
        }
        owner::review::local_request(&mut seat);
    }
    loop {
        assert!(Instant::now() < deadline);
        seat.observe(&lock, catalog.generation);
        let shown = if seat.needs_notice() {
            seat.present_on(&mut display).unwrap()
        } else {
            None
        };
        let prompt = shown.is_some();
        let service = inspection.as_ref().or(unwanted.as_ref());
        let source = service.and_then(|s| s.operator_source());
        assert!(source.is_some());
        agent
            .turn(&mut seat, &lock, &catalog, shown, source)
            .unwrap();
        if button && !enrolled && gestures == 1 && !seat.admission_pending() {
            enrolled = true;
            if let Some(service) = &inspection
                && !withdraw
            {
                missed_reviews(
                    &mut seat,
                    &mut agent,
                    &mut f,
                    &lock,
                    &catalog,
                    service,
                    &[BeforeProof, BeforeDisplay, BeforeIndicator, AtIndicator],
                );
            }
            owner::review::local_request(&mut seat);
        }
        if !seat.reviewing_locally() {
            confirmed = false;
        }
        // A standing invocation still displays a review. Give it no new F12.
        if prompt
            && !confirmed
            && seat.reviewing_locally()
            && (!standing || (!restart && gestures == 0))
        {
            owner::review::confirm(&mut seat);
            gestures += 1;
            confirmed = true;
        }
        if let Some(ticket) = seat.try_request(&lock, catalog.generation) {
            assert_eq!(ticket.command.name, "focus next");
            if action {
                assert_eq!(gestures, usize::from(!restart || !standing));
                assert!(seat.needs_notice());
                while !ticket.claim() {
                    assert!(Instant::now() < deadline);
                    f.tick();
                }
                assert!(ticket.commit_operator(catalog.generation, || {
                    sophia_protocol::ControlOutcome::Committed
                }));
                if let Some(service) = &inspection {
                    publish_focus(service, committed + 1);
                }
                if takeover {
                    // The ordinary focus agent drops its streams as soon as it
                    // sees the change. Require a live grant up to local Pause.
                    let pause_at = Instant::now() + Duration::from_millis(1500);
                    while Instant::now() < pause_at {
                        assert!(seat.try_request(&lock, catalog.generation).is_none());
                        assert!(seat.needs_notice(), "grant ended before Pause");
                        f.tick();
                    }
                    owner::review::local_key(&mut seat, 119);
                    assert!(!seat.needs_notice());
                }
                while seat.needs_notice() {
                    assert!(Instant::now() < deadline);
                    assert!(seat.try_request(&lock, catalog.generation).is_none());
                    seat.observe(&lock, catalog.generation);
                    f.tick();
                }
                assert!(agent.supervisor.poll().unwrap().is_none());
                committed += 1;
                if withdraw && !takeover {
                    owner::review::local_key(&mut seat, 119);
                }
                if withdraw || committed == 2 {
                    seat.finish_session().unwrap();
                    return;
                }
                if !restart && let Some(service) = &inspection {
                    // A second hold without Pause must not reach the owner.
                    let prior = seat.idle_assistant_state();
                    owner::review::local_request(&mut seat);
                    agent
                        .turn(&mut seat, &lock, &catalog, None, service.operator_source())
                        .unwrap();
                    assert!(!seat.button_pending());
                    assert_eq!(seat.idle_assistant_state(), prior);
                    seat.finish_session().unwrap();
                    return;
                }
                if restart && let Some(service) = &inspection {
                    owner::review::local_key(&mut seat, 119);
                    standing = false;
                    missed_reviews(
                        &mut seat,
                        &mut agent,
                        &mut f,
                        &lock,
                        &catalog,
                        service,
                        &[Tap, Timeout],
                    );
                }
                owner::review::local_request(&mut seat);
                continue;
            }
            if standing {
                assert_eq!(gestures, 1);
                if button || std::env::var_os("TEST_MANAGER_LOSS").is_some() {
                    seat.interrupt();
                    owner::review::local_key(&mut seat, 119);
                    if button {
                        owner::review::local_request(&mut seat);
                    } else {
                        io::stderr().write_all(b"!").unwrap();
                    }
                } else {
                    assert!(seat.stop_current());
                    io::stderr().write_all(b"!").unwrap();
                }
                assert!(!ticket.claim());
                standing = false;
                continue;
            }
            assert_eq!(gestures, 2);
            if resumed && !button && std::env::var_os("TEST_MANAGER_LOSS").is_some() {
                io::stderr().write_all(b"!").unwrap();
                while seat.needs_notice() {
                    assert!(Instant::now() < deadline);
                    seat.observe(&lock, catalog.generation);
                    f.tick();
                }
            } else if resumed {
                use crate::live_session::tests::session_config_tests::isolated_session_config;
                use crate::live_session::{
                    ControlSignature, LiveControlState, PersistentLiveLayout,
                };
                let mut config = isolated_session_config(&["--no-config".into()]).unwrap();
                let mut controls = LiveControlState::start(&mut config);
                controls.operator = Some(seat);
                controls.signature = Some(ControlSignature {
                    connection_epoch: 1,
                    catalog_serial: 1,
                    ready: true,
                    stopped: false,
                });
                controls.service(
                    None,
                    &PersistentLiveLayout::default(),
                    sophia_engine::HeadlessOutput::deterministic(),
                    &lock,
                    false,
                    None,
                );
                assert!(controls.signature.is_none());
                seat = controls.operator.take().unwrap();
                assert!(!seat.needs_notice());
            } else {
                assert!(seat.stop_current());
            }
            assert!(!ticket.claim());
            break;
        }
        f.tick();
    }
    // Keep the rendezvous open until the requester witnesses the revoked stream.
    wait_success(agent.supervisor).unwrap();
    seat.finish_session().unwrap();
}
