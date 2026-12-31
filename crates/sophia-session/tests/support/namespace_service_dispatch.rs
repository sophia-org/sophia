//! A C program reads host facts through the real recipe launch, discovery and
//! login. The provider's side is driven directly: its own launch has separate tests.
#![cfg(test)]
use super::*;
use crate::launch_authentication::startup::SERVICE_READER_AUDIENCE;
use crate::live_session::c_sdk_fixture_process::{Scratch, compile};
use sophia_protocol::service_files::{ServiceId, ServiceState, ServiceUsage, SystemFacts};
use sophia_runtime::service_files::{HostServices, ServiceGrant};
use std::io::Read;

const PROVIDER: u64 = 900;

fn endpoint() -> ApprovedEndpoint {
    ApprovedEndpoint {
        service: ServiceReference {
            identity: 2,
            generation: 31,
            protocol: EndpointProtocol::NineP2000L,
            interface: "service-reader".into(),
            version: 1,
        },
        audience: SERVICE_READER_AUDIENCE,
        availability: ServiceAvailability::Available,
    }
}

/// A launch whose recipe names the endpoint `roles/anything`.
fn request(f: &Fixture, services: Vec<sophia_config::ServiceName>) -> ClientLaunchRequest {
    std::fs::write(
        f.root.join("recipe"),
        "namespace-recipe 1\nmount services roles/anything\n",
    )
    .unwrap();
    let mut request = f.request();
    let mut policy = request.recipe.policy().clone();
    policy.services = services;
    request.recipe = LoadedNamespaceRecipe::load(&policy, &f.root)
        .unwrap()
        .into();
    request.approved = BTreeMap::from([("services".into(), endpoint())]);
    request
}

struct Reader {
    f: Fixture,
    running: RunningNamespaceClient,
    output: std::fs::File,
    text: String,
    deadline: Instant,
}

impl Reader {
    fn turn(&mut self) {
        assert!(
            Instant::now() < self.deadline,
            "reader printed {:?}",
            self.text
        );
        self.f.auth.tick();
        let mut bytes = [0; 4096];
        match self.output.read(&mut bytes) {
            Ok(count) => self.text += std::str::from_utf8(&bytes[..count]).unwrap(),
            Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock),
        }
    }

    fn prints(&mut self, line: &str) {
        while self.text.lines().last() != Some(line) {
            self.turn();
        }
    }
}

#[test]
fn a_c_program_reads_what_its_recipe_grants_and_only_while_it_does() {
    let scratch = Scratch::new();
    let program = compile(
        &scratch.0,
        &["nine_p", "namespace", "launch_auth", "service_files"],
        "../../../../vendor/c-desktop-sdk/source/examples/system/main.c",
    );
    let mut f = Fixture::new();
    let mut request = request(&f, vec![sophia_config::ServiceName::System]);
    let reference = endpoint().service;
    // It reports on stderr, which these pipes leave out.
    request.launch = ProcessLaunchSpec::new("/usr/bin/sh")
        .arg("-c")
        .arg(r#"exec "$0" 2>&1"#)
        .arg(&program)
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_only(&program))
                .unwrap(),
        );
    let (output, stdout) = rustix::pipe::pipe().unwrap();
    rustix::io::ioctl_fionbio(&output, true).unwrap();
    let stdin = std::fs::File::open("/dev/null").unwrap();
    request.pipes = Some([stdin.into(), stdout]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let mut running = loop {
        assert!(Instant::now() < deadline, "reader startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break running;
        }
    };
    let service = HostServices::new(false);
    service
        .state()
        .system
        .provider_ready(PROVIDER, Instant::now())
        .unwrap();
    assert!(
        !service.state().system.demand().unwrap().active,
        "nobody reads yet"
    );
    running
        .serve_services(
            &reference,
            ServiceGrant {
                host: service.clone(),
                services: vec![ServiceId::System],
                actions: vec![],
            },
            f.wake.notifier(),
        )
        .unwrap();
    assert!(running.take_endpoints().is_empty());
    let mut reader = Reader {
        f,
        running,
        output: output.into(),
        text: String::new(),
        deadline,
    };

    reader.prints("waiting");
    let demand = service.state().system.demand().unwrap();
    assert!(demand.active, "a reader is demand");
    let facts = ServiceState::Available(SystemFacts {
        cpu_busy_permille: Some(255),
        logical_cpus: Some(8),
        memory: Some(ServiceUsage {
            total_bytes: 4096,
            used_bytes: 1024,
        }),
        swap: None,
    });
    service
        .state()
        .system
        .submit(PROVIDER, demand.generation, facts, Instant::now())
        .unwrap();
    // Swap was not measured, so it is not there.
    reader.prints("available cpu=25.5% cpus=8 memory=1024/4096");
    service.state().system.provider_ended(PROVIDER);
    reader.prints("waiting");

    service
        .state()
        .system
        .provider_ready(PROVIDER + 1, Instant::now())
        .unwrap();
    assert!(service.state().system.demand().unwrap().active);
    reader.running.names.as_mut().unwrap().revoke_grants();
    loop {
        reader.turn();
        let supervisor = reader.running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(!status.success(), "the connection ended");
            break;
        }
    }
    while service.state().system.demand().unwrap().active {
        reader.turn();
    }
    let Reader { mut f, running, .. } = reader;
    drop(running);
    f.reclaimed();
}

#[test]
fn a_recipe_without_the_grant_cannot_be_given_the_endpoint() {
    let mut f = Fixture::new();
    let request = request(&f, vec![]);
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
    let error = loop {
        assert!(Instant::now() < deadline, "refusal deadline");
        f.auth.tick();
        match pending.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now()) {
            Ok(None) => {}
            Ok(Some(_)) => panic!("started without a grant"),
            Err(error) => break error,
        }
    };
    assert!(error.contains("outside the selected recipe"), "{error}");
    drop(pending);
    f.reclaimed();
}
