//! Protected live Session broker integration without a desktop or device access.
#![cfg(test)]
use super::*;
use sophia_protocol::{AuthorityClientId, AuthorityClientMetadataCandidate};
use sophia_protocol::{
    DisplayLabel, MetadataDisclosure, ReducedMetadataCandidate, ToplevelActionCapabilityRef,
};

#[test]
#[ignore = "requires SOPHIA_TEST_EXECUTABLE and SOPHIA_TEST_BUBBLEWRAP absolute paths"]
fn protected_broker_exit_wakes_the_owner_and_fallback_reaps() {
    let executable = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_EXECUTABLE").unwrap());
    let bubblewrap = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_BUBBLEWRAP").unwrap());
    check_exit(|| LiveMetadataBroker::start_executable(&executable, &bubblewrap).unwrap());
}

fn reaped(pid: u32) {
    use rustix::process::{Pid, WaitOptions, waitpid};
    let pid = Pid::from_raw(pid as i32).unwrap();
    assert!(matches!(
        waitpid(Some(pid), WaitOptions::NOHANG),
        Err(rustix::io::Errno::CHILD)
    ));
}

fn check_exit(start: impl Fn() -> LiveMetadataBroker) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    for fallback in [false, true] {
        let mut broker = start();
        let pid = broker.supervisor.child_id().unwrap();
        let fd = broker
            .exit_wait_fd()
            .unwrap()
            .as_fd()
            .try_clone_to_owned()
            .unwrap();
        if fallback {
            broker.exit_fd.take();
        }
        assert_eq!(broker.exit_wait_fd().is_none(), fallback);
        broker.poll().unwrap();
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
        if fallback {
            broker.driver.close().unwrap();
        } else {
            // The child and the socket can both be ready before the next visit.
            broker.supervisor.request_termination().unwrap();
            assert!(!broker.driver.closed());
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(
            sophia_wake::wait(&mut fds, Some(deadline)).unwrap(),
            "broker did not exit"
        );
        assert!(fds[0].revents().contains(PollFlags::IN));
        assert_eq!(
            broker.poll().unwrap_err().to_string(),
            "protected metadata broker exited"
        );
        assert!(broker.supervisor.child_id().is_none());
        reaped(pid);
    }
}

#[test]
#[ignore = "requires SOPHIA_TEST_EXECUTABLE and SOPHIA_TEST_BUBBLEWRAP absolute paths"]
fn protected_live_broker_routes_and_retires_native_metadata() {
    let executable = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_EXECUTABLE").unwrap());
    let bubblewrap = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_BUBBLEWRAP").unwrap());
    assert!(executable.is_absolute() && bubblewrap.is_absolute());
    check_metadata(LiveMetadataBroker::start_executable(&executable, &bubblewrap).unwrap());
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-broker"))]
#[test]
#[ignore = "requires SOPHIA_TEST_NATIVE_BROKER pointing to the paired broker image"]
fn native_broker_proves_identity_disclosure_and_reaping() {
    use sophia_runtime::ProtectionBackendKind;
    let image = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_NATIVE_BROKER").unwrap());
    let start = || {
        let broker = LiveMetadataBroker::start_native(&image).unwrap();
        let proof = broker.supervisor.protection_evidence().unwrap();
        assert!(matches!(
            proof.backend,
            ProtectionBackendKind::LinuxMetadataBroker { .. }
        ));
        assert_eq!(proof.supervisor_pid, proof.peer_pid);
        assert_eq!(Some(proof.peer_pid), broker.supervisor.child_id());
        broker
    };
    let broker = start();
    let pid = broker.supervisor.child_id().unwrap();
    check_metadata(broker);
    reaped(pid);
    check_exit(start);
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-broker"))]
#[test]
#[ignore = "requires the paired broker next to the test executable, a private WM profile and action"]
fn native_wm_recovers_with_the_session_broker_connected() {
    use sophia_config::{ConfigGeneration, load_prepared_desktop_profile};
    use sophia_runtime::{ProtectionBackendKind, ProtectionDomainSpec};
    let profile = std::path::PathBuf::from(std::env::var_os("SOPHIA_PRIVATE_PROFILE").unwrap());
    let prepared =
        load_prepared_desktop_profile(Some(&profile), ConfigGeneration::INITIAL).unwrap();
    let wm = &prepared
        .candidates
        .session
        .components
        .window_manager
        .as_ref()
        .unwrap()
        .executable;
    let parse = |choice: &str| {
        PersistentXtermSessionConfig::from_args(&[
            "--no-config".into(),
            "--session-mode=normal".into(),
            format!("--wm-process={}", wm.display()),
            format!("--wm-launch={choice}"),
            "--bubblewrap=/usr/bin/false".into(),
            "--factotum-agent=/usr/bin/false".into(),
            "--factotum-pam-helper=/usr/bin/false".into(),
        ])
        .unwrap()
    };
    for choice in ["bubblewrap", "private-bubblewrap"] {
        let error = LiveMetadataBroker::start_selected(&parse(choice), |program| {
            assert_eq!(program, std::path::Path::new("/usr/bin/false"));
            Err("control selected".into())
        })
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "control selected");
    }
    let mut broker = LiveMetadataBroker::start_selected(&parse("native"), |_| {
        panic!("native selection tried the ordinary launcher")
    })
    .unwrap();
    let pid = broker.supervisor.child_id().unwrap();
    super::super::private_linux_wm::recover(
        ProtectionDomainSpec::linux_wm_probe(),
        ProtectionBackendKind::LinuxWmProbe,
    );
    broker.poll().unwrap();
    assert_eq!(broker.supervisor.child_id(), Some(pid));
    check_metadata(broker);
    reaped(pid);
}

fn check_metadata(mut broker: LiveMetadataBroker) {
    let surface = SurfaceId::new(17, 2);
    let client = AuthorityClientId::from_raw(7);
    let other = AuthorityClientId::from_raw(8);
    assert!(
        broker
            .admit_surface(client, surface, NamespaceProfile::Confined)
            .unwrap()
            .is_some()
    );
    assert!(
        broker
            .admit_surface(client, surface, NamespaceProfile::Confined)
            .unwrap()
            .is_none()
    );
    assert!(
        broker
            .admit_surface(other, surface, NamespaceProfile::Confined)
            .is_err()
    );
    let candidate = ReducedMetadataCandidate {
        surface,
        disclosure: MetadataDisclosure::ClassOnly,
        label: Some(DisplayLabel {
            text: "Editor".into(),
            redacted: false,
        }),
        generation: 1,
    };
    assert!(
        broker
            .apply_candidate(AuthorityClientMetadataCandidate {
                client: other,
                candidate: candidate.clone()
            })
            .is_err()
    );
    assert!(broker.descriptors().is_empty());
    broker
        .apply_candidate(AuthorityClientMetadataCandidate {
            client,
            candidate: candidate.clone(),
        })
        .unwrap();
    let sources = broker.shell_sources(&[surface].into());
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].descriptor.label.as_ref().unwrap().text, "Editor");
    let grant = sources[0].grant;
    let action = ToplevelActionCapabilityRef {
        token: grant.token,
        issuer_epoch: broker.connection_epoch(),
        issuer_revocation_epoch: grant.revocation_epoch,
        recipient_epoch: 1,
        target_slot: 1,
        target_generation: grant.target_generation,
    };
    assert_eq!(broker.resolve_toplevel_action(action), Some(surface));
    let mut newer = candidate.clone();
    newer.generation = 2;
    broker
        .apply_candidate(AuthorityClientMetadataCandidate {
            client,
            candidate: newer,
        })
        .unwrap();
    assert_eq!(broker.resolve_toplevel_action(action), None);
    broker.poll().unwrap();
    broker.retire_surface(surface).unwrap();
    broker.retire_surface(surface).unwrap();
    assert!(broker.descriptors().is_empty());
    assert!(broker.shell_sources(&[surface].into()).is_empty());
    assert!(
        broker
            .admit_surface(client, surface, NamespaceProfile::Confined)
            .unwrap()
            .is_none()
    );
    broker
        .apply_candidate(AuthorityClientMetadataCandidate { client, candidate })
        .unwrap();
    assert!(broker.descriptors().is_empty());
    // A retirement arriving before admission must also prevent later admission.
    let unseen = SurfaceId::new(18, 2);
    broker.retire_surface(unseen).unwrap();
    assert!(
        broker
            .admit_surface(client, unseen, NamespaceProfile::Confined)
            .unwrap()
            .is_none()
    );
}
