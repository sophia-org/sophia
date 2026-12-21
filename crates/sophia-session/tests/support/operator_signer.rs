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
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};

const WAIT: Duration = Duration::from_secs(10);

fn bounded(stream: UnixStream) -> UnixStream {
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_write_timeout(Some(WAIT)).unwrap();
    stream
}

fn read<const N: usize>(wire: &mut UnixStream) -> [u8; N] {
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
    let mut seed = [0; 32];
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut seed)
        .unwrap();
    let pair = Ed25519Keypair::from_seed(&seed);
    let expires = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 120;
    let policy = policy(id, pair.public.0, expires);
    let signer = PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap();
    wire.write_all(&policy.key).unwrap();
    wire.write_all(&expires.to_le_bytes()).unwrap();
    let mut original = None;
    let mut generation = None;
    for purpose in [Purpose::Enroll, Purpose::Admit] {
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
    let mut client = receive_commands(&wire);
    assert_eq!(client.commands().unwrap(), policy.commands);
    wire.write_all(b"R").unwrap();
    assert_eq!(read::<1>(&mut wire), [1]);
    assert!(client.commands().is_err());
}

fn receive_commands(wire: &UnixStream) -> AdminClient {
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
    assert_eq!((tag, reply.bytes, reply.count), (*b"C", 1, 1));
    let stream = UnixStream::from(reply.descriptors[0].take().unwrap());
    AdminClient::over(stream).unwrap()
}

struct Agent {
    registration: Registration,
    worker: WorkerAuthority,
    supervisor: ProcessSupervisor,
    wire: UnixStream,
    policy: Policy,
}

impl Agent {
    fn spawn(fixture: &mut Fixture, id: u64) -> Self {
        let dir = Scratch::new();
        let listener = UnixListener::bind(dir.0.join("owner")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
            .unwrap()
            .path(ProtectionPath::read_only_at(&dir.0, "/run/fixture"))
            .unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(format!("{module}::signing_child"))
            .arg("--ignored")
            .arg("--nocapture")
            .env("TEST_AGENT", id.to_string())
            .stdin_null()
            .protection_domain(domain);
        let (registration, mut supervisor, worker) = protected_process(fixture, id, spec);
        let deadline = Instant::now() + WAIT;
        let mut wire = loop {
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
        let len = u32::from_le_bytes(read(wire)) as usize;
        assert!((1..=MAX_PROOF_BYTES).contains(&len));
        let mut armor = vec![0; len];
        wire.read_exact(&mut armor).unwrap();
        seat.submit_proof(s.attempt, &armor).unwrap();
        assert!(
            matches!(progress(seat, lock, catalog).unwrap(), Progress::Verified(proved) if proved == s)
        );
        s
    }

    fn handoff(&mut self, stream: UnixStream) {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let rights = [stream.as_fd()];
        assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
        assert_eq!(
            sendmsg(
                &self.wire,
                &[std::io::IoSlice::new(b"C")],
                &mut control,
                SendFlags::NOSIGNAL
            )
            .unwrap(),
            1
        );
        drop(stream);
        assert_eq!(read::<1>(&mut self.wire), *b"R");
    }

    fn finish(mut self) {
        self.wire.write_all(&[1]).unwrap();
        let deadline = Instant::now() + WAIT;
        while self.supervisor.poll().unwrap().is_none() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(self.supervisor.exit_status().unwrap().success());
    }
}

#[test]
fn separate_launch_domains_keep_their_own_signing_keys() {
    let mut f = Fixture::new();
    let lock = SessionLockState::new();
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
    let mut display = TrialDisplay::new();
    let mut a = Agent::spawn(&mut f, 77);
    let mut b = Agent::spawn(&mut f, 78);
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
    for mut agent in [a, b] {
        let s = agent.prove(&mut seat, &lock, agent.request());
        let catalog = &agent.policy.commands;
        display.show(&mut seat);
        let indicator = seat
            .settle_visible(display.receipt(), &s, Decision::ApproveOnce, &lock, catalog)
            .unwrap()
            .unwrap();
        display.show(&mut seat);
        let streams = seat
            .presented_visible(display.receipt(), &indicator, None, &lock, catalog)
            .unwrap();
        agent.handoff(streams.commands.unwrap());
        seat.remove(agent.policy.principal);
        assert!(
            seat.begin(
                agent.request(),
                seat.protected_peer(agent.worker.clone()).unwrap(),
                &lock,
                &agent.policy.commands
            )
            .is_err()
        );
        // The child must already see loss on the stream before launch
        // revocation could independently cause the same refusal.
        let registration = agent.registration;
        agent.finish();
        f.coordinator.revoke(registration, Instant::now()).unwrap();
    }
}
