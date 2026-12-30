//! Exercise the same policy and checkpoint pair as the Darwin guest under
//! the stock and private Linux launchers. No desktop devices or live Session are involved.
#![cfg(all(target_os = "linux", test))]
use super::policy_transport_worker::{
    self, PolicyFilesystemQids, PolicyTransportCommand as Command, PolicyTransportEvent as Event,
    PolicyTransportWorker,
};
use sophia_engine::PolicyProjectionReducer;
use sophia_protocol::*;
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionBackendKind, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind,
    authenticated_files::FileAuthenticationFactory,
};
use std::{
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::Arc,
};
#[path = "model.rs"]
mod model;
use model::{CAPS, Desktop, Phase};
#[path = "interactive.rs"]
mod interactive;
#[path = "../../../sophia-launch-authentication/examples/private_session/launch.rs"]
mod launch;

fn spec(program: &Path) -> ProcessLaunchSpec {
    let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::SpatialPolicy]).unwrap();
    wm_launch(program, domain)
}

fn wm_launch(program: &Path, domain: ProtectionDomainSpec) -> ProcessLaunchSpec {
    let domain = domain.path(ProtectionPath::read_only(program)).unwrap();
    ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(domain)
}

#[test]
fn a_private_wm_stream_cannot_gain_a_second_resource_or_an_issuer() {
    use sophia_runtime::LaunchChannel;
    let program = std::env::current_exe().unwrap();
    let extra = spec(&program)
        .protection_domain
        .unwrap()
        .path(ProtectionPath::read_only("/etc/hosts"))
        .unwrap();
    for launch in [
        spec(&program).env("PROBE_ROLE_FD", "5"),
        spec(&program).env("SOPHIA_WM_9P_SOCKET", "socket"),
        spec(&program).protection_domain(extra),
    ] {
        let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::WindowManager, launch);
        let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
        assert!(supervisor.start_with_private_role(channel).is_err());
        assert_eq!(supervisor.spawned_process_id(), None);
    }
    let mut supervisor =
        ProcessSupervisor::new(SupervisedProcessKind::WindowManager, spec(&program));
    let (_relay, _issuer, channel) = LaunchChannel::reserve_for_issuer(1).unwrap();
    assert!(supervisor.start_with_private_role(channel).is_err());
    assert_eq!(supervisor.spawned_process_id(), None);
}

#[test]
#[ignore = "requires a paired private WM, profile and action on Linux"]
fn a_private_wm_recovers_over_bubblewrap() {
    recover(ProtectionBackendKind::Bubblewrap);
}

#[cfg(feature = "experimental-linux-wm")]
#[test]
#[ignore = "requires a private WM, profile, action and the Linux comparison host"]
fn native_linux_matches_bubblewrap() {
    let native = recover(ProtectionBackendKind::LinuxWmProbe);
    let control = recover(ProtectionBackendKind::Bubblewrap);
    assert!(native == control, "different frames across launchers");
}

fn recover(backend: ProtectionBackendKind) -> (Vec<u8>, Vec<u8>) {
    use sophia_config::{
        ConfigGeneration, DesktopAuthority, DesktopProfileActivationKey, desktop_profile_fragment,
        load_prepared_desktop_profile,
    };
    eprintln!("WM backend {backend:?}");
    let domain = match backend {
        ProtectionBackendKind::Bubblewrap => {
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::SpatialPolicy]).unwrap()
        }
        #[cfg(feature = "experimental-linux-wm")]
        ProtectionBackendKind::LinuxWmProbe => ProtectionDomainSpec::linux_wm_probe(),
    };
    let profile = PathBuf::from(std::env::var_os("SOPHIA_PRIVATE_PROFILE").unwrap());
    let action = std::env::var("SOPHIA_PRIVATE_ACTION").unwrap();
    let prepared =
        load_prepared_desktop_profile(Some(&profile), ConfigGeneration::INITIAL).unwrap();
    let program = &prepared
        .candidates
        .session
        .components
        .window_manager
        .as_ref()
        .unwrap()
        .executable;
    let key = DesktopProfileActivationKey::from(&prepared.profile);
    let fragment: Arc<[u8]> = desktop_profile_fragment(&prepared.profile, DesktopAuthority::Policy)
        .unwrap()
        .into();
    let mut owner = launch::Owner::new();
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        wm_launch(program, domain),
    );
    let mut scene = interactive::Scene::new();
    let mut previous = None;
    let mut expected = None;
    let principal = 1;
    for attempt in 1..=2 {
        let launch::Launch {
            registration,
            worker,
            reservation,
            custody,
            stream,
        } = owner.start(
            &mut supervisor,
            principal,
            ProtectionDomainRole::SpatialPolicy,
            previous.as_ref(),
        );
        let evidence = supervisor.protection_evidence().unwrap();
        assert_eq!(evidence.backend, backend);
        assert_eq!(
            evidence.supervisor_pid != evidence.peer_pid,
            backend == ProtectionBackendKind::Bubblewrap
        );
        assert_eq!(supervisor.child_id(), Some(evidence.supervisor_pid));
        assert_eq!(supervisor.peer_id(), Some(evidence.peer_pid));
        let auth = owner
            .coordinator
            .endpoint()
            .bind(worker.clone(), b"wm".to_vec(), b"spatial-policy".to_vec())
            .unwrap();
        let epoch = registration.launch_generation();
        let mut session = scene.start(
            stream,
            epoch,
            key.digest().bytes(),
            Box::new(auth),
            Some(fragment.clone()),
            Some(principal),
        );
        owner.until("admission", |_| session.ready().then_some(()));
        session.submit("reset");
        owner.until("initial projection", |_| session.ready().then_some(()));
        if attempt == 1 {
            session.submit("add");
            owner.until("add", |_| session.ready().then_some(()));
            let before = session.frame();
            session.submit(&action);
            owner.until("action", |_| session.ready().then_some(()));
            let after = session.frame();
            assert!(before != after, "choose an action that changes the frame");
            expected = Some((before, after));
        } else {
            owner.until("refresh", |_| session.refreshed().then_some(()));
            owner.until("recovery", |_| session.ready().then_some(()));
            assert!(
                expected.as_ref().unwrap().1 == session.frame(),
                "layout or focus changed across replacement"
            );
        }
        assert!(custody.is_live().unwrap() && worker.live().unwrap());
        // The pending event read may report ESTALE once custody is revoked.
        // A disconnect before this boundary must always fail the check.
        eprintln!("WM retiring {epoch}");
        supervisor.request_termination().unwrap();
        assert!(!custody.is_live().unwrap() && !worker.live().unwrap());
        drop(session);
        owner.until("reap", |_| {
            supervisor.poll_termination().unwrap().then_some(())
        });
        owner.until("retirement", |c| {
            c.phase(registration).is_none().then_some(())
        });
        previous = Some(reservation);
    }
    expected.unwrap()
}
