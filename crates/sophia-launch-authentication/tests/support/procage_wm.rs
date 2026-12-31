//! The named-socket control uses an empty root. The private-stream test
//! drives Session's WM files and Engine with a synthetic one-window scene.
#[cfg(feature = "experimental-private-wm-test")]
#[path = "private_wm_client.rs"]
mod private_wm_client;
use super::*;
#[path = "empty_root.rs"]
mod empty_root;
use empty_root::Root;
use sophia_9p::Errno;
use sophia_runtime::{
    LaunchChannel, ProcessSupervisorError, ProtectionBackendKind, ProtectionPath,
    SupervisorCommand, authenticated_files::AuthenticatedFiles,
};
use std::{fs, path::Path};

const WM: SupervisedProcessKind = SupervisedProcessKind::WindowManager;
const ROLE: ProtectionDomainRole = ProtectionDomainRole::SpatialPolicy;
const NAME: &[u8] = b"wm";
const TREE: &[u8] = b"spatial-policy";
const SOCKET: &str = "SOPHIA_WM_9P_SOCKET";
const CANDIDATE: &str = "SOPHIA_WM_POLICY_CANDIDATE";
const CHECKPOINT: &str = "SOPHIA_WM_POLICY_CHECKPOINT";

struct Fixture {
    root: Directory,
    listener: UnixListener,
    spec: ProcessLaunchSpec,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let path = Path::new("/tmp")
            .canonicalize()
            .unwrap()
            .join(format!("wm-{}-{label}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let root = Directory(path);
        let endpoint = root.0.join("endpoint");
        let state = root.0.join("state");
        for dir in [&endpoint, &state] {
            fs::DirBuilder::new().mode(0o700).create(dir).unwrap();
        }
        let socket = endpoint.join("wm");
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let candidate = root.0.join("policy");
        fs::write(&candidate, "policy").unwrap();
        fs::write(root.0.join("other"), "private").unwrap();
        let domain = ProtectionDomainSpec::procage_wm()
            .path(ProtectionPath::read_only(&candidate))
            .unwrap()
            .path(ProtectionPath::read_only(&endpoint))
            .unwrap()
            .path(ProtectionPath::read_write(&state))
            .unwrap();
        let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap().canonicalize().unwrap())
            .arg("--ignored")
            .arg("--exact")
            .arg(concat!(module_path!(), "::the_client").replacen(
                "sophia_launch_authentication::",
                "",
                1,
            ))
            .env(SOCKET, socket)
            .env(CANDIDATE, candidate)
            .env(CHECKPOINT, state.join("current"))
            .env("SOPHIA_WM_POLICY_PROFILE_ACTIVATION", "required")
            .process_group()
            .protection_domain(domain);
        Self {
            root,
            listener,
            spec,
        }
    }
}

#[test]
fn refuses_unrepresented_launches_before_admission() {
    let f = Fixture::new("reject");
    let mut supervisor = ProcessSupervisor::new(WM, f.spec.clone());
    assert!(
        supervisor
            .apply(SupervisorCommand::StartProcess {
                process: WM,
                delay: Duration::ZERO
            })
            .is_err()
    );
    let extra = f
        .spec
        .protection_domain
        .clone()
        .unwrap()
        .path(ProtectionPath::read_only(f.root.0.join("other")))
        .unwrap();
    let mut remapped = f.spec.clone();
    remapped
        .environment
        .iter_mut()
        .find(|(k, _)| k == CANDIDATE)
        .unwrap()
        .1 = f.root.0.join("other").into();
    let (read, write) = UnixStream::pair().unwrap();
    let mut piped =
        ProcessSupervisor::new(WM, f.spec.clone()).with_pipes([read.into(), write.into()]);
    assert!(
        piped
            .start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1)
            .is_err()
    );
    assert!(piped.protection_evidence().is_none());
    for (kind, spec) in [
        (WM, remapped),
        (SupervisedProcessKind::Shell, f.spec.clone()),
        (WM, f.spec.clone().env("SOPHIA_LAUNCH_AUTH_FD", "7")),
        (WM, f.spec.clone().env("HOME", "/")),
        (WM, f.spec.clone().env("PROBE_ROLE_FD", "7")),
        (WM, f.spec.clone().env(CHECKPOINT, "/tmp/current")),
        (WM, f.spec.clone().protection_domain(extra)),
        (WM, f.spec.clone().current_dir("/")),
    ] {
        let mut supervisor = ProcessSupervisor::new(kind, spec);
        let (mut owner, channel) = LaunchChannel::reserve(1).unwrap();
        owner
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert!(supervisor.start_with_launch_channel(channel).is_err());
        assert!(supervisor.protection_evidence().is_none());
        assert_eq!(owner.read(&mut [0]).unwrap(), 0);
        assert_eq!(
            supervisor.start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1),
            Err(ProcessSupervisorError::StaleLaunchGeneration)
        );
    }
    std::os::unix::fs::symlink(f.root.0.join("other"), f.root.0.join("state/current")).unwrap();
    assert!(
        supervisor
            .start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1)
            .is_err()
    );
    assert!(supervisor.protection_evidence().is_none());
    assert_eq!(
        f.listener.accept().unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
}

#[test]
#[ignore = "negative control for the pinned PureDarwin 25.5.0 guest only"]
fn missing_sandbox_refuses_before_spawn() {
    let f = Fixture::new("guest");
    let mut supervisor = ProcessSupervisor::new(WM, f.spec.clone());
    let (mut owner, channel) = LaunchChannel::reserve(1).unwrap();
    owner
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let error = supervisor.start_with_launch_channel(channel).unwrap_err();
    eprintln!("{error}");
    assert!(
        matches!(error, ProcessSupervisorError::ProtectionDomainFailed { ref message, .. } if message.contains("sandbox_compile_string"))
    );
    assert!(supervisor.protection_evidence().is_none());
    assert_eq!(owner.read(&mut [0]).unwrap(), 0);
    assert_eq!(
        f.listener.accept().unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
}

#[test]
fn protected_login_requires_fresh_custody_on_restart() {
    exercise_login(Fixture::new("login"), |supervisor, channel| {
        supervisor.start_with_launch_channel(channel).unwrap();
        None
    });
}

#[cfg(feature = "experimental-private-wm-test")]
#[test]
fn private_probes_require_two_streams_and_no_other_grants() {
    let shell = SupervisedProcessKind::Shell;
    check_private_probe(ProtectionDomainSpec::procage_shell_probe(), shell, WM);
    check_private_probe(ProtectionDomainSpec::procage_wm_probe(), WM, shell);
}

#[cfg(feature = "experimental-private-wm-test")]
fn check_private_probe(
    domain: ProtectionDomainSpec,
    expected: SupervisedProcessKind,
    wrong: SupervisedProcessKind,
) {
    let program = std::env::current_exe().unwrap().canonicalize().unwrap();
    let spec = ProcessLaunchSpec::new(&program)
        .process_group()
        .protection_domain(domain.clone());
    let mut missing = ProcessSupervisor::new(expected, spec.clone());
    assert!(
        missing
            .start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1)
            .is_err()
    );
    assert!(missing.protection_evidence().is_none());
    let extra = domain
        .clone()
        .path(ProtectionPath::read_only(&program))
        .unwrap();
    for (kind, spec) in [
        (wrong, spec.clone()),
        (expected, spec.clone().env(CANDIDATE, "/tmp/policy")),
        (expected, spec.clone().env(CHECKPOINT, "/tmp/state")),
        (expected, spec.clone().env("PROBE_ROLE_FD", "7")),
        (
            expected,
            spec.clone().env("SOPHIA_SHELL_9P_SOCKET", "/tmp/unused"),
        ),
        (expected, spec.clone().arg("--help")),
        (expected, spec.protection_domain(extra)),
        (
            expected,
            ProcessLaunchSpec::new(program).protection_domain(domain),
        ),
    ] {
        let mut supervisor = ProcessSupervisor::new(kind, spec);
        let (mut parent, channel) = LaunchChannel::reserve(1).unwrap();
        parent
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert!(supervisor.start_with_private_role(channel).is_err());
        assert!(supervisor.protection_evidence().is_none());
        assert_eq!(parent.read(&mut [0]).unwrap(), 0);
    }
}

#[cfg(feature = "experimental-private-wm-test")]
#[test]
fn private_stream_activates_a_profile_and_commits_a_layout_across_restart() {
    let mut f = Fixture::new("private");
    fs::write(f.root.0.join("policy"), "2").unwrap();
    // A private stream and a path must never coexist, even for the same WM.
    let refused = |spec| {
        let mut supervisor = ProcessSupervisor::new(WM, spec);
        let (mut owner, channel) = LaunchChannel::reserve(1).unwrap();
        owner
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert!(supervisor.start_with_private_role(channel).is_err());
        assert!(supervisor.protection_evidence().is_none());
        assert_eq!(owner.read(&mut [0]).unwrap(), 0);
        assert!(matches!(
            supervisor.start_with_private_role(LaunchChannel::reserve(1).unwrap().1),
            Err(ProcessSupervisorError::StaleLaunchGeneration)
        ));
    };
    refused(f.spec.clone());
    f.spec.environment.retain(|(key, _)| key != SOCKET);
    f.spec.protection_domain = Some(
        ProtectionDomainSpec::procage_wm()
            .path(ProtectionPath::read_only(f.root.0.join("policy")))
            .unwrap()
            .path(ProtectionPath::read_write(f.root.0.join("state")))
            .unwrap(),
    );
    refused(f.spec.clone().env("PROBE_ROLE_FD", "7"));
    refused(
        f.spec
            .clone()
            .protection_domain(ProtectionDomainSpec::linux_namespace([ROLE]).unwrap()),
    );
    let mut missing = ProcessSupervisor::new(WM, f.spec.clone());
    assert!(
        missing
            .start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1)
            .is_err()
    );
    assert!(missing.protection_evidence().is_none());
    exercise_login(f, |supervisor, channel| {
        Some(supervisor.start_with_private_role(channel).unwrap())
    });
}

fn exercise_login(
    f: Fixture,
    launch: impl Fn(&mut ProcessSupervisor, LaunchChannel) -> Option<UnixStream>,
) {
    let unrelated = UnixListener::bind(f.root.0.join("unrelated")).unwrap();
    unrelated.set_nonblocking(true).unwrap();
    let mut s = Session::new();
    let mut supervisor = ProcessSupervisor::new(WM, f.spec.clone());
    let mut previous = None;
    let mut retired: Option<Box<dyn FileAuthenticationFactory>> = None;
    #[cfg(feature = "experimental-private-wm-test")]
    let mut desktop = sophia_headless_wm_test::Desktop::new(private_wm_client::scene());
    for principal in [1, 2] {
        let registration = s
            .coordinator
            .reserve(
                LaunchPolicy {
                    principal,
                    namespace: 1,
                    audience: AUDIENCE,
                    role: ROLE,
                },
                Instant::now(),
            )
            .unwrap();
        s.until("registration", |s| {
            (s.coordinator.phase(registration) == Some(Phase::Ready)).then_some(())
        });
        let channel = s
            .coordinator
            .take_channel(registration, Instant::now())
            .unwrap();
        let reservation = channel.reservation();
        let private = launch(&mut supervisor, channel);
        let proof = supervisor.protection_evidence().unwrap();
        assert_eq!(proof.backend, ProtectionBackendKind::ProcageWm);
        assert_eq!(proof.supervisor_pid, proof.peer_pid);
        let child_pid = proof.peer_pid;
        let foreign = LaunchChannel::reserve(reservation.generation())
            .unwrap()
            .1
            .reservation();
        assert!(!supervisor.has_live_launch(&foreign, ROLE).unwrap());
        assert!(
            !supervisor
                .has_live_launch(&reservation, ProtectionDomainRole::MetadataShell)
                .unwrap()
        );
        if let Some(old) = &previous {
            assert!(!supervisor.has_live_launch(old, ROLE).unwrap());
        }
        let custody = supervisor
            .launch_custody(&reservation, ROLE)
            .unwrap()
            .unwrap();
        s.until("activation", |s| {
            s.coordinator
                .activate(registration, &mut supervisor, Instant::now())
                .unwrap()
                .then_some(())
        });
        let worker = s
            .coordinator
            .worker_authority(registration, &mut supervisor, Instant::now())
            .unwrap();
        let mut factory = s
            .coordinator
            .endpoint()
            .bind(worker.clone(), NAME.to_vec(), TREE.to_vec())
            .unwrap();
        let use_files = private.is_some();
        let stream = private.unwrap_or_else(|| {
            s.until("connection", |_| {
                assert!(custody.is_live().unwrap(), "child exited before connecting");
                f.listener.accept().ok()
            })
            .0
        });
        // Darwin's peer PID can change on handover. It cannot prove
        // who connected, even if the expected process happens to match.
        assert_eq!(
            sophia_linux_peer::socket_peer_uid(stream.as_fd(), child_pid)
                .unwrap_err()
                .kind(),
            ErrorKind::Unsupported
        );
        let current = f.root.0.join("state/current");
        fs::write(&current, "waiting").unwrap();
        let finish = |s: &mut Session, supervisor: &mut ProcessSupervisor| {
            assert!(worker.live().unwrap());
            assert_eq!(
                unrelated.accept().unwrap_err().kind(),
                ErrorKind::WouldBlock
            );
            assert_eq!(
                f.listener.accept().unwrap_err().kind(),
                ErrorKind::WouldBlock
            );
            if principal == 1 {
                supervisor.request_termination().unwrap();
                assert!(!custody.is_live().unwrap());
            } else {
                fs::write(&current, "exit").unwrap();
                s.until("kernel exit notification", |_| {
                    (!custody.is_live().unwrap()).then_some(())
                });
            }
            assert!(!worker.live().unwrap());
        };
        if use_files {
            #[cfg(not(feature = "experimental-private-wm-test"))]
            unreachable!("private launch needs the test feature");
            #[cfg(feature = "experimental-private-wm-test")]
            {
                let policy = fs::read(f.root.0.join("policy")).unwrap();
                let mut run = desktop.start(
                    stream,
                    registration.launch_generation(),
                    &policy,
                    Box::new(factory),
                );
                s.until("WM projection and acknowledgement", |_| {
                    assert!(
                        custody.is_live().unwrap(),
                        "WM child exited before settlement: {:?}",
                        fs::read_to_string(current.with_extension("failure"))
                    );
                    assert!(worker.live().unwrap());
                    (run.poll() && fs::read(&current).unwrap() == b"attached").then_some(())
                });
                finish(&mut s, &mut supervisor);
                drop(run);
            }
        } else {
            let mut server = Server::new(
                AuthenticatedFiles::pending(Root::default()),
                Limits::default(),
            )
            .unwrap();
            let id = server.adopt(stream).unwrap_or_else(|_| panic!("adopt"));
            if let Some(mut old) = retired.take() {
                assert!(matches!(
                    old.create(id, Instant::now(), server.wake()),
                    Err(Errno::ESTALE)
                ));
            }
            let login = factory.create(id, Instant::now(), server.wake()).unwrap();
            server.export_mut().install(login).unwrap();
            s.until("protected attach", |_| {
                assert!(custody.is_live().unwrap(), "child exited during login");
                server.export_mut().poll(Instant::now()).unwrap();
                assert!(server.turn(Some(Duration::ZERO)).unwrap());
                (fs::read(&current).unwrap() == b"attached").then_some(())
            });
            assert!(
                server
                    .export_mut()
                    .check_side_channel(id, Instant::now())
                    .is_ok()
            );
            finish(&mut s, &mut supervisor);
            assert!(
                server
                    .export_mut()
                    .check_side_channel(id, Instant::now())
                    .is_err()
            );
            let retiring = server.export_mut().retire(Instant::now()).unwrap();
            assert!(factory.retire(retiring).is_ok());
            retired = Some(Box::new(factory));
        }
        s.until("reap", |_| {
            (supervisor.poll().unwrap() == Some(SupervisorEvent::ProcessExited)).then_some(())
        });
        assert_eq!(
            supervisor.take_exit_status().unwrap().success(),
            principal == 2
        );
        assert!(
            s.coordinator
                .worker_authority(registration, &mut supervisor, Instant::now())
                .is_err()
        );
        s.until("retirement", |s| {
            s.coordinator.phase(registration).is_none().then_some(())
        });
        assert!(s.coordinator.ready());
        previous = Some(reservation);
    }
}

#[test]
#[ignore = "launched with the protected WM policy by the parent test"]
fn the_client() {
    let path = |key| PathBuf::from(std::env::var_os(key).unwrap());
    let candidate = path(CANDIDATE);
    let root = candidate.parent().unwrap();
    let checkpoint = path(CHECKPOINT);
    let failure = checkpoint.with_extension("failure");
    std::panic::set_hook(Box::new(move |info| {
        let _ = fs::write(&failure, info.to_string());
    }));
    let role = match std::env::var("PROBE_ROLE_FD") {
        Ok(value) => {
            assert!(std::env::var_os(SOCKET).is_none());
            assert_eq!(
                UnixStream::connect(root.join("endpoint/wm"))
                    .unwrap_err()
                    .kind(),
                ErrorKind::PermissionDenied
            );
            let fd = value.parse::<i32>().unwrap();
            assert!(fd >= 3);
            assert_ne!(value, std::env::var("SOPHIA_LAUNCH_AUTH_FD").unwrap());
            UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(fd).unwrap())
        }
        Err(_) => UnixStream::connect(path(SOCKET)).unwrap(),
    };
    // Correct program, socket and names, but no authentication fid.
    // After the refusal the login client negotiates a fresh Tversion.
    {
        use sophia_9p_client::client::{Client, ClientError, ClientLimits};
        let mut bare = Client::over(role.try_clone().unwrap(), ClientLimits::default()).unwrap();
        assert!(matches!(
            bare.attach(NAME, TREE),
            Err(ClientError::Remote(Errno::EACCES))
        ));
    }
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let mut login = sophia_launch_client::Client::over(role, relay, NAME, TREE).unwrap();
    while !login.ready() {
        login.poll().unwrap();
        login.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let connection = login.into_authenticated().unwrap();
    #[cfg(feature = "experimental-private-wm-test")]
    let mut connection = connection;
    #[cfg(feature = "experimental-private-wm-test")]
    if std::env::var_os("PROBE_ROLE_FD").is_some() {
        private_wm_client::layout(&mut connection, &fs::read(&candidate).unwrap());
    }
    assert!(connection.role.owns_fid(connection.root));
    if std::env::var_os(SOCKET).is_some() {
        assert_eq!(fs::read(&candidate).unwrap(), b"policy");
    }
    assert_eq!(
        fs::File::options()
            .write(true)
            .open(&candidate)
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        fs::read(root.join("other")).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        UnixStream::connect(root.join("unrelated"))
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    let tmp = checkpoint.with_extension("new");
    fs::write(&tmp, "attached").unwrap();
    fs::rename(tmp, &checkpoint).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read(&checkpoint).unwrap() != b"exit" {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
}
