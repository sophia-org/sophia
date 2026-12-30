#![cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
//! The native probe must either produce one confined child or refuse outright.
use sophia_runtime::{
    LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionBackendKind,
    ProtectionDomainRole, ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind,
};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const WM: SupervisedProcessKind = SupervisedProcessKind::WindowManager;
const ROLE: ProtectionDomainRole = ProtectionDomainRole::SpatialPolicy;

fn spec(program: &Path) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(
            ProtectionDomainSpec::linux_wm_probe()
                .path(ProtectionPath::read_only(program))
                .unwrap(),
        )
}

#[test]
fn incomplete_streams_or_wider_grants_never_fall_back() {
    let path = std::env::current_exe().unwrap();
    let mut owner = ProcessSupervisor::new(WM, spec(&path));
    let (_, channel) = LaunchChannel::reserve(1).unwrap();
    assert!(owner.start_with_launch_channel(channel).is_err());
    assert!(
        owner
            .apply(sophia_runtime::SupervisorCommand::StartProcess {
                process: WM,
                delay: Duration::ZERO
            })
            .is_err()
    );
    let (_, _issuer, channel) = LaunchChannel::reserve_for_issuer(2).unwrap();
    assert!(owner.start_with_private_role(channel).is_err());
    assert_eq!(owner.child_id(), None);

    let domain = spec(&path).protection_domain.unwrap();
    for request in [
        spec(&path).arg("extra"),
        spec(&path).env("PROBE_ROLE_FD", "1"),
        spec(&path).env("SOPHIA_WM_9P_SOCKET", "named"),
        spec(&path).current_dir("/"),
        spec(&path).protection_domain(domain.clone().bubblewrap_path("/missing")),
        spec(&path).protection_domain(domain.clone().inherited_fds([0]).unwrap()),
        spec(&path).protection_domain(
            domain
                .path(ProtectionPath::read_only("/etc/hosts"))
                .unwrap(),
        ),
        spec(&path).protection_domain(ProtectionDomainSpec::linux_wm_probe()),
        spec(Path::new("/tmp")),
    ] {
        let mut owner = ProcessSupervisor::new(WM, request);
        let (mut relay, channel) = LaunchChannel::reserve(1).unwrap();
        assert!(owner.start_with_private_role(channel).is_err());
        assert_eq!(owner.spawned_process_id(), None);
        assert!(owner.protection_evidence().is_none());
        assert_eq!(relay.read(&mut [0]).unwrap(), 0);
    }
}

#[test]
#[ignore = "requires a root-owned /usr/bin/true on the x86-64 Linux comparison host"]
fn a_root_owned_program_runs_as_an_ordinary_user() {
    let program = Path::new("/usr/bin/true");
    assert_eq!(fs::metadata(program).unwrap().uid(), 0);
    assert!(!rustix::process::geteuid().is_root());
    let mut owner = ProcessSupervisor::new(WM, spec(program));
    let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
    let _stream = owner.start_with_private_role(channel).unwrap();
    wait_for_exit(&mut owner);
    assert!(owner.exit_status().unwrap().success());
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires the x86-64 Linux comparison host, Landlock ABI 6 and cc"]
fn direct_child_denials_cancellation_and_exit() {
    let dir = std::env::temp_dir().join(format!("sophia-linux-wm-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let scratch = Scratch(dir);
    let program = scratch.0.join("probe");
    let other = scratch.0.join("probe.other");
    fs::write(&other, b"unrelated").unwrap();
    assert!(
        Command::new("cc")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "tests/support/single_process.c",
                "-o"
            ])
            .arg(&program)
            .status()
            .unwrap()
            .success()
    );
    // A group-writable image must fail even inside our private directory.
    // Set both modes explicitly so the host's umask cannot select the case.
    fs::set_permissions(&program, fs::Permissions::from_mode(0o770)).unwrap();
    let mut rejected = ProcessSupervisor::new(WM, spec(&program));
    let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
    assert!(rejected.start_with_private_role(channel).is_err());
    assert_eq!(rejected.child_id(), None);
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    // An ordinary dup lacks CLOEXEC. If the pre-exec sweep is missing,
    // this descriptor would carry ambient access through the sandbox.
    let _unrelated = rustix::io::dup(fs::File::open(&other).unwrap()).unwrap();
    let mut owner = ProcessSupervisor::new(WM, spec(&program));
    for generation in 1..=2 {
        let (mut relay, channel) = LaunchChannel::reserve(generation).unwrap();
        let reservation = channel.reservation();
        let mut stream = owner.start_with_private_role(channel).unwrap();
        let evidence = owner.protection_evidence().unwrap();
        assert_eq!(evidence.backend, ProtectionBackendKind::LinuxWmProbe);
        let pid = evidence.peer_pid;
        assert_eq!(owner.child_id(), Some(pid));
        let custody = owner.launch_custody(&reservation, ROLE).unwrap().unwrap();
        relay
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut ready = [1];
        if relay.read(&mut ready).unwrap() == 0 {
            owner.terminate().unwrap();
            panic!(
                "probe exited before readiness, line or status {:?}",
                owner.exit_status()
            );
        }
        assert_eq!(ready, [0]);
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
        for field in [
            "NoNewPrivs:\t1",
            "Seccomp:\t2",
            "Threads:\t1",
            "CapEff:\t0000000000000000",
            "CapPrm:\t0000000000000000",
        ] {
            assert!(status.lines().any(|line| line == field), "{field}");
        }
        let fds = fs::read_dir(format!("/proc/{pid}/fd"))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(fds.len(), 5);
        for fd in fds {
            let target = fs::read_link(fd.path()).unwrap();
            if matches!(fd.file_name().to_str(), Some("0" | "1" | "2")) {
                assert_eq!(target, Path::new("/dev/null"));
            } else {
                assert!(
                    target
                        .as_os_str()
                        .as_encoded_bytes()
                        .starts_with(b"socket:[")
                );
            }
        }
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        assert!(custody.is_live().unwrap());
        if generation == 1 {
            // Cancel before any role attach. The reservation is spent.
            owner.request_termination().unwrap();
            assert!(!custody.is_live().unwrap());
            owner.terminate().unwrap();
            let (_, stale) = LaunchChannel::reserve(generation).unwrap();
            assert!(owner.start_with_private_role(stale).is_err());
        } else {
            relay.write_all(&[1]).unwrap();
            wait_for_exit(&mut owner);
            assert!(owner.exit_status().unwrap().success());
        }
        assert!(!custody.is_live().unwrap());
        assert_eq!(owner.child_id(), None);
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    }

    // Keep custody, streams and the supervisor alive outside the spawning
    // thread. Linux must still end the blocked process when that thread exits.
    let (mut owner, custody, _relay, _stream) = std::thread::spawn(move || {
        let (mut relay, channel) = LaunchChannel::reserve(3).unwrap();
        let reservation = channel.reservation();
        let stream = owner.start_with_private_role(channel).unwrap();
        let custody = owner.launch_custody(&reservation, ROLE).unwrap().unwrap();
        relay
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        relay.read_exact(&mut [0]).unwrap();
        assert!(custody.is_live().unwrap());
        (owner, custody, relay, stream)
    })
    .join()
    .unwrap();
    wait_for_exit(&mut owner);
    assert_eq!(
        owner.exit_status().unwrap().signal(),
        Some(rustix::process::Signal::KILL.as_raw())
    );
    assert!(!custody.is_live().unwrap());
}

fn wait_for_exit(owner: &mut ProcessSupervisor) {
    let limit = Instant::now() + Duration::from_secs(3);
    while owner.poll().unwrap().is_none() {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_launch_channel_has_only_one_companion() {
    use sophia_runtime::WmStreamHandoff;
    let (_, _, issuer) = LaunchChannel::reserve_for_issuer(11).unwrap();
    let (_, wm) = WmStreamHandoff::pair().unwrap();
    assert!(wm.attach(issuer).is_err());

    let (_, channel) = LaunchChannel::reserve(12).unwrap();
    let (_, first) = WmStreamHandoff::pair().unwrap();
    let (_, second) = WmStreamHandoff::pair().unwrap();
    let attached = first.attach(channel).unwrap();
    assert!(second.attach(attached).is_err());
}

#[test]
fn a_private_wm_stream_cannot_be_used_for_a_host_application() {
    use sophia_runtime::{ProcessSupervisorError, WmStreamHandoff};

    let mut host = ProcessSupervisor::new(
        SupervisedProcessKind::NamespaceClient,
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
    let (mut owner, wm) = WmStreamHandoff::pair().unwrap();
    let channel = wm.attach(channel).unwrap();
    assert!(matches!(
        host.start_host_namespace_client(channel),
        Err(ProcessSupervisorError::ProtectedLaunchRequired)
    ));
    assert_eq!(host.spawned_process_id(), None);
    owner
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    assert_eq!(owner.read(&mut [0]).unwrap(), 0);
}
