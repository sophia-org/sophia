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
    let module = module_path!().split_once("::").unwrap().1;
    let result = Command::new("/usr/bin/timeout")
        .args([
            "55s",
            "/usr/bin/bwrap",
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
            "--tmpfs",
            "/tmp",
            "--chdir",
            "/tmp",
            "--ro-bind",
            &std::env::var("SOPHIA_ASSISTANT_SIGNER_PEER").unwrap(),
            isolated::BINARY,
            "--ro-bind",
            &std::env::var("SOPHIA_ASSISTANT_REQUESTER_PEER").unwrap(),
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
            &format!("{module}::registered_launcher"),
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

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
        let mut signer = owner
            .attach_registered_assistant(registration(PROGRAM, digest), control, deadline)
            .unwrap();
        let (mut presenter, console) = owner.assistant_presenter().unwrap();
        let (stopped, signal) = UnixStream::pair().unwrap();
        let worker = std::thread::spawn(move || {
            let start = presenter.startup(deadline).unwrap();
            assert_eq!(start.last_attempt, if resumed { 3 } else { 0 });
            signer.start(start, 0, deadline).unwrap();
            let (policy, credential) = if let Some((prior, _)) = restored {
                assert!(prior.consent == AssistantConsent::AskEveryTime);
                // The WM has replaced its catalog. A stale invocation must
                // neither reach the requester nor prevent explicit reapproval.
                signer
                    .arm(
                        SignerInstruction::Admit { lease_ms: 10_000 },
                        Instant::now() + Duration::from_millis(500),
                    )
                    .unwrap();
                assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Idle);
                signer
                    .arm(SignerInstruction::ReapproveCatalog, deadline)
                    .unwrap();
                let review = presenter.review(deadline).unwrap().unwrap();
                let s = review.reapprove_catalog(&prior, source).unwrap().unwrap();
                assert_eq!(s.attempt, 4);
                assert_eq!(s.policy.commands.generation, 6);
                assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Enrolled);
                (s.policy, s.credential)
            } else {
                signer.arm(SignerInstruction::Enroll, deadline).unwrap();
                let review = presenter.review(deadline).unwrap().unwrap();
                let mut s = review.enroll_assistant().unwrap().unwrap();
                assert_eq!(signer.collect(deadline).unwrap(), SignerOutcome::Enrolled);
                assert!(s.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked);
                admit_proof(&mut signer, deadline);
                let review = presenter.review(deadline).unwrap().unwrap();
                assert!(!review.asks_each_time());
                review
                    .admit_assistant(
                        s.policy.clone(),
                        s.credential,
                        s.channel,
                        10_000,
                        Decision::InvokeStandingAssistant,
                    )
                    .unwrap()
                    .unwrap();
                // Fixture barrier only. No second intent until stop has finished.
                assert_eq!(read::<1>(&mut bounded(stopped)), *b"!");
                s.policy.consent = AssistantConsent::AskEveryTime;
                (s.policy, s.credential)
            };
            admit_proof(&mut signer, deadline);
            let review = presenter.review(deadline).unwrap().unwrap();
            assert!(review.asks_each_time());
            assert_eq!(review.attempt(), if resumed { 5 } else { 3 });
            let launch = review.launch_generation().unwrap().get();
            let channel = Channel::Launch {
                principal: 77,
                namespace: 2,
                launch,
                audience: 2,
            };
            assert!(
                review
                    .admit_assistant(policy, credential, channel, 10_000, Decision::ApproveOnce)
                    .unwrap()
                    .is_some()
            );
            (presenter, signer)
        });
        let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let mut cmd = checkpoint_command(&format!("{module}::registered_session"));
        if !resumed {
            cmd.stderr(OwnedFd::from(signal));
        }
        owner
            .with_owner_keyboard(node.into())
            .unwrap()
            .run_session(file, &console, cmd)
            .unwrap();
        drop(worker.join().unwrap());
        assert!(process.wait().unwrap().success());
    }
}

#[test]
#[ignore = "private seat started by registered_launcher"]
fn registered_session() {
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
    owner::review::pin_handoff(&mut seat);
    assert!(!std::path::Path::new("/tmp/assistant").exists());
    let mut display = TrialDisplay::new();
    let lock = SessionLockState::new();
    let mut catalog = restart::catalog();
    if resumed {
        catalog.generation += 1;
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut gestures = 0;
    let mut standing = !resumed;
    let mut confirmed = false;
    loop {
        assert!(Instant::now() < deadline);
        seat.observe(&lock, catalog.generation);
        let shown = if seat.needs_notice() {
            seat.present_on(&mut display).unwrap()
        } else {
            None
        };
        let prompt = shown.is_some();
        agent.turn(&mut seat, &lock, &catalog, shown, None).unwrap();
        if !seat.reviewing_locally() {
            confirmed = false;
        }
        if prompt && !confirmed && seat.reviewing_locally() && (!standing || gestures == 0) {
            owner::review::confirm(&mut seat);
            gestures += 1;
            confirmed = true;
        }
        if let Some(ticket) = seat.try_request(&lock, catalog.generation) {
            assert_eq!(ticket.command.name, "focus next");
            if standing {
                assert_eq!(gestures, 1);
                assert!(seat.stop_current());
                assert!(!ticket.claim());
                standing = false;
                io::stderr().write_all(b"!").unwrap();
                continue;
            }
            assert_eq!(gestures, 2);
            if resumed {
                use crate::live_session::tests::session_config_tests::isolated_session_config;
                use crate::live_session::{LiveControlState, PersistentLiveLayout};
                let mut config = isolated_session_config(&["--no-config".into()]).unwrap();
                let mut controls = LiveControlState::start(&mut config);
                controls.operator = Some(seat);
                controls.signature = Some((1, 1, true));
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
