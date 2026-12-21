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
#[ignore = "launched under namespace root by local_agent_is_confirmed_from_launcher_intent_and_its_own_launch"]
fn launcher_child() {
    use rustix::fs::{Mode, OFlags, open};
    let (policies, receipts) = presenter::roots();
    let scope = checkpoint_scope(Desktop::Personal);
    let provisioner = isolated::Process::start(true);
    let public = provisioner.public;
    provisioner.finish();
    // First sign a valid request outside the selected scope. Only the
    // replacement Session receives a selection that matches the signer.
    let mut confirmed = None;
    for mismatch in [true, false] {
        let (mut custodian, file) = if mismatch {
            scope.create(&policies, &receipts)
        } else {
            scope.resume(&policies, &receipts)
        }
        .unwrap();
        let mut signer = isolated::Process::start(false);
        assert!(signer.public == public);
        let mut selection = selection::selection(public);
        if mismatch {
            selection["commands"] = serde_json::json!(["focus previous"]);
        }
        let input = selection::stored(&serde_json::to_vec(&selection).unwrap());
        custodian.select_assistant(input).unwrap();
        assert!(
            custodian
                .select_assistant(File::open("selection").unwrap())
                .is_err()
        );
        let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        signer.attach(&mut custodian);
        let (mut presenter, session) = custodian.assistant_presenter().unwrap();
        assert!(custodian.assistant_presenter().is_err());
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            let start = presenter.startup(deadline).unwrap();
            assert_eq!(start.last_attempt, u64::from(!mismatch));
            signer.authorize(start, 0, !mismatch);
            let review = presenter.review(deadline).unwrap().unwrap();
            let principal = Principal::ConfinedAgent(NonZeroU64::new(u64::from(AGENT)).unwrap());
            assert!(review.request() == (Purpose::Enroll, principal));
            let result = review.enroll_assistant().unwrap();
            if mismatch {
                assert!(result.is_none());
                signer.finish();
                return (presenter, None);
            }
            let enrollment = result.unwrap();
            assert!(enrollment.policy.consent == AssistantConsent::AskEveryTime);
            let review = presenter.review(deadline).unwrap().unwrap();
            assert!(review.request() == (Purpose::Admit, enrollment.policy.principal));
            // Keep the approved launch and scope. The second question cannot
            // replace any part of them, even with another valid launch.
            let expected = Statement {
                purpose: Purpose::Admit,
                attempt: review.attempt(),
                lock_epoch: review.lock_epoch(),
                lease_ms: 10_000,
                ..enrollment
            };
            review.confirm(&expected, Decision::ApproveOnce).unwrap();
            signer.finish();
            (presenter, Some(expected))
        });
        let module = module_path!().split_once("::").unwrap().1;
        let cmd = checkpoint_command(&format!("{module}::session_child"));
        custodian
            .with_owner_keyboard(node.into())
            .unwrap()
            .run_session(file, &session, cmd)
            .unwrap();
        confirmed = worker.join().unwrap().1;
        assert_eq!(confirmed.is_none(), mismatch);
    }
    let expected = confirmed.unwrap();
    // The committed checkpoint holds the launcher's intent under its own source.
    let (mut custodian, file) = scope.resume(&policies, &receipts).unwrap();
    assert!(
        custodian
            .select_assistant(File::open("selection").unwrap())
            .is_err()
    );
    let source = EnrollmentSource::Launch {
        principal: u64::from(AGENT),
        namespace: 2,
        audience: 2,
    };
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
    let mut signer = isolated::Process::start(false);
    assert!(signer.public == restored.0.key);
    signer.attach(&mut custodian);
    let (mut presenter, session) = custodian.assistant_presenter().unwrap();
    let (policy, credential) = restored.clone();
    let earlier = expected.seat;
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let start = presenter.startup(deadline).unwrap();
        assert_eq!(start.last_attempt, ENROLLED + 1);
        assert!(start.seat != earlier);
        signer.authorize(start, credential, true);
        let review = presenter.review(deadline).unwrap().unwrap();
        assert!(review.request() == (Purpose::Admit, policy.principal));
        assert!(review.asks_each_time());
        let expected = Statement {
            purpose: Purpose::Admit,
            seat: start.seat,
            session: start.session,
            attempt: review.attempt(),
            credential,
            lock_epoch: review.lock_epoch(),
            desktop: Desktop::Personal,
            policy,
            window: None,
            channel: Channel::Launch {
                principal: u64::from(AGENT),
                namespace: 2,
                launch: review.launch_generation().unwrap().get(),
                audience: 2,
            },
            lease_ms: 10_000,
        };
        review.confirm(&expected, Decision::ApproveOnce).unwrap();
        signer.finish();
        // Keep the endpoint alive until Session has retired its grant.
        presenter
    });
    let module = module_path!().split_once("::").unwrap().1;
    let cmd = checkpoint_command(&format!("{module}::restored_child"));
    custodian
        .with_owner_keyboard(node.into())
        .unwrap()
        .run_session(file, &session, cmd)
        .unwrap();
    drop(worker.join().unwrap());
    // One more admission changed neither the enrollment nor its generation.
    let (mut custodian, _file) = scope.resume(&policies, &receipts).unwrap();
    let after = custodian
        .restored_policy(restored.0.principal, source)
        .unwrap();
    assert!(after == restored);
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
    let mut handoff = presenter::handoff();
    let agent = NonZeroU64::new(u64::from(AGENT)).unwrap();
    assert!(
        handoff
            .take_assistant(NonZeroU64::new(78).unwrap())
            .is_none()
    );
    let mut signer = handoff.take_assistant(agent).unwrap();
    assert!(handoff.take_assistant(agent).is_none());
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);
    let mismatch = !handoff.resumed();
    assert!(!(restored && mismatch));
    assert!(!std::path::Path::new("/tmp/selection").exists());
    let mut f = Fixture::new();
    let lock = SessionLockState::new();
    let mut seat = handoff.open(Desktop::Personal, &f.coordinator).unwrap();
    owner::review::pin_handoff(&mut seat);
    assert!(!seat.needs_notice() && !seat.stop_current());
    assert!(!std::path::Path::new("/tmp/assistant").exists());
    let public = signer.public_key();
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
        "personal-refused"
    } else {
        "personal"
    };
    let mut agent = Agent::spawn(&mut f, u64::from(AGENT), &keys, phase);
    let mut display = TrialDisplay::new();
    if !restored {
        let request = Request::Enroll(agent.policy.clone());
        let enrollment = drive(
            &mut seat,
            &mut agent,
            &mut signer,
            &mut display,
            &lock,
            request,
        );
        if mismatch {
            assert!(enrollment.is_err());
            assert!(!seat.needs_notice());
        } else {
            assert!(matches!(enrollment.unwrap(), OwnerEvent::Enrolled));
        }
    }
    if !mismatch {
        // The restored Session admits from its checkpoint with no enrollment.
        let request = agent.request();
        let OwnerEvent::Granted(_indicator, streams) = drive(
            &mut seat,
            &mut agent,
            &mut signer,
            &mut display,
            &lock,
            request,
        )
        .unwrap() else {
            panic!("expected a fresh grant")
        };
        assert!(
            streams.inspection.is_none() && streams.input.is_none() && streams.desktop.is_none()
        );
        // The agent reads its catalog over the granted stream before replying.
        agent.handoff(streams.commands.unwrap());
        assert!(seat.stop_current());
    }
    // The agent checks stream loss before launch revocation.
    let registration = agent.registration;
    agent.finish();
    f.coordinator.revoke(registration, Instant::now()).unwrap();
    seat.finish_session().unwrap();
}

fn drive(
    seat: &mut AuthenticatedSeat,
    agent: &mut Agent,
    signer: &mut AssistantLink,
    display: &mut TrialDisplay,
    lock: &SessionLockState,
    request: Request,
) -> io::Result<OwnerEvent> {
    use std::sync::mpsc::sync_channel;
    let catalog = &agent.policy.commands;
    seat.begin(
        request,
        seat.protected_peer(agent.worker.clone())?,
        lock,
        catalog,
    )?;
    let launch = agent.registration.launch_generation();
    let wire = &mut agent.wire;
    let (send, challenges) = sync_channel::<Challenge>(1);
    let (reply, proofs) = sync_channel(1);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let ch = challenges.recv_timeout(Duration::from_secs(3)).unwrap();
            assert!(ch.statement.desktop == Desktop::Personal);
            assert!(
                matches!(ch.statement.channel, Channel::Launch { launch: n, .. } if n == launch)
            );
            let armor = isolated::exchange(signer, wire, launch, &ch);
            reply.send((ch.statement.attempt, armor)).unwrap();
        });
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
            let event =
                seat.admission_turn(lock, catalog, shown, None, proofs.try_recv().ok(), |ch| {
                    send.try_send(ch).unwrap();
                    Ok(())
                })?;
            if let Some(event) = event {
                assert!(confirmed);
                return Ok(event);
            }
            if prompt {
                owner::review::confirm(seat);
                confirmed = true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    })
}
