//! Generic SDK peer in a private guest, with real Session placement, Factotum,
//! intake and source custody. No display or installed shell is involved.
use super::*;
use crate::namespace_launch::NativeLimits;
use std::os::unix::process::ExitStatusExt;
use std::time::Instant;

#[test]
#[ignore = "requires the disposable shell guest, two fresh leaves and the SDK peer"]
fn direct_launcher_logs_out_then_a_fault_kills_its_replacement() {
    let mut auth = factotum::Fixture::new();
    let root = Scratch::new();
    let mut owner = ShellComponentProcesses::new().unwrap();
    let mut selection = menu();
    selection.executable = "/usr/bin/shell-test".into();
    let slot = owner
        .add(
            &selection.id,
            selection.role,
            &root.0.join("endpoint"),
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    owner
        .authenticate(
            slot,
            LaunchPolicy {
                principal: 6,
                namespace: 2,
                audience: 6,
                role: ProtectionDomainRole::MetadataShell,
            },
            "launcher",
            auth.coordinator.endpoint(),
        )
        .unwrap();
    let plan = plan(selection);
    let groups = Path::new("/cg/lab");
    owner
        .select_native_pixels(NativeLimits::open(groups.to_owned()).unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    for (leaf, logout) in [("p1", true), ("p2", false)] {
        let deadline = Instant::now() + Duration::from_secs(15);
        let key = owner.start_linux_shell(slot, &plan, GRANTED).unwrap();
        while owner.phase(key).unwrap() != ComponentConnectionPhase::Connected {
            assert!(Instant::now() < deadline, "no authenticated launcher");
            auth.tick();
            let visit = owner.visit_authenticated(
                65536,
                &mut auth.coordinator,
                wake.notifier(),
                Instant::now(),
            );
            for (_, welcome) in visit.negotiations.into_iter().flatten() {
                let welcome = welcome.unwrap();
                assert_eq!(
                    (welcome.selected_revision, welcome.capabilities),
                    (19, 0x100009a0)
                );
            }
            assert!(
                visit.processes.iter().all(Option::is_none),
                "{:?}",
                visit.processes
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let group = groups.join(leaf);
        let supervisor = owner.slots[slot].process.as_ref().unwrap();
        let pid = supervisor.peer_id().unwrap();
        assert_eq!(supervisor.child_id(), Some(pid));
        assert_eq!(
            supervisor.protection_evidence().unwrap().backend,
            ProtectionBackendKind::LinuxShell
        );
        assert_eq!(
            fs::read_to_string(group.join("cgroup.procs"))
                .unwrap()
                .trim(),
            pid.to_string()
        );
        // Only this SDK fixture installs its TERM handler after the final
        // negotiation reply. Its unreaped PID stays in supervisor custody.
        // Keep serving the wire until the child can no longer exit on EOF
        // during that last dispatch. No extra inherited handle is needed.
        let term = 1_u64 << (rustix::process::Signal::TERM.as_raw() - 1);
        loop {
            let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
            let caught = status
                .lines()
                .find_map(|line| line.strip_prefix("SigCgt:"))
                .unwrap();
            if u64::from_str_radix(caught.trim(), 16).unwrap() & term != 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "SDK peer never installed its TERM handler"
            );
            assert!(owner.turn_connected().iter().all(Option::is_none));
            std::thread::sleep(Duration::from_millis(1));
        }
        if logout {
            owner.request_logout(key).unwrap();
        } else {
            owner.request_stop(key).unwrap();
        }
        let supervisor = owner.slots[slot].process.as_mut().unwrap();
        while !supervisor.poll_termination().unwrap() {
            assert!(Instant::now() < deadline, "unreaped producer");
            std::thread::sleep(Duration::from_millis(1));
        }
        let status = supervisor.exit_status().unwrap();
        if logout {
            assert!(status.success(), "logout: {status}");
        } else {
            assert_eq!(
                status.signal(),
                Some(rustix::process::Signal::KILL.as_raw()),
                "fault: {status}"
            );
        }
        while owner.process_retained(key) {
            assert!(Instant::now() < deadline, "undrained producer");
            auth.tick();
            let visit = owner.visit_authenticated(
                65536,
                &mut auth.coordinator,
                wake.notifier(),
                Instant::now(),
            );
            for event in visit.processes.into_iter().flatten() {
                assert!(
                    matches!(event, ComponentProcessEvent::ProcessRetired(_, Ok(()))),
                    "{event:?}"
                );
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            fs::read_to_string(group.join("pids.current"))
                .unwrap()
                .trim(),
            "0"
        );
    }
}

#[test]
#[ignore = "requires two supplied, packaged pull producers in the disposable shell guest"]
fn packaged_pull_pair_shares_session_but_has_separate_leaves() {
    run_pair(false);
}

#[test]
#[ignore = "requires a packaged pair and a panel with a clock and system reader in the guest"]
fn panel_reads_services_and_presents_beside_the_launcher() {
    run_pair(true);
}

fn run_pair(with_reader: bool) {
    let services = HostServices::new(false);
    let root = Scratch::new();
    let mut auth = factotum::Fixture::new();
    let mut owner = ShellComponentProcesses::new().unwrap();
    let bar = ShellComponentConfig {
        id: "panel".into(),
        services: if with_reader {
            vec![ServiceName::System]
        } else {
            vec![]
        },
        role: ShellComponentRole::Bar,
        executable: "/usr/bin/bar-test".into(),
        config: Some("/etc/panel.kdl".into()),
        reservation: Some(ShellComponentReservation {
            edge: ShellComponentEdge::Top,
            max_thickness: 24,
        }),
        ..menu()
    };
    let launcher = ShellComponentConfig {
        executable: "/usr/bin/shell-test".into(),
        ..menu()
    };
    let mut plans = Vec::new();
    for (selection, principal, role) in [(bar, 4, "bar"), (launcher, 6, "launcher")] {
        let slot = owner
            .add(
                &selection.id,
                selection.role,
                &root.0.join(role),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
        owner
            .authenticate(
                slot,
                LaunchPolicy {
                    principal,
                    namespace: 2,
                    audience: principal,
                    role: ProtectionDomainRole::MetadataShell,
                },
                role,
                auth.coordinator.endpoint(),
            )
            .unwrap();
        if !selection.services.is_empty() {
            owner
                .grant_services(
                    slot,
                    ServiceGrant {
                        host: services.clone(),
                        services: vec![ServiceId::System],
                        actions: vec![],
                    },
                    &root.0.join("reader"),
                    auth.coordinator.endpoint(),
                )
                .unwrap();
        }
        plans.push((slot, plan(selection)));
    }
    let groups = Path::new("/cg/lab");
    owner
        .select_native_pixels(NativeLimits::open(groups.to_owned()).unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut keys = Vec::new();
    let mut peers = Vec::new();
    for ((slot, plan), leaf) in plans.iter().zip(["p1", "p2"]) {
        let key = owner.start_linux_shell(*slot, plan, GRANTED).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut greeted = false;
        while owner.phase(key).unwrap() != ComponentConnectionPhase::Connected {
            assert!(Instant::now() < deadline, "not connected in {leaf}");
            auth.tick();
            let visit = owner.visit_authenticated(
                65536,
                &mut auth.coordinator,
                wake.notifier(),
                Instant::now(),
            );
            let failures = owner.turn_connected();
            assert!(failures.iter().all(Option::is_none), "{failures:?}");
            for (who, welcome) in visit.negotiations.into_iter().flatten() {
                assert_eq!(who, key);
                assert_eq!(welcome.unwrap().selected_revision, 19);
                greeted = true;
            }
            assert!(
                visit.processes.iter().all(Option::is_none),
                "{:?}",
                visit.processes
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(greeted);
        let process = owner.slots[*slot].process.as_ref().unwrap();
        let pid = process.peer_id().unwrap();
        assert_eq!(process.child_id(), Some(pid));
        assert_eq!(
            process.protection_evidence().unwrap().backend,
            ProtectionBackendKind::LinuxShell
        );
        assert!(!peers.contains(&pid));
        peers.push(pid);
        keys.push(key);
    }
    let start = Instant::now();
    let mut facts = false;
    let mut digests = Vec::new();
    let mut presented = None;
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "bar stalled after {} frames with {} readers",
            digests.len(),
            services.state().system.readers()
        );
        auth.tick();
        let visit = owner.visit_authenticated(
            65536,
            &mut auth.coordinator,
            wake.notifier(),
            Instant::now(),
        );
        assert!(
            visit.processes.iter().all(Option::is_none),
            "{:?}",
            visit.processes
        );
        let failures = owner.turn_connected();
        assert!(failures.iter().all(Option::is_none), "{failures:?}");
        if with_reader {
            let now = owner.connections().content_clock_msec();
            let drew = owner
                .with_connection(keys[0], |wire| {
                    super::super::native_bar_guest::drive(wire, now, &mut facts, &mut digests)
                })
                .unwrap();
            if drew && digests.len() >= 2 && services.state().system.readers() == 1 {
                presented.get_or_insert_with(Instant::now);
            }
            if presented.is_some_and(|time| time.elapsed() >= Duration::from_millis(25)) {
                assert_eq!(services.state().system.readers(), 1);
                eprintln!("active system-readers=1 frames={}", digests.len());
                break;
            }
        } else if start.elapsed() >= Duration::from_millis(250) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    for ((key, pid), leaf) in keys.iter().zip(&peers).zip(["p1", "p2"]) {
        assert_eq!(
            owner.phase(*key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        assert_eq!(
            fs::read_to_string(groups.join(leaf).join("cgroup.procs"))
                .unwrap()
                .trim(),
            pid.to_string()
        );
        eprintln!("connected revision=19 leaf={leaf} direct={pid}");
    }
    for key in &keys {
        owner.request_logout(*key).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    for (slot, _) in &plans {
        let process = owner.slots[*slot].process.as_mut().unwrap();
        while !process.poll_termination().unwrap() {
            assert!(Instant::now() < deadline, "unreaped producer");
            std::thread::sleep(Duration::from_millis(1));
        }
        let status = process.exit_status().unwrap();
        assert!(status.success(), "logout slot {slot}: {status}");
    }
    while keys.iter().any(|key| owner.process_retained(*key)) {
        assert!(Instant::now() < deadline, "undrained producer");
        auth.tick();
        let visit = owner.visit_authenticated(
            65536,
            &mut auth.coordinator,
            wake.notifier(),
            Instant::now(),
        );
        for event in visit.processes.into_iter().flatten() {
            assert!(
                matches!(event, ComponentProcessEvent::ProcessRetired(_, Ok(()))),
                "{event:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(services.state().system.readers(), 0);
    for leaf in ["p1", "p2"] {
        assert_eq!(
            fs::read_to_string(groups.join(leaf).join("pids.current"))
                .unwrap()
                .trim(),
            "0"
        );
    }
}
