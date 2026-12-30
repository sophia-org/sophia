//! Protected launcher negotiation, restart and refusal without an image channel.
#[path = "launch.rs"]
mod launch;
#[path = "surface.rs"]
mod surface;
use launch::{Launch, Owner};
use sophia_protocol::{ClientAuthenticationMethod, ContentGrant, ContentLimits};
use sophia_runtime::{
    ContentEpochRegistry, ContentStoreProfile, ProcessLaunchSpec, ProcessSupervisor,
    ProtectionBackendKind, ProtectionDomainRole, ProtectionDomainSpec, ShellComponentTransport,
    ShellTransportError, SupervisedProcessKind,
};
use std::path::PathBuf;

fn spec(program: PathBuf) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(ProtectionDomainSpec::procage_shell_probe())
}

pub fn run() {
    #[cfg(sophia_puredarwin)]
    let clients = [PathBuf::from("/channel-probe"), PathBuf::from("/probe.sb")];
    #[cfg(not(sophia_puredarwin))]
    let clients =
        [1, 2].map(|i| PathBuf::from(std::env::args_os().nth(i).expect("absolute client path")));
    let [launcher, owned_ring] = clients;
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::Shell, spec(launcher));
    let mut owner = Owner::new();
    let mut epochs = ContentEpochRegistry::new(64 * 1024 * 1024).unwrap();
    let mut shell = ShellComponentTransport::bind_for_supervised_uid(
        format!("/tmp/sophia-shell-{}", std::process::id()),
        rustix::process::geteuid().as_raw(),
    )
    .unwrap();
    let role = ProtectionDomainRole::MetadataShell;
    let mut previous = None;
    let mut retired = None;
    for principal in [1, 2, 3] {
        let requires_ring = principal == 3;
        if requires_ring {
            supervisor
                .replace_launch_spec(spec(owned_ring.clone()))
                .unwrap();
        }
        let limits = ContentLimits::prototype(ContentGrant {
            connection_epoch: principal,
            content_grant_epoch: principal,
        });
        shell
            .reserve_content_with_profile(
                &mut epochs,
                limits.clone(),
                ContentStoreProfile::NativeLauncher,
            )
            .unwrap();
        let Launch {
            registration,
            reservation,
            stream,
            worker,
            custody,
        } = owner.start(&mut supervisor, principal, role, previous.as_ref());
        let proof = supervisor.protection_evidence().unwrap().clone();
        assert_eq!(proof.backend, ProtectionBackendKind::ProcageShellProbe);
        assert_eq!(proof.peer_pid, proof.supervisor_pid);
        assert_eq!(proof.roles, [role].into());
        assert!(
            !supervisor
                .has_live_launch(&reservation, ProtectionDomainRole::SpatialPolicy)
                .unwrap()
        );
        let endpoint = owner.coordinator.endpoint();
        let bind = || {
            endpoint
                .bind(worker.clone(), b"shell".to_vec(), b"launcher".to_vec())
                .unwrap()
        };
        shell
            .authorize_authenticated_peer(&proof, Box::new(bind()))
            .unwrap();
        shell
            .begin_private_launcher_probe(&epochs, principal, stream)
            .unwrap();
        let generation = registration.launch_generation();
        let result = owner.until("launcher negotiation", |_| {
            shell.poll_negotiation(&mut epochs, 65536).transpose()
        });
        if requires_ring {
            assert!(
                matches!(result, Err(ShellTransportError::MissingCapability)),
                "{result:?}"
            );
            assert!(shell.content_limits().is_none());
            println!("SHELL refused {generation} owned-ring");
        } else {
            let welcome = result.unwrap();
            assert_eq!(welcome.selected_revision, 7);
            assert_eq!(welcome.capabilities, 0x9a0);
            assert_eq!(welcome.connection_epoch, principal);
            assert_eq!(shell.content_limits(), Some(&limits));
            let context = owner.until("launcher limits acknowledgement", |_| {
                assert!(
                    worker.live().unwrap(),
                    "launcher exited before acknowledgement"
                );
                shell.poll_io(&mut epochs).unwrap();
                shell.private_launcher_receipt().unwrap()
            });
            assert_eq!(context.namespace.id.raw(), 1);
            assert_eq!(
                context.auth_provenance.method,
                ClientAuthenticationMethod::FactotumLaunch {
                    principal,
                    launch_generation: generation,
                }
            );
            if let Some(mut old) = retired.take() {
                shell.check_retired_launcher(&mut old);
            }
            retired = Some(bind());
            println!("SHELL acknowledged {generation} r7 limits");
            surface::check(&mut owner, &mut shell, &mut epochs, limits.grant);
        }
        supervisor.request_termination().unwrap();
        assert!(!custody.is_live().unwrap() && !worker.live().unwrap());
        assert!(shell.private_launcher_receipt().is_err());
        shell.disconnect(&mut epochs).unwrap();
        assert_eq!(epochs.reserved_bytes(), 0);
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
