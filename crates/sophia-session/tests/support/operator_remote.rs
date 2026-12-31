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

#[test]
fn verification_requires_the_whole_bound_response() {
    let binding = [7; 32];
    let parse = |length: u16, body: &[u8], expected| {
        let packet = [binding.as_slice(), &length.to_le_bytes(), body].concat();
        remote::read_verification(&mut packet.as_slice(), &expected)
    };
    assert!(parse(1, b"x", [8; 32]).is_err());
    assert!(parse(0, b"", binding).is_err());
    assert!(parse(1, b"\0", binding).is_err());
    assert!(parse(2, b"x", binding).is_err());
    assert!(parse(513, &[1; 513], binding).is_err());
    assert_eq!(
        parse(512, &[1; 512], binding).unwrap().as_slice(),
        &[1; 512]
    );
}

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
    use crate::live_session::operator_process::{launch, read, read_proof, wait_success};
    use sophia_runtime::{
        ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec, ProtectionPath,
    };
    use std::io::Write;
    let mut domain =
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient]).unwrap();
    for (key, dest) in [
        ("SOPHIA_DESKTOP_C", "/reader-c"),
        ("SOPHIA_DESKTOP_RUST", "/reader-rust"),
    ] {
        domain = domain
            .path(ProtectionPath::read_only_at(
                std::env::var_os(key).unwrap(),
                dest,
            ))
            .unwrap();
    }
    let module = module_path!()
        .split_once("::")
        .unwrap()
        .1
        .rsplit_once("::")
        .unwrap()
        .0;
    let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(format!("{module}::remote_agent::confined_child"))
        .arg("--ignored")
        .arg("--nocapture")
        .env("TEST_EXPIRES", s.policy.expires_unix.to_string());
    let (registration, child, worker, mut wire, _) =
        launch(&mut f.coordinator, fixture_policy(77), domain, spec, false).unwrap();
    let policy = remote_agent::policy(read(&mut wire).unwrap(), s.policy.expires_unix);
    seat.begin(
        Request::Enroll(policy),
        seat.protected_peer(worker.clone()).unwrap(),
        &unlocked,
        &catalog,
    )
    .unwrap();
    let ch = challenge(&mut seat, &unlocked, &catalog);
    wire.write_all(&ch.statement.seat).unwrap();
    wire.write_all(&ch.statement.session.to_le_bytes()).unwrap();
    wire.write_all(&registration.launch_generation().to_le_bytes())
        .unwrap();
    wire.write_all(&ch.nonce).unwrap();
    seat.submit_proof(ch.statement.attempt, &read_proof(&mut wire).unwrap())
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
        // Let the confined peer finish before waiting out leases on the human seat.
        "agent_wrong_key",
        "agent_loss",
        "agent_revoke",
        "replaced",
        "ordinary",
        "binding",
        "denied",
        "pending",
        "loss",
        "verifier_loss",
        "head",
        "local",
        "local_accept",
        "notice",
        "pause",
        "expired_pending",
        "expired_active",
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
        let mut helper: std::path::PathBuf =
            std::env::var_os("SOPHIA_REMOTE_PAM_HELPER").unwrap().into();
        let lease = Duration::from_millis(if case.starts_with("expired") {
            2000
        } else {
            10000
        });
        if case == "expired_pending" {
            // The real helper would accept, but only after the lease ends.
            use std::os::unix::fs::PermissionsExt;
            let slow = scratch.0.join("slow-helper");
            std::os::unix::fs::symlink(&helper, scratch.0.join("slow-helper.real")).unwrap();
            std::fs::write(&slow, "#!/bin/sh\nsleep 2.5\nexec \"$0.real\" \"$@\"\n").unwrap();
            std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o700)).unwrap();
            helper = slow;
        }
        let config = AgentConfig {
            settings: Settings {
                owner: "fixture".into(),
                pam_service: "sophia-remote".into(),
            },
            helper: PamHelper {
                path: helper,
                confdir: Some(scratch.0.clone()),
                deadline: Duration::from_secs(3),
            },
            workers: 1,
        };
        let (client, server) = UnixStream::pair().unwrap();
        let verifier = (case == "verifier_loss").then(|| server.try_clone().unwrap());
        let agent = std::thread::spawn(move || serve(config, server));
        let delegated = case.starts_with("agent_");
        let selected = delegated.then(|| (agent_record.policy.principal, worker.clone()));
        let mut review = seat
            .review_remote(
                &s,
                selected,
                &unlocked,
                lease.as_millis() as u64,
                "fixture".into(),
                client,
            )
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
        // The deadline lies between these two instants plus the lease.
        let earliest = Instant::now() + lease;
        let mut a = approval
            .begin(signer.peer(), &lock, cover, &catalog)
            .unwrap();
        let latest = Instant::now() + lease;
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
                "expired_pending" => {
                    submitted.unwrap();
                    assert!(
                        next(&mut a, &lock, cover).is_err(),
                        "PAM outlived the lease"
                    );
                    assert!(Instant::now() >= earliest, "refused before expiry");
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
                        let armor = if case == "agent_wrong_key" {
                            SshSig::sign(&key, name, HashAlg::Sha512, &bytes)
                                .unwrap()
                                .to_pem(LineEnding::LF)
                                .unwrap()
                                .into_bytes()
                        } else {
                            let Channel::Ssh { session_id, .. } = &ch.statement.channel else {
                                panic!()
                            };
                            wire.write_all(&ch.statement.attempt.to_le_bytes()).unwrap();
                            wire.write_all(&session_id[..8]).unwrap();
                            wire.write_all(&request.nonce).unwrap();
                            read_proof(&mut wire).unwrap()
                        };
                        let proof = Box::new(Proof::new(&armor).unwrap());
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
                            (
                                sophia_protocol::SeatId::from_raw(1),
                                sophia_protocol::DeviceId::from_raw(99),
                            ),
                            delegated.then_some(&wire),
                        )
                        .unwrap();
                    assert_eq!(streams.is_none(), delegated);
                    if delegated || matches!(case, "loss" | "notice") {
                        super::super::application_lease_routing::remote_peers(
                            &mut remote,
                            streams.as_ref(),
                            &lock,
                            &display,
                            case == "notice",
                            &mut wire,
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
                        "expired_active" => {
                            remote
                                .turn(&lock, Some(cover), 5, DesktopControl::pump)
                                .unwrap();
                            // Idle past the deadline. Only time changes.
                            std::thread::sleep(latest.saturating_duration_since(Instant::now()));
                            assert!(remote.relay_live());
                        }
                        "loss" => signer.disconnect(),
                        "verifier_loss" => {
                            assert!(remote.relay_live());
                            verifier
                                .as_ref()
                                .unwrap()
                                .shutdown(std::net::Shutdown::Write)
                                .unwrap();
                        }
                        "agent_loss" | "agent_revoke" => {
                            // Drop custody after the owner check, before the next 9P pump.
                            remote
                                .turn(&lock, Some(cover), 5, |control| {
                                    control.pump()?;
                                    if case == "agent_loss" {
                                        signer.disconnect();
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
                        "local_accept" => {
                            let attempt = local.begin_attempt().unwrap();
                            assert!(
                                remote
                                    .turn::<()>(&local, Some(cover), 5, |_| {
                                        panic!("service during local authentication")
                                    })
                                    .is_err()
                            );
                            local.settle(attempt, SessionUnlockVerdict::Accepted);
                            assert!(matches!(local.phase(), SessionLockPhase::Unlocking { .. }));
                        }
                        _ => unreachable!(),
                    }
                    let end = remote
                        .turn::<()>(&local, Some(changed), 5, |_| panic!("service after loss"))
                        .unwrap_err();
                    assert_eq!(
                        end.kind() == std::io::ErrorKind::TimedOut,
                        case == "expired_active",
                        "{case}: {end}"
                    );
                    let ended = remote
                        .turn::<()>(&lock, Some(cover), 5, |_| panic!("service after stop"))
                        .unwrap_err();
                    assert_eq!(ended.kind(), std::io::ErrorKind::PermissionDenied);
                    if delegated {
                        assert_eq!(read::<1>(&mut wire).unwrap(), *b"X");
                    }
                    for mut stream in streams
                        .into_iter()
                        .flat_map(|s| s.input.into_iter().chain(s.frames))
                    {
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
    wait_success(child).unwrap();
}
