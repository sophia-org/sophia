//! Two disposable agents running one binary. Each creates its own key in
//! its protection domain and signs only the two fixed fixture operations.
//! After approval the test launcher provisions a separate 9P stream on
//! the private rendezvous. No descriptor travels on the 9P connection.
use super::*;
use crate::launch_authentication::{Registration, WorkerAuthority};
use crate::live_session::c_sdk_fixture_process::Scratch;
use sophia_factotum::operator::{MAX_PROOF_BYTES, Purpose};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath,
};
use std::fs::File;
use std::io::{Read, Write};

use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;

#[path = "operator_agent_io.rs"]
mod agent_io;
#[path = "operator_exchange.rs"]
mod exchange;
#[path = "operator_presenter_local.rs"]
mod presenter_local;

use crate::live_session::operator_process::{launch, read_proof, send_stream, wait_success};
use agent_io::{bounded, read, receive_stream};
fn policy(id: u64, key: [u8; 32], expires_unix: u64, phase: &str) -> Policy {
    let mut commands = restart::catalog();
    if id == 77 {
        commands.commands.truncate(1);
    }
    Policy {
        principal: Principal::ConfinedAgent(NonZeroU64::new(id).unwrap()),
        key,
        expires_unix,
        // A personal desktop refuses the Isolated profile.
        profile: if fixture_desktop(phase) == Desktop::Personal {
            OperatorProfile::Assistant
        } else {
            OperatorProfile::Isolated
        },
        consent: if phase == "personal-standing" {
            AssistantConsent::AlwaysAllowWhileUnlocked
        } else {
            AssistantConsent::AskEveryTime
        },
        commands,
        inspection: None,
        window_access: None,
        desktop_access: None,
    }
}

fn fixture_desktop(phase: &str) -> Desktop {
    match phase {
        "personal-standing" | "personal-refused" | "personal-resume" | "personal-cancel" => {
            Desktop::Personal
        }
        "initial" | "resume" => Desktop::Disposable,
        _ => panic!("unknown fixture phase"),
    }
}

#[test]
#[ignore = "spawned separately inside each protected test launch"]
fn signing_child() {
    let id = match std::env::var("TEST_AGENT").unwrap().as_str() {
        "77" => 77,
        "78" => 78,
        _ => panic!("unknown fixture principal"),
    };
    let mut wire = bounded(UnixStream::connect("/run/fixture/owner").unwrap());
    let phase = std::env::var("TEST_PHASE").unwrap();
    // A resumed signer keeps its own record of the enrollment generation.
    let resumed = matches!(phase.as_str(), "resume" | "personal-resume");
    let desktop = fixture_desktop(&phase);
    let personal = desktop == Desktop::Personal;
    let store = format!("/run/keys/{id}");
    let sibling = if id == 77 { 78 } else { 77 };
    assert!(!std::path::Path::new(&format!("/run/keys/{sibling}")).exists());
    let path = std::path::Path::new(&store).join("fixture");
    let mut material = zeroize::Zeroizing::new([0; 32]);
    let mut generation = None;
    let expires = if resumed || personal {
        let mut file = File::open(&path).unwrap();
        let mut word = [0; 8];
        file.read_exact(&mut *material).unwrap();
        file.read_exact(&mut word).unwrap();
        let expires = u64::from_le_bytes(word);
        if resumed {
            file.read_exact(&mut word).unwrap();
            generation = Some(u64::from_le_bytes(word));
        }
        expires
    } else {
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut *material)
            .unwrap();
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 120
    };
    let (public, signer) = if personal {
        // The confined requester has only a public key. No signer endpoint.
        assert!(!std::path::Path::new("/tmp/assistant/identity").exists());
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 1);
        (*material, None)
    } else {
        let pair = Ed25519Keypair::from_seed(&material);
        (
            pair.public.0,
            Some(PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap()),
        )
    };
    let mut policy = policy(id, public, expires, &phase);
    wire.write_all(&policy.key).unwrap();
    wire.write_all(&expires.to_le_bytes()).unwrap();
    let mut original = None;
    if resumed && id == 78 {
        // A revoked agent never even receives an admission challenge.
        assert_eq!(read::<1>(&mut wire), [1]);
        return;
    }
    let operations: &[Purpose] = match phase.as_str() {
        "personal-resume" => &[Purpose::Admit, Purpose::Enroll, Purpose::Admit],
        "resume" => &[Purpose::Admit],
        _ => &[Purpose::Enroll, Purpose::Admit],
    };
    for &purpose in operations {
        if purpose == Purpose::Enroll && resumed {
            policy.commands.generation += 1;
            generation = None;
            wire.write_all(b"N").unwrap();
        }
        let seat = read(&mut wire);
        let session = u64::from_le_bytes(read(&mut wire));
        let launch = u64::from_le_bytes(read(&mut wire));
        let attempt = u64::from_le_bytes(read(&mut wire));
        let (epoch, nonce) = if personal {
            let epoch = u64::from_le_bytes(read(&mut wire));
            assert_eq!(
                u64::from_le_bytes(read(&mut wire)),
                policy.commands.generation
            );
            assert_eq!(u64::from_le_bytes(read(&mut wire)), 0);
            (epoch, None)
        } else {
            (0, Some(read(&mut wire)))
        };
        assert_eq!(
            *original.get_or_insert((seat, session, launch)),
            (seat, session, launch)
        );
        let credential = *generation.get_or_insert(attempt);
        if purpose == Purpose::Admit {
            assert!(attempt > credential);
        } else if !personal {
            // Only this child's private test mount in the launcher's tmpfs.
            let mut file = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .unwrap();
            file.write_all(&*material).unwrap();
            file.write_all(&expires.to_le_bytes()).unwrap();
            file.write_all(&credential.to_le_bytes()).unwrap();
        }
        let expected = Statement {
            window: None,
            purpose,
            seat,
            session,
            attempt,
            credential,
            lock_epoch: epoch,
            desktop,
            policy: policy.clone(),
            channel: Channel::Launch {
                principal: id,
                namespace: 2,
                launch,
                audience: 2,
            },
            lease_ms: if purpose == Purpose::Enroll {
                0
            } else {
                10_000
            },
        };
        let binding = expected.binding().unwrap();
        if let Some(signer) = &signer {
            let data = sophia_factotum::operator::message(purpose, binding, nonce.unwrap());
            let proof = SshSig::sign(
                signer,
                sophia_factotum::operator::namespace(purpose),
                HashAlg::Sha512,
                &data,
            )
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap();
            assert!(proof.len() <= MAX_PROOF_BYTES);
            wire.write_all(&(proof.len() as u32).to_le_bytes()).unwrap();
            wire.write_all(proof.as_bytes()).unwrap();
        } else {
            wire.write_all(&binding).unwrap();
        }
        if phase == "personal-cancel" {
            assert_eq!(wire.read(&mut [0]).unwrap(), 0);
            return;
        }
        if phase == "personal-refused" {
            assert_eq!(read::<1>(&mut wire), [1]);
            return;
        }
        if purpose == Purpose::Admit {
            let mut client = AdminClient::over(receive_stream(&wire, b'C')).unwrap();
            assert_eq!(client.commands().unwrap(), policy.commands);
            wire.write_all(b"R").unwrap();
            assert_eq!(read::<1>(&mut wire), [1]);
            assert!(client.commands().is_err());
        }
    }
}

struct Agent {
    registration: Registration,
    worker: WorkerAuthority,
    supervisor: ProcessSupervisor,
    wire: UnixStream,
    policy: Policy,
}

impl Agent {
    /// Only the `initial` phase may write its key store.
    fn spawn(fixture: &mut Fixture, id: u64, keys: &Scratch, phase: &str) -> Self {
        let dest = format!("/run/keys/{id}");
        let mount = if phase == "initial" {
            ProtectionPath::read_write_at(&keys.0, dest)
        } else {
            ProtectionPath::read_only_at(&keys.0, dest)
        };
        let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
            .unwrap()
            .path(mount)
            .unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(format!("{module}::signing_child"))
            .arg("--ignored")
            .arg("--nocapture")
            .env("TEST_AGENT", id.to_string())
            .env("TEST_PHASE", phase);
        let (registration, supervisor, worker, mut wire, _) = launch(
            &mut fixture.coordinator,
            fixture_policy(id),
            domain,
            spec,
            false,
        )
        .unwrap();
        let policy = policy(
            id,
            read(&mut wire),
            u64::from_le_bytes(read(&mut wire)),
            phase,
        );
        Self {
            registration,
            worker,
            supervisor,
            wire,
            policy,
        }
    }

    fn request(&self) -> Request {
        Request::Admit {
            principal: self.policy.principal,
            lease_ms: 10_000,
        }
    }

    fn prove(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        request: Request,
    ) -> Statement {
        let catalog = &restart::catalog();
        seat.begin(
            request,
            seat.protected_peer(self.worker.clone()).unwrap(),
            lock,
            catalog,
        )
        .unwrap();
        let ch = challenge(seat, lock, catalog);
        Self::send_challenge(&mut self.wire, self.registration.launch_generation(), &ch);
        let armor = read_proof(&mut self.wire).unwrap();
        let s = ch.statement;
        seat.submit_proof(s.attempt, &armor).unwrap();
        assert!(
            matches!(progress(seat, lock, catalog).unwrap(), Progress::Verified(proved) if proved == s)
        );
        s
    }

    fn send_challenge(wire: &mut UnixStream, launch: u64, ch: &Challenge) {
        let s = &ch.statement;
        wire.write_all(&s.seat).unwrap();
        wire.write_all(&s.session.to_le_bytes()).unwrap();
        wire.write_all(&launch.to_le_bytes()).unwrap();
        wire.write_all(&s.attempt.to_le_bytes()).unwrap();
        wire.write_all(&ch.nonce).unwrap();
    }

    fn handoff(&mut self, stream: UnixStream) {
        send_stream(&self.wire, b'C', stream).unwrap();
        assert_eq!(read::<1>(&mut self.wire), *b"R");
    }

    fn exercise(
        mut self,
        seat: &mut AuthenticatedSeat,
        display: &mut TrialDisplay,
        f: &mut Fixture,
        lock: &SessionLockState,
        remove: bool,
    ) -> Statement {
        let s = self.prove(seat, lock, self.request());
        let catalog = &restart::catalog();
        display.show(seat);
        let indicator = seat
            .settle_visible(display.receipt(), &s, Decision::ApproveOnce, lock, catalog)
            .unwrap()
            .unwrap();
        display.show(seat);
        let streams = seat
            .presented_visible(display.receipt(), &indicator, None, lock, catalog)
            .unwrap();
        self.handoff(streams.commands.unwrap());
        if remove {
            seat.remove(self.policy.principal);
            assert!(
                seat.begin(
                    self.request(),
                    seat.protected_peer(self.worker.clone()).unwrap(),
                    lock,
                    catalog
                )
                .is_err()
            );
        } else {
            seat.interrupt();
        }
        // The child must already see loss on the stream before launch
        // revocation could independently cause the same refusal.
        let registration = self.registration;
        self.finish();
        f.coordinator.revoke(registration, Instant::now()).unwrap();
        s
    }

    fn finish(mut self) {
        self.wire.write_all(&[1]).unwrap();
        wait_success(self.supervisor).unwrap();
    }
}

#[test]
fn separate_launch_domains_keep_their_own_signing_keys() {
    let module = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{module}::restart_owner"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "called only in a private user namespace with a fresh tmpfs"]
fn restart_owner() {
    restart::assert_offline();
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(std::env::temp_dir(), std::path::Path::new("/tmp"));
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    // Linux TMPFS_MAGIC. No test keys on a persistent filesystem.
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);
    let (ka, kb) = (Scratch::new(), Scratch::new());
    let (policy, receipt) = (Scratch::new(), Scratch::new());
    let scope = checkpoint_scope(Desktop::Disposable);
    let policy_dir = File::open(&policy.0).unwrap();
    let receipt_dir = File::open(&receipt.0).unwrap();
    let (owner, file) = scope.create(&policy_dir, &receipt_dir).unwrap();
    let mut f = Fixture::new();
    let lock = SessionLockState::new();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Disposable,
        &f.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    let mut display = TrialDisplay::new();
    let mut a = Agent::spawn(&mut f, 77, &ka, "initial");
    let mut b = Agent::spawn(&mut f, 78, &kb, "initial");
    let (original_a, original_b) = (a.policy.clone(), b.policy.clone());
    assert_ne!(a.policy.key, b.policy.key);
    let catalog = restart::catalog();
    assert_eq!(a.policy.commands.commands.len(), 1);
    assert_eq!(a.policy.commands.commands[0].name, "focus next");
    assert_eq!(b.policy.commands, catalog);
    assert_eq!(catalog.commands.len(), 2);
    for agent in [&mut a, &mut b] {
        let s = agent.prove(&mut seat, &lock, Request::Enroll(agent.policy.clone()));
        display.show(&mut seat);
        let Channel::Launch {
            principal,
            namespace,
            audience,
            ..
        } = s.channel
        else {
            panic!("expected local signer")
        };
        assert_eq!(
            display.receipt().presented_lines()[4],
            format!("Local launch {principal}  |  Namespace {namespace}  |  Audience {audience}")
        );
        assert!(
            seat.settle_visible(
                display.receipt(),
                &s,
                Decision::ConfirmEnrollment,
                &lock,
                &catalog
            )
            .unwrap()
            .is_none()
        );
    }
    for (request, wrong) in [(a.request(), &b), (b.request(), &a)] {
        assert!(
            seat.begin(
                request,
                seat.protected_peer(wrong.worker.clone()).unwrap(),
                &lock,
                &catalog
            )
            .is_err()
        );
    }
    let old = a.exercise(&mut seat, &mut display, &mut f, &lock, false);
    b.exercise(&mut seat, &mut display, &mut f, &lock, true);
    owner.commit(seat.close_checkpoint().unwrap()).unwrap();
    drop((f, display));

    let mut f = Fixture::new();
    let (owner, file) = scope.resume(&policy_dir, &receipt_dir).unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Disposable,
        &f.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    let a = Agent::spawn(&mut f, 77, &ka, "resume");
    let b = Agent::spawn(&mut f, 78, &kb, "resume");
    assert!(a.policy == original_a && b.policy == original_b);
    assert!(
        seat.settle(&old, Decision::ApproveOnce, &lock, &catalog)
            .is_err()
    );
    for request in [a.request(), b.request(), Request::Enroll(original_b)] {
        assert!(
            seat.begin(
                request,
                seat.protected_peer(b.worker.clone()).unwrap(),
                &lock,
                &catalog
            )
            .is_err()
        );
    }
    let registration = b.registration;
    b.finish();
    f.coordinator.revoke(registration, Instant::now()).unwrap();
    let new = a.exercise(&mut seat, &mut TrialDisplay::new(), &mut f, &lock, true);
    assert_ne!(old.seat, new.seat);
    assert!(old.attempt < new.attempt);
    assert_eq!(old.credential, new.credential);
    owner.commit(seat.close_checkpoint().unwrap()).unwrap();
}
