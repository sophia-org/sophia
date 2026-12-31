//! One Session owner and one in-process reader exercise all four providers.
//! Run inside the private simulated sound check.
use super::*;
use sophia_protocol::service_files::ServiceState::{Available, Waiting};
use sophia_protocol::{NamespaceCapabilities, NamespaceProfile};
use sophia_runtime::ProtectionBackendKind;
use std::path::PathBuf;

#[test]
#[ignore = "requires a system battery with charge data, SOPHIA_TEST_PROVIDERS and simulated sound"]
fn four_native_providers_share_lock_and_keep_separate_authority() {
    assert_eq!(std::env::var("SIMULATED_SOUND").as_deref(), Ok("1"));
    let sandbox = PathBuf::from(std::env::var_os("SIMULATED_SOUND_DIR").unwrap());
    assert_eq!(volume::directory().unwrap(), sandbox.join("run/pulse"));
    let bin = PathBuf::from(std::env::var_os("SOPHIA_TEST_PROVIDERS").unwrap());
    assert!(bin.is_absolute());
    let names = [
        ServiceName::System,
        ServiceName::Battery,
        ServiceName::Network,
        ServiceName::Volume,
    ];
    let selections = names.map(|service| sophia_config::ServiceProviderConfig {
        service,
        id: service.as_str().to_owned(),
        executable: bin.join(format!("sophia-{}", service.as_str())),
    });
    let registry = factotum::namespaces();
    let mut auth = factotum::Fixture::with_namespaces(registry.clone());
    let wake = sophia_wake::Wake::new().unwrap();
    let missing = sandbox.join("absent");
    let launcher =
        Launcher::parse(&["--service-launch=native".into()], &missing.join("bwrap")).unwrap();
    let mut providers = ServiceProviders::prepare(
        &selections,
        &missing.join("endpoint"),
        &launcher,
        || {
            Ok(registry
                .lock()
                .unwrap()
                .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE)
                .id)
        },
        || auth.coordinator.endpoint(),
    )
    .unwrap();
    let host = providers.host().clone();
    let _reader = native::reader(&host, names.map(service_id).to_vec());
    let collect = |providers: &mut ServiceProviders, auth: &mut factotum::Fixture| {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            auth.tick();
            providers.poll(Instant::now(), &mut auth.coordinator, wake.notifier());
            let state = host.state();
            let ready = [
                matches!(state.system.current().1, Available(f) if f.memory.is_some()),
                matches!(state.battery.current().1, Available(f) if f.charge_permille.is_some()),
                matches!(state.network.current().1, Available(_)),
                matches!(state.volume().current().1, Available(f) if f.output.default_device.is_some()),
            ];
            if ready.iter().all(|value| *value) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "system, battery, network, volume readiness: {ready:?}"
            );
        }
        let mut generations = std::collections::BTreeMap::new();
        for provider in &providers.providers {
            assert!(!provider.transport.named());
            let State::Running {
                child,
                registration,
                negotiated: true,
            } = &provider.state
            else {
                panic!("missing provider");
            };
            let proof = child.supervisor.protection_evidence().unwrap();
            assert_eq!(
                proof.backend,
                ProtectionBackendKind::LinuxProvider(service_id(provider.name))
            );
            assert!(
                generations
                    .insert(registration.launch_generation(), provider.name)
                    .is_none()
            );
        }
        assert_eq!(generations.len(), names.len());
        generations
    };
    let first = collect(&mut providers, &mut auth);
    providers.set_locked(true, Instant::now());
    let withdrawn = || {
        let mut state = host.state();
        assert_eq!(state.system.current().1, Waiting);
        assert_eq!(state.battery.current().1, Waiting);
        assert_eq!(state.network.current().1, Waiting);
        assert_eq!(state.volume().current().1, Waiting);
        for id in names.map(service_id) {
            assert!(!state.demand(id).unwrap().active);
        }
    };
    withdrawn();
    // Allow queued publications to arrive while the lock is still held.
    for _ in 0..16 {
        auth.tick();
        providers.poll(Instant::now(), &mut auth.coordinator, wake.notifier());
        withdrawn();
    }
    providers.set_locked(false, Instant::now());
    assert_eq!(collect(&mut providers, &mut auth), first);

    // Restart Network without disturbing the other three launches.
    let network = providers
        .providers
        .iter_mut()
        .find(|p| p.name == ServiceName::Network)
        .unwrap();
    let State::Running { child, .. } = &mut network.state else {
        panic!("network provider not running");
    };
    child.supervisor.request_termination().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.state().demand(ServiceId::Network).is_some() {
        assert!(Instant::now() < deadline, "network grant still active");
        auth.tick();
        providers.poll(Instant::now(), &mut auth.coordinator, wake.notifier());
    }
    assert_eq!(host.state().network.current().1, Waiting);
    let replacement = collect(&mut providers, &mut auth);
    for (generation, name) in first {
        if name == ServiceName::Network {
            assert!(!replacement.contains_key(&generation));
        } else {
            assert_eq!(replacement.get(&generation), Some(&name));
        }
    }
    drop(providers);
    for id in names.map(service_id) {
        assert!(host.state().demand(id).is_none());
    }
    assert!(!missing.exists());
}
