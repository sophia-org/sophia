//! One component launch that signs in to its shell endpoint and to its service
//! reader endpoint. The component is this test binary, in its real sandbox.
use super::*;
use crate::live_session::tests::service_peer;
use sophia_protocol::service_files::ServiceId;
use sophia_runtime::service_files::HostServices;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;

const READER_PROGRESS: &str = "SOPHIA_TEST_READER_PROGRESS";

#[test]
fn one_launch_signs_in_twice_and_losing_the_reader_leaves_the_bar() {
    let mut auth = factotum::Fixture::new();
    let (mut owner, directory) = owner(&auth.coordinator);
    let service = HostServices::new(false);
    let readers = directory.with_extension("services");
    owner
        .grant_services(
            0,
            ServiceGrant {
                host: service.clone(),
                services: vec![ServiceId::System],
                actions: vec![],
            },
            &readers,
            auth.coordinator.endpoint(),
        )
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let program = std::env::current_exe().unwrap();
    let progress = directory.with_extension("reader-progress");
    std::fs::File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&progress)
        .unwrap();
    let child = concat!(module_path!(), "::component_child");
    let key = owner
        .start(
            0,
            |_, socket| {
                Ok(ProcessLaunchSpec::new(&program)
                    .arg("--ignored")
                    .arg("--exact")
                    .arg(child.split_once("::").unwrap().1)
                    .arg("--nocapture")
                    .env(SOPHIA_SERVICE_9P_SOCKET_ENV, "/supplied/by/the/profile")
                    .env(READER_PROGRESS, &progress)
                    .protection_domain(
                        ProtectionDomainSpec::linux_namespace([
                            ProtectionDomainRole::MetadataShell,
                        ])
                        .unwrap()
                        .path(ProtectionPath::read_only(socket.parent().unwrap()))
                        .unwrap()
                        .path(ProtectionPath::read_only(&program))
                        .unwrap()
                        .path(ProtectionPath::read_write(&progress))
                        .unwrap(),
                    ))
            },
            ShellContentAdmissionPolicy::Denied,
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    // The server counts a reader before its submit reply and final clunks
    // reach the child. Wait for the child's second negotiation before revoke.
    for (expected, settled) in [(1, false), (0, false), (1, true)] {
        while service.state().system.readers() != expected
            || (settled && std::fs::read(&progress).unwrap() != b"ready")
        {
            assert!(Instant::now() < deadline, "readers {expected}");
            auth.tick();
            let visit = owner.visit_authenticated(
                65536,
                &mut auth.coordinator,
                wake.notifier(),
                Instant::now(),
            );
            assert!(
                visit.processes.iter().all(Option::is_none),
                "{:?}",
                visit.processes
            );
        }
        if expected == 0 {
            std::fs::write(&progress, b"reconnect").unwrap();
        }
    }
    assert_eq!(
        owner.phase(key).unwrap(),
        ComponentConnectionPhase::Negotiating
    );
    assert!(owner.authenticated_child(0).is_some());

    // Retiring the launch ends both connections at once.
    owner.request_stop(key).unwrap();
    assert_eq!(service.state().system.readers(), 0);
    assert_eq!(owner.phase(key).unwrap(), ComponentConnectionPhase::Revoked);
    while owner.process_retained(key) {
        assert!(Instant::now() < deadline, "reaped");
        auth.tick();
        owner.visit_authenticated(
            65536,
            &mut auth.coordinator,
            wake.notifier(),
            Instant::now(),
        );
    }
    std::fs::remove_file(progress).unwrap();
}

impl ShellComponentProcesses {
    fn authenticated_child(&self, slot: usize) -> Option<u32> {
        self.slots[slot].process.as_ref()?.child_id()
    }
}

#[test]
fn a_component_without_services_is_shown_no_service_endpoint() {
    let mut auth = factotum::Fixture::new();
    let (mut owner, _) = owner(&auth.coordinator);
    let wake = sophia_wake::Wake::new().unwrap();
    let key = start(&mut owner);
    let deadline = Instant::now() + Duration::from_secs(10);
    while owner.slots[0].process.is_none() {
        assert!(Instant::now() < deadline);
        auth.tick();
        owner.visit_authenticated(
            65536,
            &mut auth.coordinator,
            wake.notifier(),
            Instant::now(),
        );
    }
    let spec = owner.slots[0].process.as_ref().unwrap().launch_spec();
    assert!(
        spec.environment
            .iter()
            .all(|(name, _)| name != SOPHIA_SERVICE_9P_SOCKET_ENV)
    );
    owner.request_stop(key).unwrap();
}

fn connect(variable: &str) -> UnixStream {
    UnixStream::connect(std::env::var_os(variable).unwrap()).unwrap()
}

fn sign_in(mut login: sophia_launch_client::Client) -> sophia_launch_client::Authenticated {
    while !login.ready() {
        login.poll().unwrap();
        login.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    login.into_authenticated().unwrap()
}

#[test]
#[ignore = "run by its parent test inside a shell sandbox"]
fn component_child() {
    use service_peer::{Peer, open, read};
    use sophia_launch_client::Client;
    let reader = |relay| {
        let role = connect(SOPHIA_SERVICE_9P_SOCKET_ENV);
        sign_in(Client::over_relay(role, relay, b"service", b"reader").unwrap())
    };
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let shell = connect("SOPHIA_SHELL_9P_SOCKET");
    let mut bar = sign_in(Client::over(shell, relay, b"shell", b"bar").unwrap());

    let first = reader(bar.relay);
    drop(Peer::negotiate(first.role, first.root));
    let api = open(&mut bar.role, bar.root, b"api", 0);
    assert!(!read(&mut bar.role, api, 0).is_empty());
    let progress = std::env::var_os(READER_PROGRESS).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read(&progress).unwrap() != b"reconnect" {
        assert!(
            Instant::now() < deadline,
            "parent did not see the reader leave"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let second = reader(first.relay);
    let _reader = Peer::negotiate(second.role, second.root);
    std::fs::write(&progress, b"ready").unwrap();
    std::thread::sleep(Duration::from_secs(20));
}
