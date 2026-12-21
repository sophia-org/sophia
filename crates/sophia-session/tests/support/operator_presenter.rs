//! The real personal console and checkpoint path in nested disposable namespaces.
//! Initial enrollment and transport observations are fixed. After restart
//! the launcher uses committed policy. The signer and keyboard are fixtures.
use super::*;
use sophia_factotum::operator::Purpose;
use std::{fs::File, os::fd::AsFd, os::unix::net::UnixStream};

const EXPIRES: u64 = 4_102_444_800;

#[test]
fn separate_presenter_observes_withdrawal_across_restart() {
    let module = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{module}::launcher_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "launched under namespace root by separate_presenter_observes_withdrawal_across_restart"]
fn launcher_child() {
    use rustix::fs::{Mode, OFlags, open};
    let (policies, receipts) = roots();
    let scope = checkpoint_scope(Desktop::Personal);
    let module = module_path!().split_once("::").unwrap().1;
    let mut previous = None;
    for resumed in [false, true] {
        let (mut custodian, file) = if resumed {
            scope.resume(&policies, &receipts)
        } else {
            scope.create(&policies, &receipts)
        }
        .unwrap();
        let signer = Signer::new(42);
        let source = EnrollmentSource::Ssh([3; 32]);
        let (policy, credential) = if resumed {
            assert!(
                custodian
                    .restored_policy(signer.principal(), EnrollmentSource::Ssh([4; 32]))
                    .is_err()
            );
            assert!(
                custodian
                    .restored_policy(Signer::new(43).principal(), source)
                    .is_err()
            );
            let restored = custodian
                .restored_policy(signer.principal(), source)
                .unwrap();
            assert!(restored.0.consent == AssistantConsent::AskEveryTime);
            restored
        } else {
            assert!(
                custodian
                    .restored_policy(signer.principal(), source)
                    .is_err()
            );
            let mut policy = signer.policy(ControlCatalog {
                generation: 5,
                commands: vec![ControlCommand {
                    owner: ControlOwner::Policy,
                    name: "focus next".into(),
                }],
            });
            policy.expires_unix = EXPIRES;
            (policy, 1)
        };
        let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let (mut presenter, session) = OwnerPresenter::pair().unwrap();
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            let start = presenter.startup(deadline).unwrap();
            assert_eq!(start.last_attempt, if resumed { 4 } else { 0 });
            assert!(previous != Some(start.seat));
            let decisions: &[(u64, Option<Decision>)] = if resumed {
                &[(51, Some(Decision::ApproveOnce))]
            } else {
                &[
                    (11, Some(Decision::ConfirmEnrollment)),
                    (31, None),
                    (41, Some(Decision::InvokeStandingAssistant)),
                ]
            };
            for &(transport, choice) in decisions {
                let review = presenter.review(deadline).unwrap().unwrap();
                let Some(decision) = choice else {
                    assert_eq!(review.attempt(), 3);
                    review.decline().unwrap();
                    continue;
                };
                let enroll = decision == Decision::ConfirmEnrollment;
                assert_eq!(
                    review.asks_each_time(),
                    policy.consent == AssistantConsent::AskEveryTime
                );
                let mut id = vec![42; 32];
                id[..8].copy_from_slice(&transport.to_le_bytes());
                let expected = Statement {
                    purpose: if enroll {
                        Purpose::Enroll
                    } else {
                        Purpose::Admit
                    },
                    seat: start.seat,
                    session: start.session,
                    attempt: review.attempt(),
                    credential,
                    lock_epoch: review.lock_epoch(),
                    desktop: Desktop::Personal,
                    policy: policy.clone(),
                    window: None,
                    channel: Channel::Ssh {
                        host_key_sha256: [3; 32],
                        session_id: id,
                    },
                    lease_ms: if enroll { 0 } else { 10_000 },
                };
                review.confirm(&expected, decision).unwrap();
            }
            // Keep the endpoint alive until Session has retired its grant.
            (presenter, start.seat)
        });
        let cmd = checkpoint_command(&format!("{module}::session_child"));
        custodian
            .with_owner_keyboard(node.into())
            .unwrap()
            .run_session(file, &session, cmd)
            .unwrap();
        previous = Some(worker.join().unwrap().1);
    }
    // Even a well-formed snapshot with a changed counter must fail the digest check.
    use std::os::unix::fs::FileExt;
    let (mut custodian, file) = scope.resume(&policies, &receipts).unwrap();
    let source = EnrollmentSource::Ssh([3; 32]);
    let principal = Signer::new(42).principal();
    assert!(custodian.restored_policy(principal, source).is_ok());
    file.write_all_at(&6u64.to_le_bytes(), 9).unwrap();
    assert!(custodian.restored_policy(principal, source).is_err());
}

#[test]
#[ignore = "private seat started by launcher_child"]
fn session_child() {
    let handoff = handoff();
    let resumed = handoff.resumed();
    let (f, _, lock, catalog) = fixture();
    let mut seat = handoff.open(Desktop::Personal, &f.coordinator).unwrap();
    owner::review::pin_handoff(&mut seat);
    assert!(!seat.needs_notice());
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    who.connection.set(if resumed { 50 } else { 10 });
    if !resumed {
        let mut policy = who.policy(catalog.clone());
        policy.expires_unix = EXPIRES;
        who.prove(&mut seat, Request::Enroll(policy), &lock, &catalog);
        assert!(matches!(
            decide(&mut seat, &mut display, &lock, &catalog, true).unwrap(),
            OwnerEvent::Enrolled
        ));
        // Factotum refuses the second transport before the presenter sees anything.
        who.connection.set(20);
        seat.begin(who.request(), who.peer(), &lock, &catalog)
            .unwrap();
        let c = challenge(&mut seat, &lock, &catalog);
        seat.submit_proof(c.statement.attempt, b"unverified")
            .unwrap();
        assert!(progress(&mut seat, &lock, &catalog).is_err());
        assert!(!seat.needs_notice());
        who.connection.set(30);
        who.prove(&mut seat, who.request(), &lock, &catalog);
        assert!(decide(&mut seat, &mut display, &lock, &catalog, false).is_err());
        assert!(!seat.needs_notice());
        who.connection.set(40);
    }
    let s = who.prove(&mut seat, who.request(), &lock, &catalog);
    assert_eq!(s.policy.consent == AssistantConsent::AskEveryTime, resumed);
    let OwnerEvent::Granted(_indicator, streams) =
        decide(&mut seat, &mut display, &lock, &catalog, resumed).unwrap()
    else {
        panic!("expected a fresh grant")
    };
    assert!(streams.inspection.is_none() && streams.input.is_none() && streams.desktop.is_none());
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), catalog);
    assert!(seat.stop_current());
    assert!(client.commands().is_err());
    seat.finish_session().unwrap();
}

pub(super) fn decide(
    seat: &mut AuthenticatedSeat,
    display: &mut TrialDisplay,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
    gesture: bool,
) -> io::Result<OwnerEvent> {
    let shown = seat.present_on(display).unwrap().unwrap();
    assert!(
        seat.poll_owner(shown, None, lock, catalog)
            .unwrap()
            .is_none()
    );
    if gesture {
        owner::review::confirm(seat);
    }
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        assert!(Instant::now() < end);
        let shown = seat.present_on(display).unwrap().unwrap();
        if let Some(event) = seat.poll_owner(shown, None, lock, catalog)? {
            return Ok(event);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn roots() -> (File, File) {
    use std::os::unix::fs::DirBuilderExt;
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let directory = |path: &str| {
        std::fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        File::open(path).unwrap()
    };
    let policies = directory("policies");
    let receipts = directory("receipts");
    (policies, receipts)
}

pub(super) fn handoff() -> SessionHandoff {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert!(!std::path::Path::new("/tmp/policies").exists());
    assert!(!std::path::Path::new("/tmp/receipts").exists());
    rustix::io::fcntl_setfd(io::stdin(), rustix::io::FdFlags::CLOEXEC).unwrap();
    SessionHandoff::receive(UnixStream::from(
        io::stdin().as_fd().try_clone_to_owned().unwrap(),
    ))
    .unwrap()
}
