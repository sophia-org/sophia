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
                Some(rustix::process::Signal::KILL.as_raw())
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
