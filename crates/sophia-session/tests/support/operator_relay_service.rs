//! Four identities in a private user namespace. Only the test launcher
//! has the host file. No remote shell, network, login or live keys.
use super::*;
use crate::live_session::operator_process::{read_proof, send_stream};
use crate::live_session::{SessionFactotum, lock_authenticator};
use remote::{Attempt, Cover, Event, Reply};
use sha2::{Digest, Sha256};
use sophia_factotum::operator::Proof;
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    os::{
        fd::AsRawFd,
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    process::Command,
};

fn private(name: &str, bytes: &[u8]) -> File {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(name)
        .unwrap();
    file.write_all(bytes).unwrap();
    File::open(name).unwrap()
}

#[test]
#[ignore = "child of the protected relay launcher"]
fn receive_as_desktop() {
    assert!(File::open("host").is_err());
    assert!(File::open("registration").is_err());
    let mode = std::env::var("CASE").unwrap();
    let socket = io::stdin().as_fd().try_clone_to_owned().unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    let purpose = if mode == "enroll" || mode == "purpose" {
        Purpose::Enroll
    } else {
        Purpose::Admit
    };
    let result = RelayProcess::receive(socket, purpose, end);
    if matches!(mode.as_str(), "device" | "host" | "purpose" | "desktop") {
        assert!(result.is_err());
        return;
    }
    let (_peer, mut owner, _control) = result.unwrap();
    owner.write_all(&[7; 88]).unwrap();
    let mut proof = [0; 5];
    owner.read_exact(&mut proof).unwrap();
    assert_eq!(proof, [1, 0, 0, 0, 7]);
    if mode == "enroll" {
        owner.write_all(&[1]).unwrap();
        return;
    }
    let binding = [15; 32];
    owner.write_all(b"P").unwrap();
    owner.write_all(&binding).unwrap();
    assert_eq!(
        remote::read_verification(&mut owner, &binding)
            .unwrap()
            .as_slice(),
        &[19]
    );
    io::stderr().write_all(b"R").unwrap();
    assert_eq!(owner.read(&mut proof).unwrap(), 0);
}

/// The relay forwards these public facts. The device rebuilds the rest.
fn preamble(owner: &mut UnixStream, s: &Statement, nonce: &[u8; 32]) {
    let packet = [
        s.seat.as_slice(),
        &s.session.to_le_bytes(),
        &s.policy.commands.generation.to_le_bytes(),
        &[0; 8], // no inspection
        nonce,
    ]
    .concat();
    owner.write_all(&packet).unwrap();
}

fn next(a: &mut Attempt<'_>, lock: &SessionLockState, cover: Cover) -> io::Result<Event> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(event) = a.turn(lock, Some(cover), 5, None)? {
            return Ok(event);
        }
        assert!(Instant::now() < end, "no admission event");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Session gets only public SSH keys. Only the streams case gets a grant.
#[test]
#[ignore = "child of the protected relay launcher"]
fn admit_as_desktop() {
    assert!(File::open("pair-host").is_err());
    assert!(File::open("registration").is_err());
    assert_eq!(
        fs::read("/etc/pam.d/sophia-lock").unwrap(),
        b"auth required pam_deny.so\n"
    );
    assert_eq!(
        fs::read("/etc/pam.d/sophia-remote").unwrap(),
        fs::read("pam/sophia-remote").unwrap()
    );
    let env = |name: &str| std::env::var(name).unwrap();
    let inherited =
        |name: &str| sophia_linux_peer::duplicate_inherited_fd(env(name).parse().unwrap()).unwrap();
    let case = env("CASE");
    let altered = case == "altered";
    let checks_pam = matches!(case.as_str(), "permit" | "deny" | "streams");
    let enrollment = io::stdin().as_fd().try_clone_to_owned().unwrap();
    let admission = inherited("ADMISSION");
    let mut signal = UnixStream::from(inherited("SIGNAL"));

    let local = SessionFactotum {
        agent: "/factotum".into(),
        user: "fixture".into(),
        pam_helper: "/pam-helper".into(),
        pam_service: "sophia-lock".into(),
    };
    let wake = sophia_wake::Wake::new().unwrap();
    let (authenticator, service) =
        lock_authenticator::start_session_authenticator(Some(&local), wake.notifier());
    let _authenticator = authenticator.unwrap();
    let mut launches = crate::launch_authentication::LaunchCoordinator::new(
        service,
        super::super::super::lock_provider_factotum::namespaces(),
    );
    let end = Instant::now() + Duration::from_secs(4);
    while !launches.ready() {
        assert!(Instant::now() < end, "local Factotum never became ready");
        launches.poll(Instant::now()).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &launches).unwrap();
    let mut lock = SessionLockState::new();
    let catalog = restart::catalog();
    let soon = || Instant::now() + Duration::from_secs(4);
    let (peer, mut owner, _control) =
        RelayProcess::receive(enrollment, Purpose::Enroll, soon()).unwrap();
    let policy = Policy {
        principal: Principal::HumanDevice(NonZeroU64::new(42).unwrap()),
        key: serde_json::from_str(&env("DEVICE_KEY")).unwrap(),
        expires_unix: env("EXPIRES").parse().unwrap(),
        profile: OperatorProfile::Operator,
        consent: AssistantConsent::AskEveryTime,
        commands: ControlCatalog {
            generation: catalog.generation,
            commands: vec![],
        },
        inspection: None,
        window_access: None,
        desktop_access: Some(DesktopAccess::InputAndFrames),
    };
    seat.begin(Request::Enroll(policy), peer, &lock, &catalog)
        .unwrap();
    let ch = challenge(&mut seat, &lock, &catalog);
    preamble(&mut owner, &ch.statement, &ch.nonce);
    seat.submit_proof(ch.statement.attempt, &read_proof(&mut owner).unwrap())
        .unwrap();
    let Progress::Verified(enrolled) = progress(&mut seat, &lock, &catalog).unwrap() else {
        panic!("missing enrollment verdict")
    };
    seat.settle(&enrolled, Decision::ConfirmEnrollment, &lock, &catalog)
        .unwrap();
    owner.write_all(&[1]).unwrap();

    let verifier = SessionFactotum {
        pam_service: "sophia-remote".into(),
        ..local
    };
    let timeout = Duration::from_secs(3);
    let (_agent, client) = verifier.connect(timeout, Some(timeout)).unwrap();
    let mut review = remote::Seat::Borrowed(&mut seat)
        .review_remote(&enrolled, None, &lock, 10000, verifier.user, || Ok(client))
        .unwrap();
    let mut display = TrialDisplay::new();
    display.set_notice(Some(review.notice())).unwrap();
    review.track(display.receipt()).unwrap();
    let approval = review.confirm(&lock, display.receipt()).unwrap();
    display.clear();
    lock.lock().unwrap();
    let cover = display.lock(lock.cover_epoch().unwrap());
    assert!(lock.observe_covered(Some(cover.presented.epoch), true));

    let (peer, mut owner, control) =
        RelayProcess::receive(admission, Purpose::Admit, soon()).unwrap();
    let mut a = approval.begin(peer, &lock, cover, &catalog).unwrap();
    let Event::Challenge(ch) = next(&mut a, &lock, cover).unwrap() else {
        panic!("missing remote challenge")
    };
    let mut nonce = ch.nonce;
    nonce[0] ^= u8::from(altered);
    preamble(&mut owner, &ch.statement, &nonce);
    let proof = Box::new(Proof::new(&read_proof(&mut owner).unwrap()).unwrap());
    a.turn(&lock, Some(cover), 5, Some(Reply::Signature(proof)))
        .unwrap();
    if altered {
        assert!(next(&mut a, &lock, cover).is_err(), "prompt without proof");
    } else {
        let Event::Prompt(binding) = next(&mut a, &lock, cover).unwrap() else {
            panic!("missing remote prompt")
        };
        owner.write_all(b"P").unwrap();
        owner.write_all(&binding).unwrap();
        let reply = remote::read_verification(&mut owner, &binding).unwrap();
        assert_eq!(reply.as_slice(), b"fixture");
        if checks_pam {
            a.turn(&lock, Some(cover), 5, Some(Reply::Pam(binding, reply)))
                .unwrap();
        }
    }
    if matches!(case.as_str(), "permit" | "streams") {
        let Event::Authenticated(notice) = next(&mut a, &lock, cover).unwrap() else {
            panic!("missing authentication")
        };
        display.set_notice(Some(notice)).unwrap();
        assert!(display.receipt().presented_lines()[0].contains("Remote human 42"));
        assert!(display.coverage() == cover);
        if case == "streams" {
            let (mut remote, streams) = a
                .open(
                    &lock,
                    cover,
                    5,
                    display.receipt(),
                    (
                        sophia_protocol::SeatId::from_raw(1),
                        sophia_protocol::DeviceId::from_raw(99),
                    ),
                    None,
                )
                .unwrap();
            let streams = streams.unwrap();
            send_stream(&control, b'F', streams.frames.unwrap()).unwrap();
            send_stream(&control, b'I', streams.input.unwrap()).unwrap();
            owner.write_all(&[1]).unwrap();

            // Both SDK peers get only the far ends of the device's SSH pumps.
            let device = DesktopStreams {
                frames: Some(agent_io::receive_stream(&signal, b'F')),
                input: Some(agent_io::receive_stream(&signal, b'I')),
            };
            super::super::super::application_lease_routing::remote_peers(
                &mut remote,
                Some(&device),
                &lock,
                &display,
                true,
                &mut signal,
            );
            assert!(remote.relay_live());
            signal.write_all(b"R").unwrap();
            owner
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            assert_eq!(owner.read(&mut [0]).unwrap(), 0);
            for mut socket in [device.frames.unwrap(), device.input.unwrap()] {
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                assert_eq!(socket.read(&mut [0]).unwrap(), 0);
            }
            assert!(!remote.relay_live());
            assert!(
                remote
                    .turn::<()>(&lock, Some(cover), 5, |_| panic!("service after loss"))
                    .is_err()
            );
            assert!(lock.holds_input() && display.coverage() == cover);
            return;
        }
    }
    if case == "deny" {
        assert!(next(&mut a, &lock, cover).is_err(), "PAM denial ignored");
    }
    if altered || case == "deny" {
        // The relay is still connected, so loss did not cause the refusal.
        owner.set_nonblocking(true).unwrap();
        assert_eq!(
            owner.read(&mut [0]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    } else {
        assert!(a.turn(&lock, Some(cover), 5, None).unwrap().is_none());
        signal.write_all(b"R").unwrap();
        // Well inside the lease, so only the lost relay can end the attempt.
        let end = Instant::now() + Duration::from_secs(2);
        while a.turn(&lock, Some(cover), 5, None).is_ok() {
            assert!(Instant::now() < end, "attempt outlived its relay");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(owner.read(&mut [0]).unwrap(), 0);
    }
    assert!(a.turn(&lock, Some(cover), 5, None).is_err());
    assert!(lock.holds_input());
}

/// One enrollment and one admission, each through its own protected relay.
/// The device uses the public test keys in tools/probes/operator_ssh.
fn signed_pair(mode: &str, relay: &[u8]) {
    let host = PrivateKey::new(
        KeypairData::Ed25519(Ed25519Keypair::from_seed(&[3; 32])),
        "",
    )
    .unwrap();
    let digest = Sha256::digest(host.public_key().to_bytes().unwrap());
    let device_key = Ed25519Keypair::from_seed(&[42; 32]).public.0;
    let expires = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    private(
        "pair-host",
        host.to_openssh(LineEnding::LF).unwrap().as_bytes(),
    );
    let profile = serde_json::json!({
        "version": 1, "uid": 11, "gid": 11, "program": "/relay", "sha256": relay,
        "device_key": device_key, "host_key_sha256": digest.as_slice(),
    });
    private("registration", &serde_json::to_vec(&profile).unwrap());
    let start = |purpose| {
        let (transport, client) = UnixStream::pair().unwrap();
        let (guard, socket) = RelayProcess::start(
            File::open("registration").unwrap(),
            File::open("pair-host").unwrap(),
            12,
            purpose,
            transport,
        )
        .unwrap();
        (guard, socket, OwnedFd::from(client))
    };
    let (_enroll, enrollment, first) = start(Purpose::Enroll);
    let (guard, admission, second) = start(Purpose::Admit);

    let (mut signal, ready) = UnixStream::pair().unwrap();
    let mut cmd = if mode == "streams" {
        let (frames, output) = UnixStream::pair().unwrap();
        let (input, events) = UnixStream::pair().unwrap();
        send_stream(&signal, b'F', frames).unwrap();
        send_stream(&signal, b'I', input).unwrap();
        let mut cmd = Command::new("/operator");
        cmd.args(["operator", "1", "enroll,admit", &expires.to_string()])
            .stdin(OwnedFd::from(output))
            .stdout(OwnedFd::from(events));
        cmd
    } else {
        let mut cmd = Command::new("/device");
        cmd.args(["-test.run=^TestRelayOperator$", "-test.timeout=15s"])
            .env("SOPHIA_RELAY_OPERATOR", mode)
            .env("SOPHIA_RELAY_EXPIRES", expires.to_string());
        cmd
    };
    cmd.env("REMOTE_DESKTOP", "1")
        .env("TMPDIR", "/device-tmp")
        .env("ENROLL_TRANSPORT", first.as_raw_fd().to_string())
        .env("ADMIT_TRANSPORT", second.as_raw_fd().to_string())
        .uid(13)
        .gid(13);
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, first, Some(second)).unwrap();
    let mut device = cmd.spawn().unwrap();
    drop(cmd);

    let name = module_path!().split_once("::").unwrap().1;
    let mut cmd = Command::new("/session");
    cmd.args([
        "--exact",
        "--ignored",
        &format!("{name}::admit_as_desktop"),
        "--nocapture",
    ])
    .env("CASE", mode)
    .env("EXPIRES", expires.to_string())
    .env("DEVICE_KEY", serde_json::to_string(&device_key).unwrap())
    .env("ADMISSION", admission.as_raw_fd().to_string())
    .env("SIGNAL", ready.as_raw_fd().to_string())
    .env("TMPDIR", "/session-tmp")
    .env("SOPHIA_DESKTOP_C", "/observe")
    .env("SOPHIA_DESKTOP_RUST", "/keys")
    .uid(12)
    .gid(12)
    .stdin(enrollment);
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, admission, Some(ready.into())).unwrap();
    let mut session = cmd.spawn().unwrap();
    drop(cmd);
    if matches!(mode, "signed" | "permit" | "streams") {
        let mut ack = [0];
        signal.read_exact(&mut ack).unwrap();
        assert_eq!(ack, *b"R");
        drop(guard);
    }
    assert!(session.wait().unwrap().success(), "{mode}");
    assert!(device.wait().unwrap().success(), "{mode}");
    for name in ["registration", "pair-host"] {
        fs::remove_file(name).unwrap();
    }
}

#[test]
#[ignore = "requires the isolated relay launcher and device"]
fn protected_relay() {
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let mut seed = [0; 32];
    assert_eq!(
        rustix::rand::getrandom(&mut seed, rustix::rand::GetRandomFlags::empty()).unwrap(),
        32
    );
    let pair = Ed25519Keypair::from_seed(&seed);
    let host = pair
        .public
        .0
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let key = PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap();
    let digest = Sha256::digest(key.public_key().to_bytes().unwrap());
    private("host", key.to_openssh(LineEnding::LF).unwrap().as_bytes());
    let relay = Sha256::digest(fs::read("/relay").unwrap());
    for mode in [
        "account", "program", "device", "host", "desktop", "purpose", "enroll", "accepted",
        "thread",
    ] {
        let (mut transport, client) = UnixStream::pair().unwrap();
        let mut device = Command::new("/device")
            .args(["-test.run=^TestRelayDevice$", "-test.timeout=8s"])
            .env("SOPHIA_RELAY_TEST", mode)
            .env("SOPHIA_RELAY_HOST", &host)
            .uid(13)
            .gid(13)
            .stdin(OwnedFd::from(client))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut public = [0; 32];
        transport.read_exact(&mut public).unwrap();
        if mode == "device" {
            public[0] ^= 1;
        }
        let mut profile = serde_json::json!({
            "version": 1, "uid": 11, "gid": 11, "program": "/relay", "sha256": relay.as_slice(),
            "device_key": public, "host_key_sha256": digest.as_slice(),
        });
        match mode {
            "account" => profile["uid"] = 12.into(),
            "program" => profile["sha256"][0] = (relay[0] ^ 1).into(),
            "host" => profile["host_key_sha256"][0] = (digest[0] ^ 1).into(),
            _ => {}
        }
        let registration = private("registration", &serde_json::to_vec(&profile).unwrap());
        let purpose = if mode == "enroll" {
            Purpose::Enroll
        } else {
            Purpose::Admit
        };
        let (started, launch) = std::sync::mpsc::channel();
        let (stop, end) = std::sync::mpsc::channel::<()>();
        let parent = std::thread::spawn(move || {
            started
                .send(RelayProcess::start(
                    registration,
                    File::open("host").unwrap(),
                    12,
                    purpose,
                    transport,
                ))
                .unwrap();
            let _ = end.recv();
        });
        let launch = launch.recv().unwrap();
        if matches!(mode, "account" | "program") {
            assert!(launch.is_err());
        } else {
            let (guard, socket) = launch.unwrap();
            if matches!(mode, "purpose" | "desktop") {
                let mut ready = [0];
                device
                    .stdout
                    .as_mut()
                    .unwrap()
                    .read_exact(&mut ready)
                    .unwrap();
                assert_eq!(ready, *b"S");
            }
            let (mut signal, output) = UnixStream::pair().unwrap();
            let name = module_path!().split_once("::").unwrap().1;
            let mut cmd = Command::new("/session");
            cmd.args([
                "--exact",
                "--ignored",
                &format!("{name}::receive_as_desktop"),
                "--nocapture",
            ])
            .uid(if mode == "desktop" { 14 } else { 12 })
            .gid(12)
            .env("CASE", mode)
            .stdin(socket);
            if matches!(mode, "accepted" | "thread") {
                cmd.stderr(OwnedFd::from(output));
            }
            let mut session = cmd.spawn().unwrap();
            drop(cmd);
            if matches!(mode, "accepted" | "thread") {
                let mut ack = [0];
                signal.read_exact(&mut ack).unwrap();
                assert_eq!(ack, *b"R");
                if mode == "thread" {
                    // The guard survives the launching thread.
                    stop.send(()).unwrap();
                } else {
                    drop(guard);
                }
            }
            assert!(session.wait().unwrap().success(), "{mode}");
        }
        drop(stop);
        parent.join().unwrap();
        assert!(device.wait().unwrap().success(), "{mode}");
        fs::remove_file("registration").unwrap();
        eprintln!("protected relay {mode} passed");
    }
    // Root owns the only PAM service in this namespace.
    for mode in ["signed", "altered", "permit", "deny", "streams"] {
        let module = if matches!(mode, "permit" | "streams") {
            "permit"
        } else {
            "deny"
        };
        fs::write(
            "pam/sophia-remote",
            format!("auth required pam_{module}.so\n"),
        )
        .unwrap();
        signed_pair(mode, relay.as_slice());
        eprintln!("protected relay {mode} passed");
    }
}
