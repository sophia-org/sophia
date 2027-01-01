use super::*;

fn wait_for_exits(goal: &str, mut observed: impl FnMut() -> bool) {
    const POLLS: usize = 5_000;
    for _ in 0..POLLS {
        if observed() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(observed(), "missing {goal} after {POLLS} retries");
}

fn reap_for_exit_status(supervisor: &mut ProcessSupervisor) {
    let mut exit = None;
    wait_for_exits("child exit", || {
        exit = supervisor.poll().unwrap();
        exit.is_some()
    });
    assert_eq!(exit, Some(SupervisorEvent::ProcessExited));
    assert_eq!(supervisor.child_id(), None);
}

#[test]
fn process_exit_status_is_consumed_once_and_cleared_before_a_new_launch() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::OutputAuthority,
        ProcessLaunchSpec::new("/bin/sh").arg("-c").arg("exit 23"),
    );
    let start = SupervisorCommand::StartProcess {
        process: SupervisedProcessKind::OutputAuthority,
        delay: Duration::ZERO,
    };
    assert!(supervisor.take_exit_status().is_none());
    supervisor.apply(start).unwrap();
    reap_for_exit_status(&mut supervisor);
    assert_eq!(supervisor.take_exit_status().unwrap().code(), Some(23));
    assert!(supervisor.take_exit_status().is_none());
    supervisor.apply(start).unwrap();
    reap_for_exit_status(&mut supervisor);
    // Leave the failure unconsumed, then start a successful invocation.
    supervisor
        .replace_launch_spec(ProcessLaunchSpec::new("/usr/bin/true"))
        .unwrap();
    supervisor.apply(start).unwrap();
    assert!(supervisor.take_exit_status().is_none());
    reap_for_exit_status(&mut supervisor);
    assert!(supervisor.take_exit_status().unwrap().success());
    supervisor.apply(start).unwrap();
    reap_for_exit_status(&mut supervisor);
    supervisor
        .replace_launch_spec(ProcessLaunchSpec::new("/no-such-output-executable"))
        .unwrap();
    assert!(supervisor.apply(start).is_err());
    assert!(supervisor.take_exit_status().is_none());
}

#[test]
fn requested_termination_retains_the_reaped_exit_status() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::OutputAuthority,
        ProcessLaunchSpec::new("/usr/bin/sleep").arg("30"),
    );
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::OutputAuthority,
            delay: Duration::ZERO,
        })
        .unwrap();
    supervisor.request_termination().unwrap();
    reap_for_exit_status(&mut supervisor);
    assert!(!supervisor.take_exit_status().unwrap().success());
    assert!(supervisor.take_exit_status().is_none());
}

#[test]
fn supervisor_start_request_emits_immediate_start_without_consuming_restart_budget() {
    let state = SupervisorState::new(SupervisedProcessKind::WindowManager);
    let (state, command) = update_supervisor(
        state,
        SupervisorEvent::StartRequested,
        RestartPolicy::default(),
    );
    assert_eq!(state.restart_attempts, 0);
    assert!(!state.running);
    assert_eq!(
        command,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO
        }
    );
}

#[test]
fn supervisor_restart_request_consumes_budget_and_applies_backoff() {
    let policy = RestartPolicy {
        max_attempts: 4,
        initial_backoff: Duration::from_millis(25),
        max_backoff: Duration::from_millis(60),
    };
    let state = SupervisorState::new(SupervisedProcessKind::WindowManager);
    let (state, first) = update_supervisor(state, SupervisorEvent::RestartRequested, policy);
    let (state, second) = update_supervisor(state, SupervisorEvent::RestartRequested, policy);
    let (state, third) = update_supervisor(state, SupervisorEvent::RestartRequested, policy);
    let (state, fourth) = update_supervisor(state, SupervisorEvent::RestartRequested, policy);
    assert_eq!(state.restart_attempts, 4);
    assert_eq!(
        first,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO
        }
    );
    assert_eq!(
        second,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::from_millis(25)
        }
    );
    assert_eq!(
        third,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::from_millis(50)
        }
    );
    assert_eq!(
        fourth,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::from_millis(60)
        }
    );
}

#[test]
fn supervisor_gives_up_after_restart_budget_is_exhausted() {
    let policy = RestartPolicy {
        max_attempts: 1,
        initial_backoff: Duration::from_millis(10),
        max_backoff: Duration::from_millis(100),
    };
    let state = SupervisorState::new(SupervisedProcessKind::PortalBroker);
    let (state, first) = update_supervisor(state, SupervisorEvent::ProcessExited, policy);
    let (_state, second) = update_supervisor(state, SupervisorEvent::ProcessExited, policy);
    assert_eq!(
        first,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::PortalBroker,
            delay: Duration::ZERO
        }
    );
    assert_eq!(
        second,
        SupervisorCommand::GiveUp {
            process: SupervisedProcessKind::PortalBroker
        }
    );
}

#[test]
fn supervisor_healthy_event_resets_restart_budget() {
    let policy = RestartPolicy {
        max_attempts: 2,
        initial_backoff: Duration::from_millis(10),
        max_backoff: Duration::from_millis(100),
    };
    let state = SupervisorState::new(SupervisedProcessKind::MetadataBroker);
    let (state, _) = update_supervisor(state, SupervisorEvent::RestartRequested, policy);
    let (state, command) = update_supervisor(state, SupervisorEvent::ProcessHealthy, policy);
    assert!(state.running);
    assert_eq!(state.restart_attempts, 0);
    assert_eq!(command, SupervisorCommand::None);
}

#[test]
fn process_supervisor_spawns_and_observes_process_exit() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    let event = supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    assert_eq!(event, Some(SupervisorEvent::ProcessStarted));
    assert!(supervisor.child_id().is_some());
    reap_for_exit_status(&mut supervisor);
}

#[test]
fn runtime_broker_supervisors_start_and_observe_placeholder_exits() {
    let mut supervisors = RuntimeBrokerSupervisors::new(
        ProcessLaunchSpec::new("/usr/bin/true"),
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    let report = supervisors.start_placeholders().unwrap();
    assert_eq!(report.portal_start, Some(SupervisorEvent::ProcessStarted));
    assert_eq!(report.metadata_start, Some(SupervisorEvent::ProcessStarted));
    let mut portal_exit = report.portal_poll;
    let mut metadata_exit = report.metadata_poll;
    wait_for_exits("portal or metadata broker exit", || {
        if portal_exit.is_none() || metadata_exit.is_none() {
            let (portal, metadata) = supervisors.poll_all().unwrap();
            portal_exit = portal_exit.or(portal);
            metadata_exit = metadata_exit.or(metadata);
        }
        portal_exit.is_some() && metadata_exit.is_some()
    });
    assert_eq!(portal_exit, Some(SupervisorEvent::ProcessExited));
    assert_eq!(metadata_exit, Some(SupervisorEvent::ProcessExited));
    assert_eq!(supervisors.portal.child_id(), None);
    assert_eq!(supervisors.metadata.child_id(), None);
}

#[test]
fn runtime_authority_supervisor_reports_reduced_x_authority_health() {
    let mut supervisor =
        RuntimeAuthoritySupervisor::new_x_authority(ProcessLaunchSpec::new("/usr/bin/true"));
    let report = supervisor
        .start()
        .expect("placeholder authority should start");
    assert_eq!(report.start, Some(SupervisorEvent::ProcessStarted));
    assert_eq!(
        report.observations[0],
        SessionRuntimeObservation::AuthorityProcessHealthChanged {
            process: SupervisedProcessKind::SophiaXAuthority,
            state: BrokerHealthState::Ready,
            generation: 1,
            status_message_len: 0,
        }
    );
    let mut runtime = SessionRuntimeLoop::default();
    let mut observations = report.observations;
    let mut exit = report.poll;
    wait_for_exits("X authority exit", || {
        if exit.is_none() {
            let (event, next_observations) = supervisor.poll().expect("poll should succeed");
            exit = event;
            observations.extend(next_observations);
        }
        exit.is_some()
    });
    runtime
        .step_observations(observations.clone())
        .expect("authority health should be accepted");
    assert_eq!(exit, Some(SupervisorEvent::ProcessExited));
    assert_eq!(observations.len(), 2);
    assert_eq!(
        observations[1],
        SessionRuntimeObservation::AuthorityProcessHealthChanged {
            process: SupervisedProcessKind::SophiaXAuthority,
            state: BrokerHealthState::Stopped,
            generation: 2,
            status_message_len: 0,
        }
    );
    assert_eq!(
        runtime.state().x_authority_health,
        Some(RuntimeAuthorityHealth {
            process: SupervisedProcessKind::SophiaXAuthority,
            state: BrokerHealthState::Stopped,
            generation: 2,
            status_message_len: 0,
        })
    );
}

#[test]
fn process_supervisor_rejects_wrong_process_command() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    let error = supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::PortalBroker,
            delay: Duration::ZERO,
        })
        .unwrap_err();
    assert_eq!(
        error,
        ProcessSupervisorError::WrongProcess {
            expected: SupervisedProcessKind::WindowManager,
            actual: SupervisedProcessKind::PortalBroker
        }
    );
}

#[test]
fn process_supervisor_rejects_start_while_child_is_running() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/sleep").arg("1"),
    );
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    let error = supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap_err();
    assert_eq!(
        error,
        ProcessSupervisorError::AlreadyRunning {
            process: SupervisedProcessKind::WindowManager
        }
    );
    supervisor.terminate().unwrap();
    assert_eq!(supervisor.child_id(), None);
}

#[test]
fn process_supervisor_replaces_only_an_inactive_launch_spec() {
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    supervisor
        .replace_launch_spec(ProcessLaunchSpec::new("/usr/bin/sleep").arg("1"))
        .unwrap();
    assert_eq!(supervisor.launch_spec().program, "/usr/bin/sleep");

    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    assert!(matches!(
        supervisor.replace_launch_spec(ProcessLaunchSpec::new("/usr/bin/true")),
        Err(ProcessSupervisorError::AlreadyRunning {
            process: SupervisedProcessKind::WindowManager
        })
    ));
    supervisor.terminate().unwrap();
}

#[test]
fn namespace_supervisor_reports_the_actual_role_peer() {
    if std::env::var_os("SOPHIA_RUN_PROTECTION_DOMAIN_SMOKE").is_none() {
        return;
    }
    let domain =
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::SpatialPolicy]).unwrap();
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/sleep")
            .arg("5")
            .protection_domain(domain),
    );
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    let launcher = supervisor.child_id().unwrap();
    let peer = supervisor.peer_id().unwrap();
    assert_ne!(launcher, peer);
    assert_eq!(supervisor.protection_evidence().unwrap().peer_pid, peer);
    assert!(std::path::Path::new(&format!("/proc/{peer}/ns/pid")).exists());
    supervisor.terminate().unwrap();
}

#[test]
fn namespace_mounts_owned_filesystems_read_only_without_host_tree_disclosure() {
    if std::env::var_os("SOPHIA_RUN_PROTECTION_DOMAIN_SMOKE").is_none() {
        return;
    }
    let evidence =
        std::env::temp_dir().join(format!("sophia-protection-evidence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&evidence);
    std::fs::create_dir(&evidence).unwrap();
    let mut filesystem = ProtectionFilesystemManifest::new();
    filesystem.directory("devices").unwrap();
    filesystem.directory("devices/gpu").unwrap();
    filesystem
        .file("devices/gpu/vendor", b"0x1002\n".to_vec())
        .unwrap();
    filesystem.symlink("selected", "devices/gpu").unwrap();
    let domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::SpatialPolicy])
        .unwrap()
        .read_only_filesystem("/sys", filesystem)
        .unwrap()
        .path(ProtectionPath::read_write_at(&evidence, "/evidence"))
        .unwrap();
    let script = "set -eu; test \"$(cat /sys/selected/vendor)\" = 0x1002; \
                  test ! -e /sys/kernel; if touch /sys/new 2>/dev/null; then exit 1; fi; \
                  printf pass > /evidence/result";
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/sh")
            .arg("-c")
            .arg(script)
            .protection_domain(domain),
    );
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while supervisor.poll().unwrap().is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        std::fs::read_to_string(evidence.join("result")).unwrap(),
        "pass"
    );
    std::fs::remove_dir_all(evidence).unwrap();
}

/// A Nix-built executable from the host's store, when there is one.
fn host_store_executable() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/nix/store")
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("-coreutils-"))
        .map(|entry| entry.path().join("bin/true"))
        .find(|path| path.is_file())
}

#[test]
fn every_role_sees_a_present_store_read_only_and_runs_from_it() {
    if std::env::var_os("SOPHIA_RUN_PROTECTION_DOMAIN_SMOKE").is_none() {
        return;
    }
    let store = std::path::Path::new("/nix/store").is_dir();
    // The last /nix/store mount is the one the domain sees; it must be
    // read-only by its mount flags, not merely by ownership.
    let script = if store {
        "set -eu; test -d /nix/store; \
         if touch /nix/store/.sophia-write-probe 2>/dev/null; then exit 1; fi; \
         ro=0; while read -r _ _ _ _ mount options _; do \
         if [ \"$mount\" = /nix/store ]; then \
         case \"$options\" in ro|ro,*) ro=1 ;; *) ro=0 ;; esac; fi; \
         done < /proc/self/mountinfo; test \"$ro\" = 1; \
         \"$1\"; printf pass > /evidence/result"
    } else {
        "set -eu; test ! -e /nix; printf pass > /evidence/result"
    };
    let executable = host_store_executable();
    assert_eq!(
        executable.is_some(),
        store,
        "a host store needs a Nix-built executable"
    );
    for (kind, role) in [
        (
            SupervisedProcessKind::WindowManager,
            ProtectionDomainRole::SpatialPolicy,
        ),
        (
            SupervisedProcessKind::PortalBroker,
            ProtectionDomainRole::PortalBroker,
        ),
        (
            SupervisedProcessKind::MetadataBroker,
            ProtectionDomainRole::MetadataBroker,
        ),
        (
            SupervisedProcessKind::Shell,
            ProtectionDomainRole::MetadataShell,
        ),
        (
            SupervisedProcessKind::OutputAuthority,
            ProtectionDomainRole::OutputAuthority,
        ),
        (
            SupervisedProcessKind::SophiaXAuthority,
            ProtectionDomainRole::ApplicationFrontend,
        ),
        (
            SupervisedProcessKind::LockProvider,
            ProtectionDomainRole::LockProvider,
        ),
        (
            SupervisedProcessKind::ServiceProvider,
            ProtectionDomainRole::ServiceProvider,
        ),
    ] {
        let evidence = std::env::temp_dir().join(format!(
            "sophia-protection-store-{}-{role:?}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&evidence);
        std::fs::create_dir(&evidence).unwrap();
        let domain = ProtectionDomainSpec::linux_namespace([role])
            .unwrap()
            .path(ProtectionPath::read_write_at(&evidence, "/evidence"))
            .unwrap();
        let mut spec = ProcessLaunchSpec::new("/usr/bin/sh")
            .arg("-c")
            .arg(script)
            .arg("probe");
        if let Some(executable) = &executable {
            spec = spec.arg(executable);
        }
        let mut supervisor = ProcessSupervisor::new(kind, spec.protection_domain(domain));
        supervisor
            .apply(SupervisorCommand::StartProcess {
                process: kind,
                delay: Duration::ZERO,
            })
            .unwrap();
        reap_for_exit_status(&mut supervisor);
        assert_eq!(
            std::fs::read_to_string(evidence.join("result"))
                .ok()
                .as_deref(),
            Some("pass"),
            "{role:?}"
        );
        std::fs::remove_dir_all(evidence).unwrap();
    }
}

#[test]
fn nonblocking_termination_retains_child_while_neighbor_progresses() {
    let ready = std::env::temp_dir().join(format!("supervisor-stop-ready-{}", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    let mut owner = ProcessSupervisor::new(
        SupervisedProcessKind::Shell,
        ProcessLaunchSpec::new("/bin/sh")
            .arg("-c")
            .arg("trap '' TERM; echo ready > \"$1\"; while :; do sleep 1; done")
            .arg("fixture")
            .arg(&ready)
            .process_group(),
    );
    owner
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::Shell,
            delay: Duration::ZERO,
        })
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while !ready.exists() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let pid = owner.child_id();
    owner.request_termination().unwrap();
    owner.request_termination().unwrap();
    assert_eq!(owner.child_id(), pid);
    assert!(!owner.poll_termination().unwrap());
    assert!(matches!(
        owner.replace_launch_spec(ProcessLaunchSpec::new("/bin/true")),
        Err(ProcessSupervisorError::AlreadyRunning { .. })
    ));
    let mut neighbor = ProcessSupervisor::new(
        SupervisedProcessKind::Shell,
        ProcessLaunchSpec::new("/bin/true"),
    );
    neighbor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::Shell,
            delay: Duration::ZERO,
        })
        .unwrap();
    while neighbor.poll().unwrap().is_none() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(owner.child_id(), pid);
    while !owner.poll_termination().unwrap() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(owner.child_id().is_none());
    assert!(owner.poll_termination().unwrap());
    owner
        .replace_launch_spec(ProcessLaunchSpec::new("/bin/true"))
        .unwrap();
    std::fs::remove_file(ready).unwrap();
}

/// A launch in a protection domain and a handle on the program inside, both
/// from the moment the launch is reported.
#[cfg(target_os = "linux")]
fn protected_sleep(process_group: bool) -> (ProcessSupervisor, std::os::fd::OwnedFd) {
    let mut spec = ProcessLaunchSpec::new("/usr/bin/sleep")
        .arg("30")
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::OutputAuthority]).unwrap(),
        );
    if process_group {
        spec = spec.process_group();
    }
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::OutputAuthority, spec);
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::OutputAuthority,
            delay: Duration::ZERO,
        })
        .unwrap();
    let inside = sophia_linux_peer::child_exit_handle(supervisor.peer_id().unwrap()).unwrap();
    (supervisor, inside)
}

/// Whether the program has ended. It never stays behind a failed test.
#[cfg(target_os = "linux")]
fn ended(inside: &std::os::fd::OwnedFd) -> bool {
    let mut exit = [rustix::event::PollFd::new(
        inside,
        rustix::event::PollFlags::IN,
    )];
    let ended = rustix::event::poll(&mut exit, Some(&rustix::event::Timespec::default())).unwrap();
    let _ = rustix::process::pidfd_send_signal(inside, rustix::process::Signal::KILL);
    ended == 1
}

#[cfg(target_os = "linux")]
#[test]
fn a_stopped_protected_launch_leaves_no_program_behind() {
    let mut left = Vec::new();
    for process_group in [false, true] {
        // From the first moment of its start until long after it.
        for micros in [0, 200, 400, 600, 800, 1_000, 1_500, 3_000, 40_000] {
            for _ in 0..12 {
                let (mut supervisor, inside) = protected_sleep(process_group);
                std::thread::sleep(Duration::from_micros(micros));
                supervisor.terminate().unwrap();
                assert_eq!(supervisor.child_id(), None);
                if !ended(&inside) {
                    left.push((process_group, micros));
                }
            }
        }
    }
    assert!(left.is_empty(), "{} live on: {left:?}", left.len());
}

#[cfg(target_os = "linux")]
#[test]
fn a_protected_launch_has_ended_only_with_the_program_inside() {
    let mut reaped_first = 0;
    for round in 0..40 {
        let (mut supervisor, inside) = protected_sleep(true);
        if round % 2 == 0 {
            supervisor.request_termination().unwrap();
        } else {
            // The launcher ends without anybody asking.
            let launcher = supervisor.child_id().unwrap();
            let launcher = sophia_linux_peer::child_exit_handle(launcher).unwrap();
            rustix::process::pidfd_send_signal(&launcher, rustix::process::Signal::KILL).unwrap();
        }
        // An owner that sleeps for its maintenance wait finds the end, and the
        // handle that has fired does not keep it from sleeping.
        let mut exit = None;
        for _ in 0..80 {
            exit = supervisor.poll_after_owner_wait().unwrap();
            if exit.is_some() {
                break;
            }
            if supervisor.take_exit_status().is_some() {
                assert!(supervisor.exit_wait().is_none(), "round {round}");
                assert!(supervisor.child_id().is_some());
                reaped_first += 1;
            }
            let mut wait = Vec::from_iter(supervisor.exit_wait().map(|wait| wait.fd.clone()));
            let maintenance = rustix::event::Timespec {
                tv_sec: 0,
                tv_nsec: 25_000_000,
            };
            rustix::event::poll(&mut wait, Some(&maintenance)).unwrap();
        }
        assert_eq!(exit, Some(SupervisorEvent::ProcessExited));
        assert_eq!(supervisor.child_id(), None);
        assert!(ended(&inside), "round {round}");
    }
    println!("{reaped_first} times the launcher was reaped first");
}

/// Wait for a real signal handler inside the wrapper. PID 1 in a new PID
/// namespace can ignore TERM until its handler has been installed.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
#[test]
fn confined_logout_preserves_exit_status_and_escalates_only_after_grace() {
    use std::time::Instant;

    let root = std::env::temp_dir().join(format!("shell-term-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for (handler, code, logout) in [
        ("exit 0", Some(0), true),
        ("exit 3", Some(3), true),
        ("", None, true),
        ("exit 0", None, false),
    ] {
        let domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell])
            .unwrap()
            .path(ProtectionPath::read_write_at(&root, "/evidence"))
            .unwrap();
        let spec = ProcessLaunchSpec::new("/usr/bin/sh")
            .arg("-c")
            .arg(format!(
                "trap '{handler}' TERM; echo ready >/evidence/ready; while :; do sleep 0.05; done"
            ))
            .protection_domain(domain);
        let mut owner = ProcessSupervisor::new(SupervisedProcessKind::Shell, spec);
        owner
            .apply(SupervisorCommand::StartProcess {
                process: SupervisedProcessKind::Shell,
                delay: Duration::ZERO,
            })
            .unwrap();
        let inner = sophia_linux_peer::child_exit_handle(owner.peer_id().unwrap()).unwrap();
        let ready = root.join("ready");
        wait_for_exits("confined handler", || ready.exists());
        let start = Instant::now();
        if logout {
            owner.request_confined_shutdown().unwrap();
        }
        owner.request_confined_termination().unwrap();
        wait_for_exits("supervised exit", || owner.poll_termination().unwrap());
        let status = owner.take_exit_status().unwrap();
        assert!(ended(&inner));
        if let Some(code) = code {
            assert_eq!(status.code(), Some(code));
        } else {
            assert!(!status.success());
            if logout {
                assert!(start.elapsed() >= Duration::from_secs(2));
            } else {
                assert!(start.elapsed() < Duration::from_secs(2));
            }
        }
        std::fs::remove_file(ready).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn confined_client_and_broker_end_before_their_launchers() {
    for (process, role) in [
        (
            SupervisedProcessKind::NamespaceClient,
            ProtectionDomainRole::NamespaceClient,
        ),
        (
            SupervisedProcessKind::MetadataBroker,
            ProtectionDomainRole::MetadataBroker,
        ),
    ] {
        assert_inner_exits_first(process, role);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn confined_service_provider_ends_before_its_launcher() {
    assert_inner_exits_first(
        SupervisedProcessKind::ServiceProvider,
        ProtectionDomainRole::ServiceProvider,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn confined_lock_provider_ends_before_its_launcher() {
    assert_inner_exits_first(
        SupervisedProcessKind::LockProvider,
        ProtectionDomainRole::LockProvider,
    );
}

/// A dead inner program can still be an orphan. With the launcher stopped
/// it cannot relay a signal, reap, or exit before the inner pidfd fires.
#[cfg(target_os = "linux")]
fn assert_inner_exits_first(process: SupervisedProcessKind, role: ProtectionDomainRole) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::process::{Signal, pidfd_send_signal};

    let spec = ProcessLaunchSpec::new("/usr/bin/sleep")
        .arg("30")
        .process_group()
        .protection_domain(ProtectionDomainSpec::linux_namespace([role]).unwrap());
    let mut owner = ProcessSupervisor::new(process, spec);
    owner
        .apply(SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        })
        .unwrap();
    let pid = owner.child_id().unwrap();
    let launcher = sophia_linux_peer::child_exit_handle(pid).unwrap();
    let inner = sophia_linux_peer::child_exit_handle(owner.peer_id().unwrap()).unwrap();
    pidfd_send_signal(&launcher, Signal::STOP).unwrap();
    wait_for_exits("stopped launcher", || {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .unwrap()
            .lines()
            .any(|line| line.starts_with("State:\tT"))
    });
    owner.request_termination().unwrap();
    let mut events = [
        PollFd::new(&inner, PollFlags::IN),
        PollFd::new(&launcher, PollFlags::IN),
    ];
    let ready = poll(
        &mut events,
        Some(&Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        }),
    );
    let _ = pidfd_send_signal(&launcher, Signal::CONT);
    owner.terminate().unwrap();
    assert_eq!(ready.unwrap(), 1, "{process:?}");
    assert!(events[0].revents().contains(PollFlags::IN));
    assert!(!events[0].revents().contains(PollFlags::HUP));
    assert!(owner.exit_status().unwrap().code().is_some());
}
