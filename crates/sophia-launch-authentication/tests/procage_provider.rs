//! A Darwin provider cannot fall back to an ordinary or partially bound spawn.
#![cfg(all(target_os = "macos", feature = "procage-headless"))]

use sophia_runtime::{
    LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProcessSupervisorError as Error,
    ProtectionDomainRole, ProtectionDomainSpec, ProtectionPath, SERVICE_FD_ENV,
    SupervisedProcessKind, SupervisorCommand,
};
use std::{io::Read, time::Duration};

const PROVIDER: SupervisedProcessKind = SupervisedProcessKind::ServiceProvider;

fn program() -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(std::env::current_exe().unwrap().canonicalize().unwrap()).process_group()
}

#[test]
fn both_private_streams_are_mandatory() {
    let mut supervisor = ProcessSupervisor::new(PROVIDER, program());
    assert!(matches!(
        supervisor.apply(SupervisorCommand::StartProcess {
            process: PROVIDER,
            delay: Duration::ZERO
        }),
        Err(Error::LaunchChannelRequired)
    ));
    let mut supervisor = ProcessSupervisor::new(
        PROVIDER,
        program().protection_domain(ProtectionDomainSpec::procage_provider()),
    );
    let (_, channel) = LaunchChannel::reserve(1).unwrap();
    assert!(matches!(
        supervisor.start_with_launch_channel(channel),
        Err(Error::LaunchChannelRequired)
    ));
    assert_eq!(supervisor.spawned_process_id(), None);
}

#[test]
fn unrepresented_grants_consume_the_handoff_without_starting_a_child() {
    let domain = ProtectionDomainSpec::procage_provider();
    let spec = program().protection_domain(domain.clone());
    let extra = domain.path(ProtectionPath::read_only("/tmp")).unwrap();
    let other = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ServiceProvider]).unwrap();
    for invalid in [
        spec.clone().arg("extra"),
        spec.env(SERVICE_FD_ENV, "42"),
        program().protection_domain(extra),
        program().protection_domain(other),
    ] {
        let mut supervisor = ProcessSupervisor::new(PROVIDER, invalid);
        let (mut owner, channel) = LaunchChannel::reserve(1).unwrap();
        assert!(matches!(
            supervisor.start_with_private_role(channel),
            Err(Error::ProtectionDomainFailed { .. })
        ));
        assert_eq!(supervisor.spawned_process_id(), None);
        owner.set_nonblocking(true).unwrap();
        assert_eq!(owner.read(&mut [0]).unwrap(), 0);
        let (_, stale) = LaunchChannel::reserve(1).unwrap();
        assert!(matches!(
            supervisor.start_with_private_role(stale),
            Err(Error::StaleLaunchGeneration)
        ));
    }
}

#[path = "support/empty_root.rs"]
mod empty_root;
#[path = "support/agent.rs"]
mod shared;
use sophia_9p::Limits;
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService,
    headless::{Error as OwnerError, HeadlessSession},
};
use std::time::Instant;

#[test]
fn failed_spawn_and_expired_registration_release_the_slot() {
    let service = LaunchService::default();
    let mut coordinator = LaunchCoordinator::new(service.clone(), shared::namespaces());
    let mut agent = shared::Agent::new();
    assert!(service.publish(Some(agent.ingress.clone())));
    agent.until(&mut coordinator, LaunchCoordinator::ready);
    let mut session = HeadlessSession::new(coordinator);
    let policy = LaunchPolicy {
        principal: 1,
        namespace: 1,
        audience: 2,
        role: ProtectionDomainRole::ServiceProvider,
    };
    for timeout in [false, true] {
        let start = Instant::now();
        session
            .start(
                std::env::current_exe().unwrap().join("missing"),
                policy,
                empty_root::Root::default(),
                Limits::default(),
                start,
            )
            .unwrap();
        let mut error = None;
        while !session.ready() {
            assert!(start.elapsed() < Duration::from_secs(5));
            let now = Instant::now()
                + if timeout {
                    Duration::from_secs(11)
                } else {
                    Duration::ZERO
                };
            if !timeout || error.is_some() {
                agent.owner.poll(now).unwrap();
            }
            if let Err(e) = session.poll(now) {
                assert!(error.is_none());
                error = Some(e);
                assert!(session.admitted(now).unwrap().is_none());
            }
            std::thread::yield_now();
        }
        assert!(
            matches!(
                (&error, timeout),
                (Some(OwnerError::TimedOut), true)
                    | (
                        Some(OwnerError::Process(Error::ProtectionDomainFailed { .. })),
                        false
                    )
            ),
            "{error:?}"
        );
    }
}
