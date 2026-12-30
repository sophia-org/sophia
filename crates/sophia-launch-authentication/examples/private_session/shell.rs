//! Stop after the first authenticated walk. No shell files or images are supplied.
#[path = "../../tests/support/empty_root.rs"]
mod empty_root;
#[path = "launch.rs"]
mod launch;

use empty_root::Root;
use launch::{Launch, Owner};
use sophia_9p::{Errno, Limits, unix::Server};
use sophia_protocol::ClientAuthenticationMethod;
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionBackendKind, ProtectionDomainRole,
    ProtectionDomainSpec, SupervisedProcessKind,
    authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory},
};
use std::time::{Duration, Instant};

pub fn run() {
    #[cfg(sophia_puredarwin)]
    let program = "/channel-probe";
    #[cfg(not(sophia_puredarwin))]
    let program = std::env::args_os().nth(1).expect("absolute client path");
    let spec = ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(ProtectionDomainSpec::procage_shell_probe());
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::Shell, spec);
    let mut owner = Owner::new();
    let role = ProtectionDomainRole::MetadataShell;
    let mut previous = None;
    let mut retired: Option<Box<dyn FileAuthenticationFactory>> = None;
    for principal in [1, 2] {
        let Launch {
            registration,
            reservation,
            stream,
            worker,
            custody,
        } = owner.start(&mut supervisor, principal, role, previous.as_ref());
        let proof = supervisor.protection_evidence().unwrap();
        assert_eq!(proof.backend, ProtectionBackendKind::ProcageShellProbe);
        assert_eq!(proof.peer_pid, proof.supervisor_pid);
        assert_eq!(proof.roles, [role].into());
        assert!(
            !supervisor
                .has_live_launch(&reservation, ProtectionDomainRole::SpatialPolicy)
                .unwrap()
        );
        let mut factory = owner
            .coordinator
            .endpoint()
            .bind(worker.clone(), b"shell".to_vec(), b"launcher".to_vec())
            .unwrap();
        let mut server = Server::new(
            AuthenticatedFiles::pending(Root::default()),
            Limits::default(),
        )
        .unwrap();
        let id = server.adopt(stream).unwrap_or_else(|_| panic!("adopt"));
        if let Some(mut old) = retired.take() {
            assert!(matches!(
                old.create(id, Instant::now(), server.wake()),
                Err(Errno::ESTALE)
            ));
        }
        let login = factory.create(id, Instant::now(), server.wake()).unwrap();
        server.export_mut().install(login).unwrap();
        owner.until("authenticated shell walk", |_| {
            assert!(worker.live().unwrap(), "shell exited before bootstrap");
            server.export_mut().poll(Instant::now()).unwrap();
            assert!(server.turn(Some(Duration::ZERO)).unwrap());
            server.export().files().api_requested.then_some(())
        });
        let context = server.export().admission_context().unwrap();
        let generation = registration.launch_generation();
        assert_eq!(context.namespace.id.raw(), 1);
        assert_eq!(
            context.auth_provenance.method,
            ClientAuthenticationMethod::FactotumLaunch {
                principal,
                launch_generation: generation,
            }
        );
        server
            .export_mut()
            .check_side_channel(id, Instant::now())
            .unwrap();
        println!("SHELL admitted {generation} api");
        supervisor.request_termination().unwrap();
        assert!(!custody.is_live().unwrap() && !worker.live().unwrap());
        assert!(
            server
                .export_mut()
                .check_side_channel(id, Instant::now())
                .is_err()
        );
        let retiring = server.export_mut().retire(Instant::now()).unwrap();
        assert!(factory.retire(retiring).is_ok());
        retired = Some(Box::new(factory));
        owner.until("reap", |_| {
            supervisor.poll_termination().unwrap().then_some(())
        });
        owner.until("retirement", |c| {
            c.phase(registration).is_none().then_some(())
        });
        assert!(owner.coordinator.ready());
        println!("SHELL retired {generation}");
        previous = Some(reservation);
    }
}
