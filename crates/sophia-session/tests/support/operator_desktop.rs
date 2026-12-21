//! Disposable Session with a supervised signing agent and no public endpoint.
#[path = "operator_desktop_ssh.rs"]
mod ssh;
use super::operator_admission::{
    Signer, TrialDisplay,
    signer::{bounded, launch, read, read_proof, receive_stream, send_stream, wait_success},
};
use super::*;
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, WorkerAuthority};
use crate::operator::*;
use crate::session_lock::SessionLockState;
use sophia_9p_client::client::{Client, ClientLimits};
use sophia_factotum::operator::Purpose;
use sophia_protocol::{ControlCatalog, ControlOutcome, ControlOwner, inspection::*};
use sophia_runtime::{
    AdminClient, OperatorProfile, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath,
};
use std::io::{Read, Write};
use std::num::NonZeroU64;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

const PRINCIPAL: Principal = Principal::ConfinedAgent(NonZeroU64::new(42).unwrap());

fn request() -> Request {
    Request::Admit {
        principal: PRINCIPAL,
        lease_ms: 10_000,
    }
}

fn policy(key: [u8; 32], commands: ControlCatalog, inspection: u64) -> Policy {
    Policy {
        principal: PRINCIPAL,
        key,
        expires_unix: std::env::var("TRIAL_EXPIRES").unwrap().parse().unwrap(),
        profile: OperatorProfile::Isolated,
        consent: AssistantConsent::AskEveryTime,
        commands,
        inspection: Some(NonZeroU64::new(inspection).unwrap()),
    }
}

enum Event {
    Launched(Box<ProcessSupervisor>, UnixStream, u64),
    Challenge(Box<Challenge>),
    Enrolled,
    Granted(OperatorStreams),
    Stopped,
}

enum Reply {
    Relay(Box<(Peer, [u8; 32])>),
    Proof(u64, Vec<u8>),
    Stop,
    Disconnected,
}

#[derive(PartialEq)]
enum Phase {
    Waiting,
    Proving,
    Active,
    Stopped,
}

struct Trial {
    handoff: Option<SessionHandoff>,
    enrolled: bool,
    console: UnixStream,
    indicator: Option<Box<Indicator>>,
    agent: Option<(WorkerAuthority, [u8; 32])>,
    scope: Vec<String>,
    events: SyncSender<Event>,
    replies: Receiver<Reply>,
    wake: Option<sophia_wake::Notifier>,
    phase: Phase,
}

impl OperatorHost for Trial {
    fn disposable_display(&self) -> Option<Box<dyn OperatorDisplay>> {
        Some(Box::new(TrialDisplay::new()))
    }

    fn validate(
        &self,
        config: &PersistentXtermSessionConfig,
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert!(
            !config.native_scanout
                && config.input_devices.is_empty()
                && config.input_seat.is_none()
        );
        assert!(
            config
                .max_runtime
                .is_some_and(|d| d <= Duration::from_secs(60))
        );
        assert!(!config.admit_xtest && config.factotum.is_some());
        assert_ne!(
            config.control_access,
            sophia_config::DesktopControlAccess::HostAdmin
        );
        assert_ne!(
            config.inspection_access,
            sophia_config::DesktopInspectionAccess::HostAdmin
        );
        Ok(())
    }

    fn connect(
        &mut self,
        launches: &mut LaunchCoordinator,
        namespace: sophia_protocol::NamespaceId,
        wake: sophia_wake::Notifier,
    ) -> Result<AuthenticatedSeat, Box<dyn std::error::Error>> {
        let mut domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])?;
        for peer in ["command-peer", "observe-peer"] {
            let path = format!("/build/{peer}");
            if std::path::Path::new(&path).is_file() {
                domain = domain.path(ProtectionPath::read_only_at(path, format!("/{peer}")))?;
            }
        }
        let relay = std::path::Path::new("/build/ssh-relay").is_file();
        if relay {
            domain = domain
                .path(ProtectionPath::read_only_at(
                    "/build/ssh-relay",
                    "/ssh-operator",
                ))?
                .path(ProtectionPath::read_only_at("/probe/passwd", "/etc/passwd"))?;
        }
        let spec = ProcessLaunchSpec::new(std::env::current_exe()?)
            .arg("--ignored")
            .arg("--exact")
            .arg("live_session::tests::operator_desktop::agent")
            .arg("--nocapture")
            .env("ACTIONS", std::env::var("SOPHIA_TRIAL_ACTIONS")?)
            .env("TRIAL_EXPIRES", std::env::var("TRIAL_EXPIRES")?)
            .env("RESUMED", self.enrolled.to_string());
        let policy = LaunchPolicy {
            principal: 42,
            namespace: namespace.raw(),
            audience: 42,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let (registration, supervisor, worker, mut wire) = launch(launches, policy, domain, spec);
        self.agent = (!relay).then(|| (worker, read(&mut wire)));
        self.events
            .try_send(Event::Launched(
                Box::new(supervisor),
                wire,
                registration.launch_generation(),
            ))
            .unwrap();
        self.wake = Some(wake);
        Ok(self
            .handoff
            .take()
            .unwrap()
            .open(Desktop::Disposable, launches)?)
    }

    fn service(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    ) {
        if self.phase == Phase::Active {
            if !console_connected(&self.console) {
                seat.indicator_lost(self.indicator.as_ref().unwrap());
                self.phase = Phase::Stopped;
                return;
            }
            match self.replies.try_recv() {
                Ok(end @ (Reply::Stop | Reply::Disconnected)) => {
                    if matches!(end, Reply::Disconnected) {
                        seat.observe(lock, catalog.generation);
                        assert!(!seat.needs_notice());
                        self.console.write_all(b"disconnected\n").unwrap();
                        eprintln!("operator_trial status=disconnected");
                    } else {
                        assert!(seat.stop_current());
                        self.console.write_all(b"stopped\n").unwrap();
                        eprintln!("operator_trial status=stopped");
                    }
                    self.phase = Phase::Stopped;
                    self.events.try_send(Event::Stopped).unwrap();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                _ => {
                    seat.interrupt();
                    self.phase = Phase::Stopped;
                }
            }
            return;
        }
        if self.phase == Phase::Stopped {
            return;
        }
        if !public.configured || public.reducer.scene().surfaces.len() < 2 {
            return;
        }
        let Some(source) = public
            .inspection
            .as_ref()
            .and_then(|i| i.service.operator_source())
        else {
            return;
        };
        if self.phase == Phase::Waiting {
            let (peer, key) = match &self.agent {
                Some((worker, key)) => (seat.protected_peer(worker.clone()).unwrap(), *key),
                None => match self.replies.try_recv() {
                    Ok(Reply::Relay(facts)) => *facts,
                    Err(std::sync::mpsc::TryRecvError::Empty) => return,
                    _ => panic!("missing relay observations"),
                },
            };
            let mut permitted = catalog.clone();
            permitted
                .commands
                .retain(|c| c.owner == ControlOwner::Policy && self.scope.contains(&c.name));
            assert_eq!(
                permitted.commands.len(),
                self.scope.len(),
                "unavailable or ineligible action in requested scope"
            );
            let request = if self.enrolled {
                request()
            } else {
                Request::Enroll(policy(key, permitted, source.generation()))
            };
            seat.begin(request, peer, lock, catalog).unwrap();
            self.phase = Phase::Proving;
            return;
        }
        if let Some(receipt) = shown {
            match seat
                .poll_owner(receipt, Some(source), lock, catalog)
                .unwrap()
            {
                None => (),
                Some(OwnerEvent::Enrolled) => {
                    self.enrolled = true;
                    self.phase = Phase::Waiting;
                    if self.agent.is_none() {
                        self.events.try_send(Event::Enrolled).unwrap();
                    }
                }
                Some(OwnerEvent::Granted(indicator, streams)) => {
                    self.indicator = Some(indicator);
                    self.console.write_all(b"active\n").unwrap();
                    seat.set_owner_wake(self.wake.as_ref().unwrap().clone());
                    eprintln!("operator_trial status=active profile=isolated consent=once");
                    self.events.try_send(Event::Granted(streams)).unwrap();
                    self.phase = Phase::Active;
                }
            }
            return;
        }
        if let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Proof(attempt, proof) => seat.submit_proof(attempt, &proof).unwrap(),
                _ => panic!("expected a proof before approval"),
            }
        }
        match seat.poll(lock, catalog).unwrap() {
            None => (),
            Some(Progress::Challenge(ch)) => self
                .events
                .try_send(Event::Challenge(Box::new(ch)))
                .unwrap(),
            Some(Progress::Verified(_)) => (),
        }
    }
}

fn private_input() -> UnixStream {
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    UnixStream::from(stdin.as_fd().try_clone_to_owned().unwrap())
}

#[test]
#[ignore = "requires the isolated launcher in check_operator_desktop.py"]
fn desktop_launcher() {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let console = private_input();
    let directory = |path| {
        std::fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        std::fs::File::open(path).unwrap()
    };
    let policies = directory("/custody/policies");
    let receipts = directory("/custody/receipts");
    let rounds = if std::env::var("SOPHIA_TRIAL_RESTART").unwrap() == "1" {
        2
    } else {
        1
    };
    for round in 0..rounds {
        let (custodian, policy) = if round == 0 {
            CheckpointCustodian::create(&policies, &receipts)
        } else {
            CheckpointCustodian::resume(&policies, &receipts)
        }
        .unwrap();
        let mut command = std::process::Command::new("/usr/bin/bwrap");
        command.args([
            "--die-with-parent",
            "--unshare-user",
            "--unshare-all",
            "--uid",
            "0",
            "--gid",
            "0",
            "--cap-add",
            "CAP_SETFCAP",
            "--ro-bind",
            "/",
            "/",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--tmpfs",
            "/custody",
            "--chdir",
            "/tmp",
            "/build/trial",
            "--ignored",
            "--exact",
            "live_session::tests::operator_desktop::delegated_desktop",
            "--nocapture",
        ]);
        custodian.run_session(policy, &console, command).unwrap();
        eprintln!("operator_trial checkpoint=committed round={round}");
    }
}

#[test]
#[ignore = "needs a supplied, isolated, device-hidden Session and two independent application windows"]
fn delegated_desktop() {
    assert!(!std::path::Path::new("/custody/receipts").exists());
    assert!(!std::path::Path::new("/custody/policies").exists());
    let handoff = SessionHandoff::receive(private_input()).unwrap();
    let resumed = handoff.resumed();
    for name in ["runtime", "config", "home", "cache", "state"] {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(format!("/tmp/{name}"))
            .unwrap();
    }
    let _ = crate::install_session_output(crate::SessionOutput::new(
        |line| eprintln!("{line}"),
        |line| eprintln!("{line}"),
    ));
    let args = [
        "--no-input",
        "--session-mode=normal",
        "--session-start=terminal",
        "--session-app=terminal=/probe/focus",
        "--session-action-app=terminal=terminal",
        "--session-app=browser=/usr/bin/true",
        "--session-action-app=browser=browser",
        "--max-runtime-ms=6000",
        "--wm-interface=sophia_wm_v1",
        "--wm-transport=9p2000.L",
        "--wm-process=/build/wm",
        "--config=/probe/core.kdl",
        "--desktop-profile=/probe/desktop.kdl",
        "--display=:95",
        "--factotum-agent=/build/sophia-factotum",
        "--factotum-pam-helper=/helper/pam",
    ]
    .map(String::from);
    let actions: Vec<String> =
        serde_json::from_str(&std::env::var("SOPHIA_TRIAL_ACTIONS").unwrap()).unwrap();
    assert!(!actions.is_empty() && actions.len() <= 8);
    let mut scope = actions;
    scope.sort();
    scope.dedup();
    let (events, rx) = sync_channel(1);
    let (tx, replies) = sync_channel(1);
    let trial = Trial {
        console: handoff.console.try_clone().unwrap(),
        handoff: Some(handoff),
        enrolled: resumed,
        indicator: None,
        events,
        replies,
        agent: None,
        scope,
        wake: None,
        phase: Phase::Waiting,
    };
    let worker = std::thread::spawn(move || operate(rx, tx, resumed));
    let mut stage = crate::diagnostics::SessionRunStage::Startup;
    run_session(&args, &mut stage, Some(Box::new(trial)), |bubblewrap| {
        // The test executable cannot re-exec as a broker.
        LiveMetadataBroker::start_executable(std::path::Path::new("/build/sophia"), bubblewrap)
    })
    .unwrap();
    worker.join().unwrap();
    assert!(std::path::Path::new("/tmp/workload-done").is_file());
    eprint!("{}", std::fs::read_to_string("/tmp/witness").unwrap());
}

// The monitor and the idle SDK command connection must both remain quiet.
fn console_connected(console: &UnixStream) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(console, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

fn operate(rx: Receiver<Event>, replies: SyncSender<Reply>, resumed: bool) {
    let next = || rx.recv_timeout(Duration::from_secs(8)).unwrap();
    let Event::Launched(supervisor, mut wire, launch) = next() else {
        panic!()
    };
    if std::path::Path::new("/build/ssh-relay").is_file() {
        ssh::relay(&mut wire, resumed, &replies, next);
    } else {
        let proofs = if resumed { 1 } else { 2 };
        for _ in 0..proofs {
            let Event::Challenge(ch) = next() else {
                panic!()
            };
            answer(&mut wire, Some(launch), &ch, &replies);
        }
        deliver(&wire, next());
        assert_eq!(read::<1>(&mut wire), [1]);
        replies.send(Reply::Stop).unwrap();
        assert!(matches!(next(), Event::Stopped));
        wire.write_all(&[2]).unwrap();
    }
    wait_success(*supervisor);
    eprintln!("operator_trial stop=pass");
}

fn answer(wire: &mut UnixStream, launch: Option<u64>, ch: &Challenge, replies: &SyncSender<Reply>) {
    let s = &ch.statement;
    wire.write_all(&s.seat).unwrap();
    wire.write_all(&s.session.to_le_bytes()).unwrap();
    if let Some(launch) = launch {
        wire.write_all(&launch.to_le_bytes()).unwrap();
    }
    wire.write_all(&s.policy.commands.generation.to_le_bytes())
        .unwrap();
    wire.write_all(&s.policy.inspection.unwrap().get().to_le_bytes())
        .unwrap();
    wire.write_all(&ch.nonce).unwrap();
    replies
        .send(Reply::Proof(s.attempt, read_proof(wire)))
        .unwrap();
}

fn deliver(target: &UnixStream, event: Event) {
    let Event::Granted(streams) = event else {
        panic!()
    };
    send_stream(target, b'C', streams.commands.unwrap());
    send_stream(target, b'V', streams.inspection.unwrap());
}

fn prove(wire: &mut UnixStream, scope: &[String]) {
    let signer = Signer::new(42);
    let commands: Vec<_> = scope
        .iter()
        .map(|name| sophia_protocol::ControlCommand {
            name: name.clone(),
            owner: ControlOwner::Policy,
        })
        .collect();
    let key = signer.key().public.0;
    wire.write_all(&key).unwrap();
    // Reconstruct scope and operation from the protected launch, never from a digest.
    let resumed = std::env::var("RESUMED").unwrap().parse::<bool>().unwrap();
    let mut original = None;
    let attempts = if resumed { 3..=3 } else { 1..=2 };
    for attempt in attempts {
        let purpose = if attempt == 1 {
            Purpose::Enroll
        } else {
            Purpose::Admit
        };
        let seat = read(wire);
        let session = u64::from_le_bytes(read(wire));
        let launch = u64::from_le_bytes(read(wire));
        let generation = u64::from_le_bytes(read(wire));
        let inspection = u64::from_le_bytes(read(wire));
        let facts = (seat, session, launch, generation, inspection);
        assert_eq!(*original.get_or_insert(facts), facts);
        let statement = Statement {
            purpose,
            seat,
            session,
            attempt,
            credential: 1,
            lock_epoch: 0,
            desktop: Desktop::Disposable,
            policy: policy(
                key,
                ControlCatalog {
                    generation,
                    commands: commands.clone(),
                },
                inspection,
            ),
            channel: Channel::Launch {
                principal: 42,
                namespace: 3,
                launch,
                audience: 42,
            },
            lease_ms: if purpose == Purpose::Enroll {
                0
            } else {
                10_000
            },
        };
        let proof = signer.sign(&Challenge {
            statement,
            nonce: read(wire),
        });
        wire.write_all(&(proof.len() as u32).to_le_bytes()).unwrap();
        wire.write_all(&proof).unwrap();
    }
}

fn stop_barrier(wire: &mut UnixStream) {
    wire.write_all(&[1]).unwrap();
    assert_eq!(read::<1>(wire), [2]);
}

fn require_closed(mut stream: &UnixStream) {
    // No second attach and no replay after the peer exits.
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    match stream.read(&mut [0]) {
        Ok(0) => (),
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
        result => panic!("connection after stop: {result:?}"),
    }
}

fn sdk_observation(wire: &mut UnixStream, commands: UnixStream, view: UnixStream, action: &str) {
    use std::process::{Command, Stdio};
    // The peer takes ownership of both protocols. Only its private result
    // pipe carries the two bounded snapshots back to this agent.
    let mut peer = Command::new("/observe-peer");
    peer.env_clear()
        .args(["-", action, "operator-observe"])
        .stdin(OwnedFd::from(commands.try_clone().unwrap()))
        .stderr(OwnedFd::from(view.try_clone().unwrap()))
        .stdout(Stdio::piped());
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut peer);
    let mut child = peer.spawn().unwrap();
    drop(peer);
    let mut pipe = child.stdout.take().unwrap();
    let mut snapshot = || {
        let mut size = [0; 4];
        pipe.read_exact(&mut size).unwrap();
        let size = u32::from_le_bytes(size) as usize;
        assert!((1..=4096).contains(&size));
        let mut data = vec![0; size];
        pipe.read_exact(&mut data).unwrap();
        decode_inspection_snapshot(&data).unwrap().snapshot
    };
    let before = snapshot();
    let mut after = snapshot();
    assert_eq!(pipe.read(&mut [0]).unwrap(), 0);
    assert!(child.wait().unwrap().success());
    assert!(switched_focus(&before, &after));
    // Check the oracle against unrelated changes to this same scene.
    assert!(!switched_focus(&before, &before));
    after.surfaces.reverse();
    assert!(switched_focus(&before, &after));
    after.surfaces[0].id.generation ^= 1;
    assert!(!switched_focus(&before, &after));
    assert!(console_connected(&commands) && console_connected(&view));
    eprintln!("operator_trial sdk_inspection=pass");
    stop_barrier(wire);
    require_closed(&commands);
    require_closed(&view);
}

fn switched_focus(before: &InspectionSnapshot, after: &InspectionSnapshot) -> bool {
    let focused = |s: &InspectionSnapshot| {
        let [output] = s.outputs.as_slice() else {
            return None;
        };
        let [a, b] = s.surfaces.as_slice() else {
            return None;
        };
        let focus = output.focus?;
        (s.state == InspectionState::Ready && a.id != b.id && (a.id == focus || b.id == focus))
            .then_some((
                (output.id, output.generation, a.id.min(b.id), a.id.max(b.id)),
                focus,
            ))
    };
    let (Some((original, old)), Some((current, new))) = (focused(before), focused(after)) else {
        return false;
    };
    before.session_generation == after.session_generation
        && before.wm_epoch == after.wm_epoch
        && original == current
        && old != new
}

#[test]
#[ignore = "receives two private 9P streams from delegated_desktop"]
fn agent() {
    assert!(std::env::var_os("DISPLAY").is_none());
    assert!(!std::path::Path::new("/tmp/.X11-unix").exists());
    let actions: Vec<String> = serde_json::from_str(&std::env::var("ACTIONS").unwrap()).unwrap();
    let mut scope = actions.clone();
    scope.sort();
    scope.dedup();
    assert!(!std::path::Path::new("/custody").exists());
    let mut wire = bounded(UnixStream::connect("/run/fixture/owner").unwrap());
    if std::path::Path::new("/ssh-operator").is_file() {
        let (commands, inspection, mut client) = ssh::operator(&mut wire, &scope);
        exercise(wire, actions, scope, commands, inspection);
        assert!(client.wait().unwrap().success());
    } else {
        prove(&mut wire, &scope);
        let commands = receive_stream(&wire, b'C');
        let inspection = receive_stream(&wire, b'V');
        exercise(wire, actions, scope, commands, inspection);
    }
}

fn exercise(
    mut wire: UnixStream,
    actions: Vec<String>,
    scope: Vec<String>,
    commands: UnixStream,
    inspection: UnixStream,
) {
    if std::path::Path::new("/observe-peer").is_file() {
        assert_eq!(actions.len(), 1);
        sdk_observation(&mut wire, commands, inspection, &actions[0]);
        return;
    }
    let mut internal = if std::path::Path::new("/command-peer").is_file() {
        assert_eq!(actions.len(), 1);
        None
    } else {
        let mut client = AdminClient::over(commands.try_clone().unwrap()).unwrap();
        let permitted = client.commands().unwrap();
        assert!(permitted.commands.iter().map(|c| &c.name).eq(&scope));
        eprintln!("operator_trial commands={scope:?} inspection=granted");
        Some((client, permitted))
    };
    let mut view = Client::over(inspection, ClientLimits::default()).unwrap();
    let root = view.attach(b"", b"").unwrap();
    let mut observe = || {
        let mut file = view.walk(&root, &[b"snapshot"]).unwrap();
        view.open(&mut file, false).unwrap();
        let bytes = view
            .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
            .unwrap();
        view.clunk(file).unwrap();
        let snapshot = decode_inspection_snapshot(&bytes).unwrap().snapshot;
        assert_eq!(snapshot.state, InspectionState::Ready);
        assert_eq!(snapshot.surfaces.len(), 2);
        snapshot.outputs[0].focus.unwrap()
    };
    let mut focus = observe();
    for name in actions {
        if let Some((client, permitted)) = &mut internal {
            let command = permitted.commands.iter().find(|c| c.name == name).unwrap();
            let outcome = client.invoke(command.clone()).unwrap();
            eprintln!(
                "operator_trial action={name:?} outcome={:?} before={focus:?}",
                outcome.1
            );
            assert_eq!(outcome.1, ControlOutcome::Committed);
        } else {
            // Exactly one command client speaks 9P here. Its supervisor
            // retains a duplicate only to keep the combined lease open.
            let mut peer = std::process::Command::new("/command-peer");
            peer.env_clear()
                .args(["-", &name, "operator-desktop"])
                .stdin(std::process::Stdio::from(OwnedFd::from(
                    commands.try_clone().unwrap(),
                )));
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut peer);
            assert!(peer.status().unwrap().success());
            eprintln!("operator_trial command_peer=exited action={name:?} before={focus:?}");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let after = observe();
            if after != focus {
                eprintln!("operator_trial observed={after:?}");
                focus = after;
                break;
            }
            assert!(Instant::now() < deadline, "focus unchanged");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    if internal.is_none() {
        assert!(
            console_connected(&commands),
            "command stream ended before stop"
        );
    }
    stop_barrier(&mut wire);
    if let Some((mut client, _)) = internal {
        assert!(client.commands().is_err());
    } else {
        require_closed(&commands);
    }
    assert!(view.walk(&root, &[b"snapshot"]).is_err());
}
