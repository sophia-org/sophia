//! A real supervised agent on the personal console. The launcher keeps the
//! enrollment intent and the launch tuple. Session supplies the launch generation,
//! attempt and lock epoch. The signer has its own private tmpfs directory.
//! The keyboard and display are fixtures.
//! There is no personal login here.
use super::*;
use crate::live_session::c_sdk_fixture_process::Scratch;
use sophia_factotum::operator::Purpose;
#[path = "operator_signer_process.rs"]
mod isolated;
#[path = "operator_registered.rs"]
mod registered;

const AGENT: u8 = 77;
const EXPIRES: u64 = 4_102_444_800;
/// The second Session enrolls on its first attempt, after one refused attempt.
const ENROLLED: u64 = 2;

#[test]
fn local_agent_is_confirmed_from_launcher_intent_and_its_own_launch() {
    let module = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{module}::launcher_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "requires SOPHIA_ASSISTANT_SIGNER_PEER pointing at the standalone signer"]
fn isolated_signer_executable() {
    let module = module_path!().split_once("::").unwrap().1;
    let binary = std::env::var("SOPHIA_ASSISTANT_SIGNER_PEER").unwrap();
    let result = checkpoint_command_with_mounts(
        &format!("{module}::launcher_child"),
        &[
            "--ro-bind",
            &binary,
            isolated::BINARY,
            "--setenv",
            "TEST_SIGNER",
            "1",
        ],
    )
    .output()
    .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

#[test]
#[ignore = "launched under namespace root by local_agent_is_confirmed_from_launcher_intent_and_its_own_launch"]
fn launcher_child() {
    use rustix::fs::{Mode, OFlags, open};
    let (policies, receipts) = presenter::roots();
    let scope = checkpoint_scope(Desktop::Personal);
    let public = isolated::provision();
    let source = EnrollmentSource::Launch {
        principal: u64::from(AGENT),
        namespace: 2,
        audience: 2,
    };
    // The protected selection now binds the signer before it releases a
    // proof. A mismatch must end the exchange before any owner question.
    let mut confirmed = None;
    for mismatch in [true, false] {
        let (mut custodian, file) = if mismatch {
            scope.create(&policies, &receipts)
        } else {
            scope.resume(&policies, &receipts)
        }
        .unwrap();
        let mut selection = selection::selection(public);
        if mismatch {
            selection["commands"] = serde_json::json!(["focus previous"]);
        } else {
            selection["consent"] = serde_json::json!("AlwaysAllowWhileUnlocked");
        }
        let input = selection::stored(&serde_json::to_vec(&selection).unwrap());
        custodian.select_assistant(input).unwrap();
        assert!(
            custodian
                .select_assistant(File::open("selection").unwrap())
                .is_err()
        );
        let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let (mut child, mut signer) = isolated::attach(&mut custodian, source);
        let (mut presenter, session) = custodian.assistant_presenter().unwrap();
        assert!(custodian.assistant_presenter().is_err());
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            let start = presenter.startup(deadline).unwrap();
            assert_eq!(start.last_attempt, u64::from(!mismatch));
            signer.start(start, 0, deadline).unwrap();
            signer.arm(SignerInstruction::Enroll, deadline).unwrap();
            if mismatch {
                assert!(signer.collect(deadline).is_err());
                return (presenter, signer, None);
            }
            let review = presenter.review(deadline).unwrap().unwrap();
            let principal = Principal::ConfinedAgent(NonZeroU64::new(u64::from(AGENT)).unwrap());
            assert!(review.request() == (Purpose::Enroll, principal));
            let enrollment = review.enroll_assistant().unwrap().unwrap();
            assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Enrolled);
            admit_proof(&mut signer, deadline);
            assert!(enrollment.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked);
            let review = presenter.review(deadline).unwrap().unwrap();
            assert!(review.request() == (Purpose::Admit, enrollment.policy.principal));
            assert!(review.lock_epoch() > enrollment.lock_epoch);
            // Keep the approved launch and scope. The second question cannot
            // replace any part of them, even with another valid launch.
            let expected = review
                .admit_assistant(
                    enrollment.policy,
                    enrollment.credential,
                    enrollment.channel,
                    10_000,
                    Decision::InvokeStandingAssistant,
                )
                .unwrap()
                .unwrap();
            (presenter, signer, Some(expected))
        });
        let module = module_path!().split_once("::").unwrap().1;
        let cmd = checkpoint_command(&format!("{module}::session_child"));
        custodian
            .with_owner_keyboard(node.into())
            .unwrap()
            .run_session(file, &session, cmd)
            .unwrap();
        confirmed = worker.join().unwrap().2;
        assert_eq!(child.wait().unwrap().success(), !mismatch);
        assert_eq!(confirmed.is_none(), mismatch);
    }
    let mut expected = confirmed.unwrap();
    // The supplied Pause ended the first grant and withdrew standing consent.
    expected.policy.consent = AssistantConsent::AskEveryTime;
    // The committed checkpoint holds the launcher's intent under its own source.
    let (mut custodian, file) = scope.resume(&policies, &receipts).unwrap();
    assert!(
        custodian
            .select_assistant(File::open("selection").unwrap())
            .is_err()
    );
    let other = EnrollmentSource::Launch {
        principal: u64::from(AGENT),
        namespace: 2,
        audience: 3,
    };
    assert!(
        custodian
            .restored_policy(expected.policy.principal, other)
            .is_err()
    );
    let restored = custodian
        .restored_policy(expected.policy.principal, source)
        .unwrap();
    assert!(restored.0 == expected.policy && restored.1 == expected.credential);
    assert_eq!(restored.1, ENROLLED);

    // A third Session has no selection. The launcher's only intent is the
    // policy it restored from its own committed checkpoint. A fresh signer
    // must prove the same key and the owner must approve again.
    let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    let (mut child, mut signer) = isolated::attach(&mut custodian, source);
    let (mut presenter, session) = custodian.assistant_presenter().unwrap();
    let (policy, credential) = restored.clone();
    let earlier = expected.seat;
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let start = presenter.startup(deadline).unwrap();
        assert_eq!(start.last_attempt, ENROLLED + 1);
        assert!(start.seat != earlier);
        signer.start(start, 0, deadline).unwrap();
        admit_proof(&mut signer, deadline);
        let review = presenter.review(deadline).unwrap().unwrap();
        assert!(review.request() == (Purpose::Admit, policy.principal));
        assert!(review.asks_each_time());
        let channel = Channel::Launch {
            principal: u64::from(AGENT),
            namespace: 2,
            launch: review.launch_generation().unwrap().get(),
            audience: 2,
        };
        let expected = review
            .admit_assistant(policy, credential, channel, 10_000, Decision::ApproveOnce)
            .unwrap()
            .unwrap();
        // All processes are ready. Let the signing window close while the
        // presenter holds the verified question. Review has its own bound.
        let signing = Instant::now() + Duration::from_secs(2);
        signer
            .arm(SignerInstruction::ReapproveCatalog, signing)
            .unwrap();
        let review = presenter.review(deadline).unwrap().unwrap();
        std::thread::sleep(signing.saturating_duration_since(Instant::now()));
        assert!(Instant::now() >= signing);
        let updated = review
            .reapprove_catalog(&expected.policy, source)
            .unwrap()
            .unwrap();
        assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Enrolled);
        admit_proof(&mut signer, deadline);
        assert_eq!(updated.policy.commands.generation, 6);
        assert!(updated.channel == expected.channel);
        let review = presenter.review(deadline).unwrap().unwrap();
        review
            .admit_assistant(
                updated.policy,
                updated.credential,
                updated.channel,
                10_000,
                Decision::ApproveOnce,
            )
            .unwrap()
            .unwrap();
        // Both protected processes outlive Session.
        (presenter, signer)
    });
    let module = module_path!().split_once("::").unwrap().1;
    let cmd = checkpoint_command(&format!("{module}::restored_child"));
    custodian
        .with_owner_keyboard(node.into())
        .unwrap()
        .run_session(file, &session, cmd)
        .unwrap();
    drop(worker.join().unwrap());
    assert!(child.wait().unwrap().success());
    // Reapproval changed only the service and credential generations.
    let (mut custodian, _file) = scope.resume(&policies, &receipts).unwrap();
    let after = custodian
        .restored_policy(restored.0.principal, source)
        .unwrap();
    let mut expected = restored.0;
    expected.commands.generation = 6;
    assert!(after.0 == expected && after.1 == ENROLLED + 3);
}

fn admit_proof(signer: &mut SignerControl, deadline: Instant) {
    signer
        .arm(SignerInstruction::Admit { lease_ms: 10_000 }, deadline)
        .unwrap();
    assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Signed);
}

#[test]
#[ignore = "private seat started by launcher_child"]
fn session_child() {
    run(false);
}

#[test]
#[ignore = "restored private seat started by launcher_child"]
fn restored_child() {
    run(true);
}

fn run(restored: bool) {
    let handoff = presenter::handoff();
    let agent = NonZeroU64::new(u64::from(AGENT)).unwrap();
    assert!(
        handoff
            .assistant_key(NonZeroU64::new(78).unwrap())
            .is_none()
    );
    let public = handoff.assistant_key(agent).unwrap();
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);
    let mismatch = !handoff.resumed();
    assert!(!(restored && mismatch));
    assert!(!std::path::Path::new("/tmp/selection").exists());
    let mut f = Fixture::new();
    let mut lock = SessionLockState::new();
    let mut seat = handoff.open(Desktop::Personal, &f.coordinator).unwrap();
    owner::review::pin_handoff(&mut seat);
    assert!(!seat.needs_notice() && !seat.stop_current());
    assert!(!std::path::Path::new("/tmp/assistant").exists());
    let keys = Scratch::new();
    let mut store = [public.as_slice(), &EXPIRES.to_le_bytes()].concat();
    if restored {
        // Stands in for the requesting agent's own record of its enrollment.
        store.extend(ENROLLED.to_le_bytes());
    }
    std::fs::write(keys.0.join("fixture"), store).unwrap();
    let phase = if restored {
        "personal-resume"
    } else if mismatch {
        "personal-cancel"
    } else {
        "personal-standing"
    };
    let mut agent = Agent::spawn(&mut f, u64::from(AGENT), &keys, phase);
    let mut display = TrialDisplay::new();
    if !restored {
        let request = Request::Enroll(agent.policy.clone());
        let enrollment = drive(&mut seat, &mut agent, &mut display, &lock, request);
        if mismatch {
            assert!(enrollment.is_err());
            assert!(!seat.needs_notice());
        } else {
            assert!(matches!(enrollment.unwrap(), OwnerEvent::Enrolled));
            // An idle signer can answer a fresh invocation after unlock.
            lock.lock().unwrap();
            seat.observe(&lock, agent.policy.commands.generation);
            assert!(
                seat.begin_assistant(
                    agent.request(),
                    agent.worker.clone(),
                    &agent.wire,
                    &lock,
                    &agent.policy.commands
                )
                .is_err()
            );
            let attempt = lock.begin_attempt().unwrap();
            lock.settle(attempt, SessionUnlockVerdict::Accepted);
            assert!(lock.observe_unlocked(true));
            assert!(!seat.needs_notice() && !seat.stop_current());
        }
    }
    if !mismatch {
        admit(&mut seat, &mut agent, &mut display, &lock);
        if restored {
            // Replacing the catalog ends the old grant before re-review.
            agent.policy.commands.generation += 1;
            seat.observe(&lock, agent.policy.commands.generation);
            agent.wire.write_all(&[1]).unwrap();
            assert_eq!(read::<1>(&mut agent.wire), *b"N");
            let stale = agent.request();
            assert!(drive(&mut seat, &mut agent, &mut display, &lock, stale).is_err());
            let fresh = Request::Enroll(agent.policy.clone());
            assert!(matches!(
                drive(&mut seat, &mut agent, &mut display, &lock, fresh).unwrap(),
                OwnerEvent::Enrolled
            ));
            admit(&mut seat, &mut agent, &mut display, &lock);
        }
        use crate::live_session::{operator_trial_display::pause, preempt_operator};
        let mut held = Default::default();
        let mut events = vec![pause(256, true), pause(256, false)];
        preempt_operator(Some(&mut seat), &mut held, &mut events);
        assert!(held.is_empty() && events.is_empty());
        assert!(!seat.needs_notice() && !seat.stop_current());
    }
    // The agent checks stream loss before launch revocation.
    let registration = agent.registration;
    if mismatch {
        wait_success(agent.supervisor).unwrap();
    } else {
        agent.finish();
    }
    f.coordinator.revoke(registration, Instant::now()).unwrap();
    seat.finish_session().unwrap();
}

fn admit(
    seat: &mut AuthenticatedSeat,
    agent: &mut Agent,
    display: &mut TrialDisplay,
    lock: &SessionLockState,
) {
    let request = agent.request();
    let OwnerEvent::Granted(_indicator, streams) =
        drive(seat, agent, display, lock, request).unwrap()
    else {
        panic!("expected a fresh grant")
    };
    assert!(streams.inspection.is_none() && streams.input.is_none() && streams.desktop.is_none());
    agent.handoff(streams.commands.unwrap());
}

fn drive(
    seat: &mut AuthenticatedSeat,
    agent: &mut Agent,
    display: &mut TrialDisplay,
    lock: &SessionLockState,
    request: Request,
) -> io::Result<OwnerEvent> {
    let catalog = &agent.policy.commands;
    let standing = matches!(request, Request::Admit { .. })
        && agent.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked;
    seat.begin_assistant(request, agent.worker.clone(), &agent.wire, lock, catalog)?;
    let until = Instant::now() + Duration::from_secs(5);
    let mut confirmed = false;
    loop {
        assert!(Instant::now() < until);
        seat.observe(lock, catalog.generation);
        let shown = if seat.needs_notice() {
            seat.present_on(display)?
        } else {
            None
        };
        let prompt = shown.is_some() && !confirmed;
        let event = seat.admission_turn(lock, catalog, shown, None, None, |_| {
            panic!("a local challenge escaped Session")
        })?;
        if let Some(event) = event {
            assert_eq!(confirmed, !standing);
            return Ok(event);
        }
        if prompt && !standing {
            owner::review::confirm(seat);
            confirmed = true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
