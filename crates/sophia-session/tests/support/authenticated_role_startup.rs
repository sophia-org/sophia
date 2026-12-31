//! Launch-owner scheduling and cancellation, with no display or native device.
#![cfg(test)]
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use sophia_runtime::{
    ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec, SupervisedProcessKind,
};

fn startup(launches: &LaunchCoordinator, delay: Duration, now: Instant) -> Startup {
    let supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/sleep")
            .arg("20")
            .protection_domain(
                ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::SpatialPolicy])
                    .unwrap(),
            ),
    );
    Startup::new(
        supervisor,
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay,
        },
        launches.endpoint(),
        Recipe {
            policy: LaunchPolicy {
                principal: 3,
                namespace: 2,
                audience: 3,
                role: ProtectionDomainRole::SpatialPolicy,
            },
            uname: b"wm".to_vec(),
            aname: b"spatial-policy".to_vec(),
        },
        now,
    )
    .unwrap()
}

#[test]
fn unavailable_factotum_never_spawns_and_has_a_bounded_startup_deadline() {
    let mut launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
    let wake = sophia_wake::Wake::new().unwrap();
    let now = Instant::now();
    let mut startup = startup(&launches, Duration::ZERO, now);
    assert!(
        startup
            .poll(&mut launches, wake.notifier(), now)
            .unwrap()
            .is_none()
    );
    assert!(startup.supervisor.as_ref().unwrap().child_id().is_none());
    assert!(startup.registration.is_none());
    let error = startup
        .poll(
            &mut launches,
            wake.notifier(),
            now + Duration::from_secs(10),
        )
        .err()
        .unwrap();
    assert_eq!(error, "authenticated role launch deadline");
    assert!(startup.supervisor.is_none() && startup.spawning.is_none());
}

#[test]
fn restart_backoff_and_cancellation_do_not_spend_a_launch_early() {
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let now = Instant::now();
    let mut startup = startup(&auth.coordinator, Duration::from_secs(1), now);
    assert!(
        startup
            .poll(&mut auth.coordinator, wake.notifier(), now)
            .unwrap()
            .is_none()
    );
    assert!(
        startup.registration.is_none(),
        "restart backoff must precede launch registration"
    );
    startup.cancel(
        &mut auth.coordinator,
        now,
        "cancelled during backoff".into(),
    );
    assert_eq!(
        startup
            .poll(&mut auth.coordinator, wake.notifier(), now)
            .err()
            .unwrap(),
        "cancelled during backoff"
    );
    assert!(startup.supervisor.is_none());
    assert!(auth.coordinator.ready());
}

#[test]
fn cancellation_reclaims_the_outstanding_spawn_before_replacement() {
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut startup = startup(&auth.coordinator, Duration::ZERO, Instant::now());
    let deadline = Instant::now() + Duration::from_secs(10);
    while startup.spawning.is_none() {
        assert!(Instant::now() < deadline, "protected spawn starts");
        auth.tick();
        assert!(
            startup
                .poll(&mut auth.coordinator, wake.notifier(), Instant::now())
                .unwrap()
                .is_none()
        );
    }
    let registration = startup.registration.unwrap();
    startup.cancel(
        &mut auth.coordinator,
        Instant::now(),
        "cancelled outstanding spawn".into(),
    );
    assert_eq!(auth.coordinator.phase(registration), Some(Phase::Retiring));
    loop {
        assert!(
            Instant::now() < deadline,
            "cancelled spawn returns ownership"
        );
        auth.tick();
        match startup.poll(&mut auth.coordinator, wake.notifier(), Instant::now()) {
            Ok(None) => {}
            Ok(Some(_)) => panic!("cancelled launch must never publish an authenticated worker"),
            Err(error) => {
                assert_eq!(error, "cancelled outstanding spawn");
                break;
            }
        }
    }
    assert!(
        startup.spawning.is_none() && startup.supervisor.is_none() && startup.lease.is_none(),
        "cancelled launch must reclaim its spawn before allowing replacement"
    );
}

#[test]
fn busy_registry_defers_binding_without_reactivating_or_losing_revocation() {
    use sophia_protocol::namespace_view::{EndpointProtocol, ServiceReference};
    for revoke in [false, true] {
        let registry = factotum::namespaces();
        let mut auth = factotum::Fixture::with_namespaces(registry.clone());
        let wake = sophia_wake::Wake::new().unwrap();
        let mut role = startup(&auth.coordinator, Duration::ZERO, Instant::now());
        let advance = |role: &mut Startup, auth: &mut factotum::Fixture| {
            auth.tick();
            role.advance(&mut auth.coordinator, wake.notifier(), Instant::now())
        };
        assert!(advance(&mut role, &mut auth).unwrap().is_none());
        let registration = role.registration.unwrap();
        let mut guard = registry.lock().unwrap();
        let grant = guard
            .own_endpoint_grant(sophia_runtime::EndpointGrantPolicy {
                namespace: sophia_protocol::NamespaceId::from_raw(2),
                principal: 3,
                launch_generation: registration.launch_generation(),
                audience: 3,
                service: ServiceReference {
                    identity: 20,
                    generation: 1,
                    protocol: EndpointProtocol::NineP2000L,
                    interface: "spatial-policy".into(),
                    version: 1,
                },
            })
            .unwrap();
        role.grant = Some(grant.lease().clone());
        while auth.coordinator.phase(registration) != Some(Phase::Active) {
            assert!(advance(&mut role, &mut auth).unwrap().is_none());
        }
        let pid = role.supervisor.as_ref().unwrap().child_id().unwrap();
        assert!(advance(&mut role, &mut auth).unwrap().is_none());
        drop(guard);
        if revoke {
            drop(grant);
            let error = advance(&mut role, &mut auth).err().unwrap();
            assert!(error.starts_with("role endpoint:"));
            role.retire();
        } else {
            let started = advance(&mut role, &mut auth).unwrap().unwrap();
            assert_eq!(started.supervisor.child_id(), Some(pid));
            assert_eq!(started.registration, registration);
        }
    }
}

#[test]
fn stop_reaps_a_returned_spawn_and_preserves_its_result() {
    for protected in [true, false] {
        let mut auth = factotum::Fixture::new();
        let wake = sophia_wake::Wake::new().unwrap();
        let mut startup = startup(&auth.coordinator, Duration::ZERO, Instant::now());
        if !protected {
            startup
                .supervisor
                .as_mut()
                .unwrap()
                .replace_launch_spec(ProcessLaunchSpec::new("/usr/bin/sleep"))
                .unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while startup.spawning.is_none() {
            assert!(Instant::now() < deadline);
            auth.tick();
            assert!(
                startup
                    .poll(&mut auth.coordinator, wake.notifier(), Instant::now())
                    .unwrap()
                    .is_none()
            );
        }
        // The spawn worker alone rings this wake, after publishing its result.
        assert!(wake.wait(Some(deadline)).unwrap());
        let registration = startup.registration.unwrap();
        let outcome = loop {
            assert!(Instant::now() < deadline);
            let result = startup.poll_stop(&mut auth.coordinator, Instant::now());
            if startup.finished() {
                break result;
            }
            result.unwrap();
            auth.tick();
        };
        if protected {
            outcome.unwrap();
        } else {
            assert_eq!(
                outcome.unwrap_err(),
                sophia_runtime::ProcessSupervisorError::ProtectedLaunchRequired.to_string()
            );
        }
        assert!(
            startup.spawning.is_none() && startup.supervisor.is_none() && startup.lease.is_none()
        );
        assert!(!matches!(
            auth.coordinator.phase(registration),
            Some(Phase::Active)
        ));
    }
}
