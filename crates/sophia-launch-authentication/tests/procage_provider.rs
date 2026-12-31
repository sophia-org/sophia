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
    let other =
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::ServiceProvider]).unwrap();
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

#[path = "support/agent.rs"]
mod shared;
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService,
    headless::{Error as OwnerError, HeadlessSession},
};
use sophia_runtime::service_files::HostServices;
use std::time::Instant;

fn owner(role: ProtectionDomainRole) -> Result<(shared::Agent, HeadlessSession), OwnerError> {
    let service = LaunchService::default();
    let mut coordinator = LaunchCoordinator::new(service.clone(), shared::namespaces());
    let mut agent = shared::Agent::new();
    assert!(service.publish(Some(agent.ingress.clone())));
    agent.until(&mut coordinator, LaunchCoordinator::ready);
    let policy = LaunchPolicy {
        principal: 11,
        namespace: 1,
        audience: 11,
        role,
    };
    let session = HeadlessSession::new(
        coordinator,
        HostServices::new(false),
        std::env::current_exe().unwrap().join("missing"),
        policy,
        Instant::now(),
    )?;
    Ok((agent, session))
}

#[test]
fn only_providers_can_use_the_slot() {
    assert!(matches!(
        owner(ProtectionDomainRole::MetadataShell),
        Err(OwnerError::Registration(
            sophia_launch_authentication::Error::Invalid
        ))
    ));
}

fn drain(agent: &mut shared::Agent, session: &mut HeadlessSession, now: Instant) {
    let start = Instant::now();
    while !session.stopped() && session.retry_at().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5));
        agent.owner.poll(now).unwrap();
        session.poll(now).unwrap();
        std::thread::yield_now();
    }
}

#[test]
fn failed_launch_is_counted_once_and_stops_after_three_retries() {
    let (mut agent, mut session) = owner(ProtectionDomainRole::ServiceProvider).unwrap();
    let mut now = Instant::now();
    for delay in [Some(1), Some(5), Some(30), None] {
        session.poll(now).unwrap();
        let start = Instant::now();
        assert!(session.registration().is_some());
        loop {
            assert!(start.elapsed() < Duration::from_secs(5));
            agent.owner.poll(now).unwrap();
            if let Err(error) = session.poll(now) {
                assert!(
                    matches!(
                        error,
                        OwnerError::Process(Error::ProtectionDomainFailed { .. })
                    ),
                    "{error:?}"
                );
                break;
            }
            std::thread::yield_now();
        }
        assert!(session.registration().is_none());
        assert!(session.admitted(now).unwrap().is_none());
        assert!(session.retry_at().is_none());
        drain(&mut agent, &mut session, now);
        assert_eq!(
            session.retry_at(),
            delay.map(|secs| now + Duration::from_secs(secs))
        );
        if let Some(at) = session.retry_at() {
            session.poll(at - Duration::from_nanos(1)).unwrap();
            assert!(session.registration().is_none());
            now = at;
        }
    }
    session.poll(now + Duration::from_secs(3600)).unwrap();
    assert!(session.stopped());
}

#[test]
fn logout_cancels_pending_registration_and_retry() {
    for timeout in [false, true] {
        let (mut agent, mut session) = owner(ProtectionDomainRole::ServiceProvider).unwrap();
        let mut now = Instant::now();
        session.poll(now).unwrap();
        assert!(session.registration().is_some());
        if timeout {
            now += Duration::from_secs(10);
            assert!(matches!(session.poll(now), Err(OwnerError::TimedOut)));
            drain(&mut agent, &mut session, now);
            assert!(session.retry_at().is_some());
        }
        session.stop().unwrap();
        drain(&mut agent, &mut session, now);
        assert!(session.stopped());
    }
}
