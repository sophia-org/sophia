//! Real Factotum registration and protected process lifetime; no display.
#![cfg(test)]
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use sophia_config::namespace_policy::NamespaceRecipeConfig;
use sophia_protocol::namespace_view::{ServiceAvailability, ServiceReference};
use sophia_runtime::ProtectionDomainSpec;
use std::os::unix::fs::DirBuilderExt;
use std::time::Duration;

#[path = "namespace_inspection_dispatch.rs"]
mod dispatch;

#[path = "namespace_portal_dispatch.rs"]
mod portal_dispatch;

#[path = "namespace_window_dispatch.rs"]
mod window_dispatch;

#[path = "namespace_service_dispatch.rs"]
mod service_dispatch;

#[path = "namespace_application_process.rs"]
mod application_process;

pub(super) struct Fixture {
    pub(super) auth: factotum::Fixture,
    pub(super) service: NamespaceLaunchService,
    pub(super) root: PathBuf,
    pub(super) wake: sophia_wake::Wake,
}
impl Fixture {
    fn new() -> Self {
        Self::with_profile(sophia_protocol::NamespaceProfile::Confined)
    }
    pub(super) fn with_profile(profile: sophia_protocol::NamespaceProfile) -> Self {
        Self::with_capabilities(profile, sophia_protocol::NamespaceCapabilities::NONE)
    }
    fn with_capabilities(
        profile: sophia_protocol::NamespaceProfile,
        capabilities: sophia_protocol::NamespaceCapabilities,
    ) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "s318-launch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        std::fs::write(
            root.join("recipe"),
            "namespace-recipe 1\nmount inspection roles/status\n",
        )
        .unwrap();
        let registry = Arc::new(Mutex::new(
            NamespaceRegistry::with_namespace(
                31,
                sophia_protocol::NamespaceContext::new(
                    NamespaceId::from_raw(2),
                    profile,
                    capabilities,
                )
                .unwrap(),
            )
            .unwrap(),
        ));
        let service = NamespaceLaunchService::new(registry.clone(), root.clone());
        #[cfg(all(feature = "native-pixel-pull", not(t461_pull)))]
        let service = service.unlimited_native();
        Self {
            auth: factotum::Fixture::with_namespaces(registry),
            service,
            root,
            wake: sophia_wake::Wake::new().unwrap(),
        }
    }
    pub(super) fn request(&self) -> ClientLaunchRequest {
        ClientLaunchRequest {
            x11_target: None,
            diagnostic: None,
            pipes: None,
            running: None,
            launch: ProcessLaunchSpec::new("/usr/bin/sleep")
                .arg("30")
                .protection_domain(
                    ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                        .unwrap(),
                ),
            recipe: LoadedNamespaceRecipe::load(
                &NamespaceRecipeConfig {
                    name: "observer".into(),
                    profile: NamespaceRecipeProfile::Observer,
                    source: Some("recipe".into()),
                    request: vec![],
                    publish: vec![],
                    developer_launch: true,
                    capture_outputs: vec![],
                    services: vec![],
                },
                &self.root,
            )
            .unwrap()
            .into(),
            namespace: NamespaceId::from_raw(2),
            principal: 3,
            approved: BTreeMap::from([(
                "inspection".into(),
                ApprovedEndpoint {
                    service: ServiceReference {
                        identity: 11,
                        generation: 1,
                        protocol: EndpointProtocol::NineP2000L,
                        interface: "inspection".into(),
                        version: 1,
                    },
                    audience: 4,
                    availability: ServiceAvailability::Available,
                },
            )]),
            x11: vec![],
        }
    }
    fn start(&mut self) -> PendingNamespaceClient {
        self.service
            .start(
                self.request(),
                &mut self.auth.coordinator,
                self.wake.notifier(),
                Instant::now(),
            )
            .unwrap()
    }
    pub(super) fn reclaimed(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.service.occupied() != 0 {
            assert!(
                Instant::now() < deadline,
                "retirement must reclaim the launch slot"
            );
            self.auth.tick();
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn abandoned_preparation_retires_registration_and_slot() {
    let mut f = Fixture::new();
    let pending = f.start();
    let registration = pending.registration.as_ref().unwrap().registration();
    drop(pending);
    f.reclaimed();
    f.auth.tick();
    assert_ne!(f.auth.coordinator.phase(registration), Some(Phase::Active));
}

#[test]
fn observer_cannot_discard_its_required_protocol_channel() {
    let mut f = Fixture::new();
    let mut request = f.request();
    request.launch.program = "/usr/bin/bash".into();
    request.launch.args = vec![
        "--noprofile".into(),
        "--norc".into(),
        "-c".into(),
        "fd=$SOPHIA_LAUNCH_AUTH_FD; eval \"exec $fd>&-\"; sleep 30".into(),
    ];
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut running = loop {
        assert!(Instant::now() < deadline, "observer startup must settle");
        f.auth.tick();
        match pending.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now()) {
            Ok(Some(running)) => break Some(running),
            Ok(None) => {}
            Err(reason) => {
                assert_eq!(reason, "role launch authority was retired");
                break None;
            }
        }
    };
    if let Some(running) = running.as_mut() {
        loop {
            assert!(
                Instant::now() < deadline,
                "observer protocol loss must terminate its process"
            );
            f.auth.tick();
            let mut now = Instant::now();
            if !running.protocol_available() {
                now += EXIT_AFTER_DISCONNECT;
            }
            if let Err(reason) = running.poll(&f.auth.coordinator, now) {
                assert_eq!(reason, "application still running after its disconnect");
                break;
            }
        }
    }
    drop(running);
    f.reclaimed();
}

#[test]
fn protected_recipe_client_runs_and_retires_without_blocking_the_owner() {
    let mut f = Fixture::new();
    let mut pending = f.start();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut running = loop {
        assert!(Instant::now() < deadline, "recipe client startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break running;
        }
    };
    assert!(running.peer_id().is_some());
    assert!(
        running
            .poll(&f.auth.coordinator, Instant::now())
            .unwrap()
            .is_none()
    );
    let mut endpoints = running.take_endpoints();
    assert_eq!(endpoints.len(), 1);
    let server = sophia_9p::unix::Server::new(
        sophia_factotum::export::FactotumExport::new(sophia_factotum::proto::Settings {
            owner: "fixture".into(),
            pam_service: "fixture".into(),
        }),
        sophia_9p::Limits::default(),
    )
    .unwrap();
    let mut transport = endpoints[0]
        .factory
        .create(sophia_9p::ConnectionId(1), Instant::now(), server.wake())
        .unwrap();
    assert_eq!(f.service.occupied(), 1);
    let before = Instant::now();
    drop(running);
    assert_eq!(
        transport.poll(Instant::now()),
        Err(sophia_9p::Errno::ESTALE),
        "abandonment fences a quiet endpoint before the coordinator's next turn"
    );
    assert!(
        before.elapsed() < Duration::from_secs(1),
        "owner drop must not wait for child retirement"
    );
    f.reclaimed();
}

#[test]
fn a_busy_registry_delays_a_launch_and_does_not_refuse_it() {
    let mut f = Fixture::new();
    let (held, ready) = mpsc::sync_channel(1);
    let registry = f.service.registry.clone();
    let holder = std::thread::spawn(move || {
        let _registry = registry.lock().unwrap();
        held.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    });
    ready.recv().unwrap();
    let mut pending = f.start();
    holder.join().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let running = loop {
        assert!(Instant::now() < deadline, "delayed launch deadline");
        f.auth.tick();
        let step = pending.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now());
        if let Some(running) = step.unwrap() {
            break running;
        }
    };
    assert!(running.peer_id().is_some());
    drop(running);
    f.reclaimed();
}

#[test]
fn abandoned_spawn_retains_its_slot_until_the_worker_returns() {
    let mut f = Fixture::new();
    let mut pending = f.start();
    let registration = pending.registration.as_ref().unwrap().registration();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "recipe reaches spawn");
        f.auth.tick();
        assert!(
            pending
                .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
                .unwrap()
                .is_none()
        );
        if f.auth.coordinator.phase(registration) == Some(Phase::Spawning) {
            break;
        }
    }
    assert_eq!(f.service.occupied(), 1);
    let before = Instant::now();
    drop(pending);
    assert!(
        before.elapsed() < Duration::from_secs(1),
        "cancelling a spawn must not block Session"
    );
    f.reclaimed();
    f.auth.tick();
    assert_ne!(f.auth.coordinator.phase(registration), Some(Phase::Active));
}

#[test]
fn failed_executable_reclaims_its_publication_and_slot() {
    let mut f = Fixture::new();
    let mut request = f.request();
    request.launch = ProcessLaunchSpec::new("/definitely-absent-t318-executable")
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient]).unwrap(),
        );
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "failed launch returns custody");
        f.auth.tick();
        match pending.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now()) {
            Ok(None) => {}
            Ok(Some(_)) => panic!("missing executable cannot launch"),
            Err(_) => break,
        }
    }
    f.reclaimed();
    assert_eq!(f.service.registry.lock().unwrap().endpoint_grant_count(), 0);
}

#[test]
fn equal_namespace_numbers_from_another_registry_never_authorize_a_launch() {
    let mut f = Fixture::new();
    let other = NamespaceLaunchService::new(factotum::namespaces(), f.root.clone());
    let result = other.start(
        f.request(),
        &mut f.auth.coordinator,
        f.wake.notifier(),
        Instant::now(),
    );
    assert_eq!(
        result.err().unwrap(),
        "namespace launch and authentication owners differ"
    );
    assert_eq!(other.occupied(), 0);
}

#[test]
fn shared_recipe_uses_host_custody_and_the_same_endpoint_grant_owner() {
    let mut f = Fixture::with_profile(sophia_protocol::NamespaceProfile::ClassicShared);
    std::fs::write(
        f.root.join("shared"),
        "namespace-recipe 1\nmount portal roles/portal\n",
    )
    .unwrap();
    let mut request = f.request();
    request.launch = ProcessLaunchSpec::new("/usr/bin/sleep").arg("30");
    let mut policy = request.recipe.policy().clone();
    policy.profile = NamespaceRecipeProfile::SharedX;
    policy.source = Some("shared".into());
    policy.developer_launch = false;
    request.recipe = LoadedNamespaceRecipe::load(&policy, &f.root)
        .unwrap()
        .into();
    let mut endpoint = request.approved.remove("inspection").unwrap();
    endpoint.service.interface = "portal-client".into();
    request.approved.insert("portal".into(), endpoint);
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut running = loop {
        assert!(Instant::now() < deadline, "shared recipe startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break running;
        }
    };
    assert!(
        running
            .supervisor
            .as_ref()
            .unwrap()
            .protection_evidence()
            .is_none()
    );
    assert!(
        running
            .poll(&f.auth.coordinator, Instant::now())
            .unwrap()
            .is_none()
    );
    let endpoints = running.take_endpoints();
    assert_eq!(endpoints.len(), 1);
    assert_eq!(
        endpoints[0].listener.endpoint.endpoint.service.interface,
        "portal-client"
    );
    assert_eq!(f.service.registry.lock().unwrap().endpoint_grant_count(), 1);
    drop(running);
    f.reclaimed();
    assert_eq!(f.service.registry.lock().unwrap().endpoint_grant_count(), 0);
}

#[test]
fn a_confined_recipe_cannot_fall_back_to_the_host() {
    let mut f = Fixture::new();
    let mut request = f.request();
    request.launch.protection_domain = None;
    let result = f.service.start(
        request,
        &mut f.auth.coordinator,
        f.wake.notifier(),
        Instant::now(),
    );
    assert_eq!(result.err().unwrap(), "recipe requires containment");
    assert_eq!(f.service.occupied(), 0);
}
