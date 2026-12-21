//! A real confined requester. The test holds the signer's response back.
use super::*;
use std::os::fd::AsFd;

#[test]
fn local_proof_is_bound_to_the_launch_and_cancellable_between_fragments() {
    let module = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{module}::exchange_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "runs with a private tmpfs and a namespace-root checkpoint"]
fn exchange_child() {
    for case in [
        "stop", "lock", "catalog", "exit", "digest", "length", "zero", "extra", "invalid", "valid",
    ] {
        check(case);
    }
}

fn check(case: &str) {
    let mut f = Fixture::new();
    let mut lock = SessionLockState::new();
    let signer = Signer::new(77);
    let key = signer.key().public.0;
    let keys = Scratch::new();
    let expires = 4_102_444_800u64;
    std::fs::write(
        keys.0.join("fixture"),
        [key.as_slice(), &expires.to_le_bytes()].concat(),
    )
    .unwrap();
    let phase = if case == "valid" {
        "personal-refused"
    } else {
        "personal-cancel"
    };
    let agent = Agent::spawn(&mut f, 77, &keys, phase);
    let mut policy = agent.policy.clone();
    if case == "digest" {
        policy.commands.commands[0].name = "focus previous".into();
    }
    let catalog = &policy.commands;
    let file = File::options()
        .mode(0o600)
        .read(true)
        .write(true)
        .create_new(true)
        .open(case)
        .unwrap();
    let (mut child, mut barrier, endpoint, mut retained) = owner::creator_pair();
    let (mut presenter, console) = OwnerPresenter::pair().unwrap();
    let mut seat =
        handoff::with_channels(1, &[(77, key, endpoint.as_fd())], file.as_fd(), &console)
            .unwrap()
            .open(Desktop::Personal, &f.coordinator)
            .unwrap();
    drop(endpoint);
    owner::review::pin_handoff(&mut seat);
    let deadline = Instant::now() + Duration::from_secs(4);
    let startup = presenter.startup(deadline).unwrap();
    let begin = |seat: &mut AuthenticatedSeat, wire: &UnixStream, lock: &SessionLockState| {
        seat.begin_assistant(
            Request::Enroll(policy.clone()),
            agent.worker.clone(),
            wire,
            lock,
            catalog,
        )
    };
    let (wrong, _other) = UnixStream::pair().unwrap();
    assert!(begin(&mut seat, &wrong, &lock).is_err());
    assert!(
        seat.begin(
            Request::Enroll(policy.clone()),
            seat.protected_peer(agent.worker.clone()).unwrap(),
            &lock,
            catalog
        )
        .is_err()
    );
    begin(&mut seat, &agent.wire, &lock).unwrap();
    // Cancelling before the challenge has left Session must cost no link.
    assert!(seat.stop_current());
    begin(&mut seat, &agent.wire, &lock).unwrap();
    retained.set_nonblocking(true).unwrap();
    let mut request = [0; 104];
    loop {
        assert!(Instant::now() < deadline, "{case}");
        let result = seat.poll(&lock, catalog);
        if result.is_err() {
            assert_eq!(case, "digest");
            assert_eq!(retained.read(&mut request).unwrap(), 0);
            break;
        }
        assert!(result.unwrap().is_none());
        match retained.read(&mut request) {
            Ok(104) => break,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1))
            }
            other => panic!("{case}: {other:?}"),
        }
    }
    let exit = |child: &mut std::process::Child, barrier: &mut UnixStream| {
        barrier.write_all(b"X").unwrap();
        assert!(child.wait().unwrap().success());
    };
    if case != "digest" {
        let statement = Statement {
            purpose: Purpose::Enroll,
            seat: startup.seat,
            session: startup.session,
            attempt: 2,
            credential: 2,
            lock_epoch: 0,
            desktop: Desktop::Personal,
            policy: policy.clone(),
            window: None,
            lease_ms: 0,
            channel: Channel::Launch {
                principal: 77,
                namespace: 2,
                launch: agent.registration.launch_generation(),
                audience: 2,
            },
        };
        assert!(request[40..72] == statement.binding().unwrap());
        let mut armor = signer.sign(&Challenge {
            statement,
            nonce: request[72..].try_into().unwrap(),
        });
        assert!(seat.submit_proof(2, &armor).is_err());
        if case == "invalid" {
            armor[0] = b'!';
        }
        let size = match case {
            "length" => MAX_PROOF_BYTES + 1,
            "zero" => 0,
            _ => armor.len(),
        };
        let len = (size as u32).to_le_bytes();
        retained.write_all(&len[..2]).unwrap();
        for _ in 0..8 {
            assert!(seat.poll(&lock, catalog).unwrap().is_none());
        }
        retained.write_all(&len[2..]).unwrap();
        if matches!(case, "length" | "zero") {
            assert!(seat.poll(&lock, catalog).is_err());
        } else {
            assert!(seat.poll(&lock, catalog).unwrap().is_none());
            retained.write_all(&armor[..7]).unwrap();
            assert!(seat.poll(&lock, catalog).unwrap().is_none());
            if case == "exit" {
                exit(&mut child, &mut barrier);
            }
            retained.write_all(&armor[7..]).unwrap();
            match case {
                "lock" => {
                    lock.lock().unwrap();
                    seat.observe(&lock, catalog.generation);
                    let attempt = lock.begin_attempt().unwrap();
                    lock.settle(attempt, SessionUnlockVerdict::Accepted);
                    assert!(lock.observe_unlocked(true));
                }
                "stop" => assert!(seat.stop_current()),
                "catalog" => seat.observe(&lock, catalog.generation + 1),
                "extra" => retained.write_all(b"!").unwrap(),
                "exit" | "valid" | "invalid" => (),
                _ => unreachable!(),
            }
            if case == "invalid" {
                assert!(progress(&mut seat, &lock, catalog).is_err());
            } else if case == "valid" {
                assert!(matches!(
                    progress(&mut seat, &lock, catalog).unwrap(),
                    Progress::Verified(_)
                ));
                assert!(seat.needs_notice());
                assert!(seat.stop_current());
                let ack = read::<9>(&mut retained);
                assert_eq!(ack[..8], 2u64.to_le_bytes());
                assert_eq!(ack[8], 0);
            } else {
                assert!(seat.poll(&lock, catalog).is_err());
                assert!(seat.submit_proof(2, &armor).is_err());
            }
        }
    }
    assert!(!seat.needs_notice() && !seat.stop_current());
    if case != "valid" {
        assert!(begin(&mut seat, &agent.wire, &lock).is_err());
        match retained.read(&mut [0]) {
            Ok(0) => (),
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => (),
            other => panic!("{case}: {other:?}"),
        }
    }
    if case != "exit" {
        exit(&mut child, &mut barrier);
    }
    let registration = agent.registration;
    if case == "valid" {
        agent.finish();
    } else {
        wait_success(agent.supervisor).unwrap();
    }
    f.coordinator.revoke(registration, Instant::now()).unwrap();
}
