#![cfg(all(test, target_os = "linux", feature = "experimental-linux-wm"))]
//! A launch accepts one handoff beside its authentication channel.
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use sophia_runtime::{
    HostNetwork, ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec,
    SupervisedProcessKind, WmStreamHandoff,
};

#[test]
fn a_host_network_socket_beside_a_wm_stream_is_refused_before_the_handoff() {
    refused(
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::ServiceProvider]).unwrap(),
        |startup| {
            startup.host_network = Some(HostNetwork::open().unwrap());
            startup.wm_stream = Some(WmStreamHandoff::pair().unwrap().1);
        },
        "the host network socket cannot accompany another handoff",
    );
}

#[cfg(feature = "experimental-linux-services")]
#[test]
fn a_native_provider_cannot_take_a_second_stream_or_a_host_socket() {
    use sophia_protocol::service_files::ServiceId;
    let domain = ProtectionDomainSpec::linux_provider(ServiceId::Network).unwrap();
    let expected = "native provider cannot accompany another handoff";
    refused(
        domain.clone(),
        |startup| {
            startup.host_network = Some(HostNetwork::open().unwrap());
        },
        expected,
    );
    refused(
        domain,
        |startup| {
            startup.wm_stream = Some(WmStreamHandoff::pair().unwrap().1);
        },
        expected,
    );
}

fn refused(domain: ProtectionDomainSpec, attach: impl FnOnce(&mut Startup), expected: &str) {
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let process = SupervisedProcessKind::ServiceProvider;
    let role = ProtectionDomainRole::ServiceProvider;
    let spec = ProcessLaunchSpec::new("/usr/bin/true").protection_domain(domain);
    let mut startup = Startup::new(
        ProcessSupervisor::new(process, spec),
        SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        },
        auth.coordinator.endpoint(),
        Recipe {
            policy: LaunchPolicy {
                principal: SERVICE_PROVIDER_AUDIENCE,
                namespace: 2,
                audience: SERVICE_PROVIDER_AUDIENCE,
                role,
            },
            uname: b"service".to_vec(),
            aname: b"provider".to_vec(),
        },
        Instant::now(),
    )
    .unwrap();
    attach(&mut startup);
    let deadline = Instant::now() + Duration::from_secs(10);
    let error = loop {
        assert!(Instant::now() < deadline);
        auth.tick();
        match startup.advance(&mut auth.coordinator, wake.notifier(), Instant::now()) {
            Ok(None) => {}
            Ok(Some(_)) => panic!("mixed launch started"),
            Err(error) => break error,
        }
    };
    assert_eq!(error, expected);
    let registration = startup.registration.unwrap();
    assert_eq!(
        auth.coordinator.phase(registration),
        Some(Phase::Ready),
        "the channel was not used"
    );
    assert!(startup.spawning.is_none());
    startup.cancel(&mut auth.coordinator, Instant::now(), "refused".into());
}
