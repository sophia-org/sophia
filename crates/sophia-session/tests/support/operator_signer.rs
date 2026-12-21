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
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::{UnixListener, UnixStream};

const WAIT: Duration = Duration::from_secs(10);

pub(in crate::live_session) fn bounded(stream: UnixStream) -> UnixStream {
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_write_timeout(Some(WAIT)).unwrap();
    stream
}

pub(in crate::live_session) fn read<const N: usize>(wire: &mut UnixStream) -> [u8; N] {
    let mut bytes = [0; N];
    wire.read_exact(&mut bytes).unwrap();
    bytes
}

fn policy(id: u64, key: [u8; 32], expires_unix: u64) -> Policy {
    Policy {
        principal: Principal::ConfinedAgent(NonZeroU64::new(id).unwrap()),
        key,
        expires_unix,
        profile: OperatorProfile::Isolated,
        consent: AssistantConsent::AskEveryTime,
        commands: ControlCatalog {
            generation: 5,
            commands: vec![ControlCommand {
                owner: ControlOwner::Policy,
                name: "focus next".into(),
            }],
        },
        inspection: None,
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
    let resumed = std::env::var("TEST_PHASE").unwrap() == "resume";
    let store = format!("/run/keys/{id}");
    let sibling = if id == 77 { 78 } else { 77 };
    assert!(!std::path::Path::new(&format!("/run/keys/{sibling}")).exists());
    let path = std::path::Path::new(&store).join("fixture");
    let mut seed = [0; 32];
    let mut generation = None;
    let expires = if resumed {
        let mut file = File::open(&path).unwrap();
        let mut word = [0; 8];
        file.read_exact(&mut seed).unwrap();
        file.read_exact(&mut word).unwrap();
        let expires = u64::from_le_bytes(word);
        file.read_exact(&mut word).unwrap();
        generation = Some(u64::from_le_bytes(word));
        expires
    } else {
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut seed)
            .unwrap();
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 120
    };
    let pair = Ed25519Keypair::from_seed(&seed);
    let policy = policy(id, pair.public.0, expires);
    let signer = PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap();
    wire.write_all(&policy.key).unwrap();
    wire.write_all(&expires.to_le_bytes()).unwrap();
    let mut original = None;
    if resumed && id == 78 {
        // A revoked agent never even receives an admission challenge.
        assert_eq!(read::<1>(&mut wire), [1]);
        return;
    }
    for purpose in [Purpose::Enroll, Purpose::Admit] {
        if purpose == Purpose::Enroll && resumed {
            continue;
        }
        let seat = read(&mut wire);
        let session = u64::from_le_bytes(read(&mut wire));
        let launch = u64::from_le_bytes(read(&mut wire));
        let attempt = u64::from_le_bytes(read(&mut wire));
        let nonce = read(&mut wire);
        assert_eq!(
            *original.get_or_insert((seat, session, launch)),
            (seat, session, launch)
        );
        let credential = *generation.get_or_insert(attempt);
        if purpose == Purpose::Admit {
            assert!(attempt > credential);
        } else {
            // Only this child's private test mount in the launcher's tmpfs.
            let mut file = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .unwrap();
            file.write_all(&seed).unwrap();
            file.write_all(&expires.to_le_bytes()).unwrap();
            file.write_all(&credential.to_le_bytes()).unwrap();
        }
        let expected = Statement {
            purpose,
            seat,
            session,
            attempt,
            credential,
            lock_epoch: 0,
            desktop: Desktop::Disposable,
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
        let data = sophia_factotum::operator::message(purpose, expected.binding().unwrap(), nonce);
        let proof = SshSig::sign(
            &signer,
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
    }
    let mut client = AdminClient::over(receive_stream(&wire, b'C')).unwrap();
    assert_eq!(client.commands().unwrap(), policy.commands);
    wire.write_all(b"R").unwrap();
    assert_eq!(read::<1>(&mut wire), [1]);
    assert!(client.commands().is_err());
}

pub(in crate::live_session) fn receive_stream(wire: &UnixStream, expected: u8) -> UnixStream {
    let deadline = Instant::now() + WAIT;
    let mut tag = [0];
    let mut reply = loop {
        match sophia_linux_peer::receive_rights(wire.as_fd(), &mut tag) {
            Ok(r) => break r,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("fixture handoff: {e}"),
        }
    };
    assert_eq!((tag, reply.bytes, reply.count), ([expected], 1, 1));
    UnixStream::from(reply.descriptors[0].take().unwrap())
}

pub(in crate::live_session) fn launch(
    launches: &mut crate::launch_authentication::LaunchCoordinator,
    policy: LaunchPolicy,
    domain: ProtectionDomainSpec,
    spec: ProcessLaunchSpec,
) -> (Registration, ProcessSupervisor, WorkerAuthority, UnixStream) {
    let dir = Scratch::new();
    let listener = UnixListener::bind(dir.0.join("owner")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let domain = domain
        .path(ProtectionPath::read_only_at(&dir.0, "/run/fixture"))
        .unwrap();
    let spec = spec.stdin_null().protection_domain(domain);
    let (registration, mut supervisor, worker) = protected_process(launches, policy, spec);
    let deadline = Instant::now() + WAIT;
    let wire = loop {
        match listener.accept() {
            Ok((stream, _)) => break bounded(stream),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline && supervisor.poll().unwrap().is_none());
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("fixture rendezvous: {e}"),
        }
    };
    let peer = rustix::net::sockopt::socket_peercred(&wire).unwrap();
    assert_eq!(peer.uid, rustix::process::geteuid());
    assert_eq!(
        peer.pid.as_raw_pid() as u32,
        supervisor.protection_evidence().unwrap().peer_pid
    );
    (registration, supervisor, worker, wire)
}

pub(in crate::live_session) fn send_stream(wire: &UnixStream, tag: u8, stream: UnixStream) {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let rights = [stream.as_fd()];
    assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
    assert_eq!(
        sendmsg(
            wire,
            &[std::io::IoSlice::new(&[tag])],
            &mut control,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        1
    );
}

pub(in crate::live_session) fn wait_success(mut supervisor: ProcessSupervisor) {
    let deadline = Instant::now() + WAIT;
    while supervisor.poll().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(supervisor.exit_status().unwrap().success());
}

struct Agent {
    registration: Registration,
    worker: WorkerAuthority,
    supervisor: ProcessSupervisor,
    wire: UnixStream,
    policy: Policy,
}

impl Agent {
    fn spawn(fixture: &mut Fixture, id: u64, keys: &Scratch, resumed: bool) -> Self {
        let dest = format!("/run/keys/{id}");
        let mount = if resumed {
            ProtectionPath::read_only_at(&keys.0, dest)
        } else {
            ProtectionPath::read_write_at(&keys.0, dest)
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
            .env("TEST_PHASE", if resumed { "resume" } else { "initial" });
        let (registration, supervisor, worker, mut wire) =
            launch(&mut fixture.coordinator, fixture_policy(id), domain, spec);
        let policy = policy(id, read(&mut wire), u64::from_le_bytes(read(&mut wire)));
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
        let catalog = &self.policy.commands;
        seat.begin(
            request,
            seat.protected_peer(self.worker.clone()).unwrap(),
            lock,
            catalog,
        )
        .unwrap();
        let ch = challenge(seat, lock, catalog);
        let s = ch.statement;
        let wire = &mut self.wire;
        wire.write_all(&s.seat).unwrap();
        wire.write_all(&s.session.to_le_bytes()).unwrap();
        wire.write_all(&self.registration.launch_generation().to_le_bytes())
            .unwrap();
        wire.write_all(&s.attempt.to_le_bytes()).unwrap();
        wire.write_all(&ch.nonce).unwrap();
        let armor = read_proof(wire);
        seat.submit_proof(s.attempt, &armor).unwrap();
        assert!(
            matches!(progress(seat, lock, catalog).unwrap(), Progress::Verified(proved) if proved == s)
        );
        s
    }

    fn handoff(&mut self, stream: UnixStream) {
        send_stream(&self.wire, b'C', stream);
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
        let catalog = &self.policy.commands;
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
                    &self.policy.commands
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
        wait_success(self.supervisor);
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
    let policy_dir = File::open(&policy.0).unwrap();
    let receipt_dir = File::open(&receipt.0).unwrap();
    let (owner, file) = CheckpointCustodian::create(&policy_dir, &receipt_dir).unwrap();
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
    let mut a = Agent::spawn(&mut f, 77, &ka, false);
    let mut b = Agent::spawn(&mut f, 78, &kb, false);
    let (original_a, original_b) = (a.policy.clone(), b.policy.clone());
    assert_ne!(a.policy.key, b.policy.key);
    for agent in [&mut a, &mut b] {
        let s = agent.prove(&mut seat, &lock, Request::Enroll(agent.policy.clone()));
        display.show(&mut seat);
        assert!(
            seat.settle_visible(
                display.receipt(),
                &s,
                Decision::ConfirmEnrollment,
                &lock,
                &agent.policy.commands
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
                &wrong.policy.commands
            )
            .is_err()
        );
    }
    let old = a.exercise(&mut seat, &mut display, &mut f, &lock, false);
    b.exercise(&mut seat, &mut display, &mut f, &lock, true);
    owner.commit(seat.close_checkpoint().unwrap()).unwrap();
    drop((f, display));

    let mut f = Fixture::new();
    let (owner, file) = CheckpointCustodian::resume(&policy_dir, &receipt_dir).unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Disposable,
        &f.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    let a = Agent::spawn(&mut f, 77, &ka, true);
    let b = Agent::spawn(&mut f, 78, &kb, true);
    assert!(a.policy == original_a && b.policy == original_b);
    assert!(
        seat.settle(&old, Decision::ApproveOnce, &lock, &original_a.commands)
            .is_err()
    );
    for request in [b.request(), Request::Enroll(original_b)] {
        assert!(
            seat.begin(
                request,
                seat.protected_peer(b.worker.clone()).unwrap(),
                &lock,
                &b.policy.commands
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

pub(in crate::live_session) fn read_proof(wire: &mut UnixStream) -> Vec<u8> {
    let len = u32::from_le_bytes(read(wire)) as usize;
    assert!((1..=MAX_PROOF_BYTES).contains(&len));
    let mut armor = vec![0; len];
    wire.read_exact(&mut armor).unwrap();
    armor
}
