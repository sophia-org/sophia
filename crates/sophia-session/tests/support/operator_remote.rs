//! Supplied SSH and head facts. Real Factotum, private PAM service, no login.
use super::*;
use crate::live_session::c_sdk_fixture_process::Scratch;
use remote::{Attempt, Cover, Event, Reply};
use sophia_factotum::{
    agent::{AgentConfig, serve},
    operator::Proof,
    pam_helper::PamHelper,
    proto::Settings,
    secret::SecretBytes,
};
use std::os::unix::net::UnixStream;

fn enrolled(
    signer: &Signer,
    seat: &mut AuthenticatedSeat,
    human: bool,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
) -> Statement {
    let mut p = signer.policy(ControlCatalog {
        generation: catalog.generation,
        commands: vec![],
    });
    if human {
        p.principal = Principal::HumanDevice(NonZeroU64::MIN);
    }
    p.profile = OperatorProfile::Operator;
    p.desktop_access = Some(DesktopAccess::InputAndFrames);
    p.consent = AssistantConsent::AskEveryTime;
    let s = signer.prove(seat, Request::Enroll(p), lock, catalog);
    seat.settle(&s, Decision::ConfirmEnrollment, lock, catalog)
        .unwrap();
    s
}

#[test]
fn agent_cannot_arm_a_remote_lock() {
    let f = Fixture::new();
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
    let lock = SessionLockState::new();
    let s = enrolled(
        &Signer::new(17),
        &mut seat,
        false,
        &lock,
        &restart::catalog(),
    );
    let (client, server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || {
        use std::io::Read;
        let mut wire = server;
        assert_eq!(
            wire.read(&mut [0]).unwrap(),
            0,
            "agent reached PAM handshake"
        );
    });
    assert!(
        seat.review_remote(&s, None, &lock, 10000, "fixture".into(), client)
            .is_err()
    );
    server.join().unwrap();
}

fn next(a: &mut Attempt<'_>, lock: &SessionLockState, cover: Cover) -> io::Result<Event> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(e) = a.turn(lock, Some(cover), 5, None)? {
            return Ok(e);
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "requires SOPHIA_REMOTE_PAM_HELPER and SOPHIA_DESKTOP_C/RUST in a device-hidden test namespace"]
fn remote_holder_never_unlocks_the_console() {
    restart::assert_offline();
    let mut f = Fixture::new();
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
    let unlocked = SessionLockState::new();
    let catalog = restart::catalog();
    let signer = Signer::new(8);
    let s = enrolled(&signer, &mut seat, true, &unlocked, &catalog);
    use sophia_runtime::{ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec};
    let spec = ProcessLaunchSpec::new("/usr/bin/sleep")
        .arg("60")
        .protection_domain(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient]).unwrap(),
        );
    let (registration, mut child, worker) =
        protected_process(&mut f.coordinator, fixture_policy(77), spec).unwrap();
    let delegate = Signer::new(19);
    let mut policy = delegate.policy(ControlCatalog {
        generation: catalog.generation,
        commands: vec![],
    });
    policy.profile = OperatorProfile::Operator;
    policy.desktop_access = Some(DesktopAccess::Frames);
    policy.consent = AssistantConsent::AskEveryTime;
    seat.begin(
        Request::Enroll(policy),
        seat.protected_peer(worker.clone()).unwrap(),
        &unlocked,
        &catalog,
    )
    .unwrap();
    let ch = challenge(&mut seat, &unlocked, &catalog);
    seat.submit_proof(ch.statement.attempt, &delegate.sign(&ch))
        .unwrap();
    let Progress::Verified(agent_record) = progress(&mut seat, &unlocked, &catalog).unwrap() else {
        panic!()
    };
    seat.settle(
        &agent_record,
        Decision::ConfirmEnrollment,
        &unlocked,
        &catalog,
    )
    .unwrap();
    let mut lock = unlocked.clone();
    lock.lock().unwrap();
    let epoch = lock.cover_epoch().unwrap();
    for case in [
        "replaced",
        "ordinary",
        "binding",
        "denied",
        "pending",
        "loss",
        "head",
        "local",
        "notice",
        "pause",
        "agent_wrong_key",
        "agent_loss",
        "agent_revoke",
    ] {
        let scratch = Scratch::new();
        let module = if case == "denied" {
            "pam_deny.so"
        } else {
            "pam_permit.so"
        };
        std::fs::write(
            scratch.0.join("sophia-remote"),
            format!("auth required {module}\naccount required pam_permit.so\n"),
        )
        .unwrap();
        let config = AgentConfig {
            settings: Settings {
                owner: "fixture".into(),
                pam_service: "sophia-remote".into(),
            },
            helper: PamHelper {
                path: std::env::var_os("SOPHIA_REMOTE_PAM_HELPER").unwrap().into(),
                confdir: Some(scratch.0.clone()),
                deadline: Duration::from_secs(3),
            },
            workers: 1,
        };
        let (client, server) = UnixStream::pair().unwrap();
        let agent = std::thread::spawn(move || serve(config, server));
        let delegated = case.starts_with("agent_");
        let selected = delegated.then(|| (delegate.principal(), worker.clone()));
        let mut review = seat
            .review_remote(&s, selected, &unlocked, 10000, "fixture".into(), client)
            .unwrap();
        let mut display = TrialDisplay::new();
        display.set_notice(Some(review.notice())).unwrap();
        if delegated {
            assert!(
                display
                    .receipt()
                    .presented_lines()
                    .iter()
                    .any(|l| l.contains("Agent  |  Frames only"))
            );
        }
        review.track(display.receipt()).unwrap();
        if case == "replaced" {
            display.clear();
            display.set_notice(Some(review.notice())).unwrap();
            assert!(review.confirm(&unlocked, display.receipt()).is_err());
            agent.join().unwrap().unwrap();
            continue;
        }
        let approval = review.confirm(&unlocked, display.receipt()).unwrap();
        display.clear();
        let cover = display.lock(epoch);
        assert_eq!((cover.presented.outputs, cover.presented.heads), (2, 4));
        let mut lock = lock.clone();
        assert!(lock.observe_covered(Some(cover.presented.epoch), true));
        let mut a = approval
            .begin(signer.peer(), &lock, cover, &catalog)
            .unwrap();
        let Event::Challenge(ch) = next(&mut a, &lock, cover).unwrap() else {
            panic!()
        };
        let key = PrivateKey::new(KeypairData::Ed25519(signer.key()), "").unwrap();
        let expected_agent = delegated.then(|| Statement {
            policy: agent_record.policy.clone(),
            credential: agent_record.credential,
            channel: agent_record.channel.clone(),
            ..ch.statement.clone()
        });
        if delegated {
            assert!(
                ch.signing_input(&ch.statement, None, remote::Signer::Human)
                    .is_err()
            );
        }
        let (name, mut bytes) = ch
            .signing_input(
                &ch.statement,
                expected_agent.as_ref(),
                remote::Signer::Human,
            )
            .unwrap();
        if case == "ordinary" {
            bytes[..32].copy_from_slice(&ch.statement.binding().unwrap());
        }
        let armor = SshSig::sign(&key, name, HashAlg::Sha512, &bytes)
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap();
        let proof = Box::new(Proof::new(armor.as_bytes()).unwrap());
        a.turn(&lock, Some(cover), 5, Some(Reply::Signature(proof)))
            .unwrap();
        if case == "ordinary" {
            assert!(next(&mut a, &lock, cover).is_err());
        } else {
            let Event::Prompt(mut binding) = next(&mut a, &lock, cover).unwrap() else {
                panic!()
            };
            if case == "binding" {
                binding[0] ^= 1;
            }
            let reply = Reply::Pam(binding, SecretBytes::from_slice(b"fixture"));
            let submitted = a.turn(&lock, Some(cover), 5, Some(reply));
            match case {
                "binding" => assert!(submitted.is_err()),
                "denied" => {
                    submitted.unwrap();
                    assert!(next(&mut a, &lock, cover).is_err());
                }
                "pending" => {
                    submitted.unwrap();
                    assert!(a.turn(&lock, None, 5, None).is_err());
                }
                _ => {
                    submitted.unwrap();
                    if delegated {
                        let Event::Challenge(request) = next(&mut a, &lock, cover).unwrap() else {
                            panic!("missing agent proof")
                        };
                        let (name, bytes) = request
                            .signing_input(
                                &ch.statement,
                                expected_agent.as_ref(),
                                remote::Signer::Agent,
                            )
                            .unwrap();
                        let key = if case == "agent_wrong_key" {
                            key
                        } else {
                            PrivateKey::new(KeypairData::Ed25519(delegate.key()), "").unwrap()
                        };
                        let armor = SshSig::sign(&key, name, HashAlg::Sha512, &bytes)
                            .unwrap()
                            .to_pem(LineEnding::LF)
                            .unwrap();
                        let proof = Box::new(Proof::new(armor.as_bytes()).unwrap());
                        a.turn(&lock, Some(cover), 5, Some(Reply::Signature(proof)))
                            .unwrap();
                        if case == "agent_wrong_key" {
                            assert!(next(&mut a, &lock, cover).is_err());
                            drop(a);
                            agent.join().unwrap().unwrap();
                            continue;
                        }
                    }
                    let Event::Authenticated(notice) = next(&mut a, &lock, cover).unwrap() else {
                        panic!()
                    };
                    let mirror = TrialDisplay::outputs()[1].id;
                    display.delay = Some(mirror);
                    display.set_notice(Some(notice)).unwrap();
                    assert!(display.presented().is_none());
                    assert!(display.coverage() == cover);
                    display.complete_mirror(mirror);
                    let receipt = display.receipt();
                    assert!(receipt.presented_lines()[0].contains(if delegated {
                        "Agent 19  |  Frames only"
                    } else {
                        "Account input and frames"
                    }));
                    let (mut remote, streams) = a
                        .open(
                            &lock,
                            cover,
                            5,
                            receipt,
                            sophia_protocol::SeatId::from_raw(1),
                            sophia_protocol::DeviceId::from_raw(99),
                        )
                        .unwrap();
                    assert_eq!(streams.input.is_none(), delegated);
                    assert!(streams.frames.is_some());
                    if matches!(case, "loss" | "notice") {
                        super::super::application_lease_routing::remote_peers(
                            &mut remote,
                            &streams,
                            &lock,
                            &display,
                            case == "notice",
                        );
                    }
                    let mut changed = cover;
                    let mut local = lock.clone();
                    match case {
                        "pause" => {
                            use crate::live_session::operator_trial_display::pause;
                            let motion = sophia_protocol::InputEventPacket {
                                kind: sophia_protocol::InputEventKind::PointerMotion,
                                ..pause(22, false)
                            };
                            let mut events =
                                vec![motion.clone(), pause(22, true), pause(22, false)];
                            let mut held = Default::default();
                            remote.preempt(&mut held, &mut events);
                            assert!(held.is_empty() && events == [motion]);
                        }
                        "loss" => drop(signer.relays.borrow_mut().pop().unwrap()),
                        "agent_loss" | "agent_revoke" => {
                            // Drop custody after the owner check, before the next 9P pump.
                            remote
                                .turn(&lock, Some(cover), 5, |control| {
                                    control.pump()?;
                                    if case == "agent_loss" {
                                        drop(signer.relays.borrow_mut().pop().unwrap());
                                    } else {
                                        f.coordinator.revoke(registration, Instant::now()).unwrap();
                                    }
                                    assert!(control.pump().is_err());
                                    Ok(())
                                })
                                .unwrap();
                        }
                        "notice" => display.clear(),
                        "head" => changed.presented.heads += 1,
                        "local" => {
                            let attempt = local.begin_attempt().unwrap();
                            local.settle(attempt, SessionUnlockVerdict::Rejected);
                        }
                        _ => unreachable!(),
                    }
                    assert!(
                        remote
                            .turn::<()>(&local, Some(changed), 5, |_| panic!("service after loss"))
                            .is_err()
                    );
                    assert!(
                        remote
                            .turn(&lock, Some(cover), 5, DesktopControl::pump)
                            .is_err()
                    );
                    for mut stream in streams.input.into_iter().chain(streams.frames) {
                        stream.set_nonblocking(true).unwrap();
                        assert_eq!(std::io::Read::read(&mut stream, &mut [0]).unwrap(), 0);
                    }
                    assert!(lock.holds_input());
                    drop(remote);
                    agent.join().unwrap().unwrap();
                    continue;
                }
            }
        }
        assert!(a.turn(&lock, Some(cover), 5, None).is_err());
        assert!(matches!(
            lock.phase(),
            SessionLockPhase::Locked { attempt: None, .. }
        ));
        drop(a);
        agent.join().unwrap().unwrap();
    }
    child.request_termination().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while child.poll().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}
