//! Compare the same providers with both launchers. Run with a fresh, empty
//! XDG_RUNTIME_DIR and SOPHIA_TEST_PROVIDERS pointing at the four images.
use super::*;
use sophia_protocol::service_files::ServiceState::{Available, Unsupported, Waiting};
use sophia_runtime::ProtectionBackendKind;

fn compare(name: ServiceName, verify: fn(Fixture)) {
    for launcher in [
        Launcher::Native,
        Launcher::Bubblewrap(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH.into()),
    ] {
        eprintln!("{} {launcher:?}", name.as_str());
        verify(fixture(name, &launcher));
    }
}

fn fixture(name: ServiceName, launcher: &Launcher) -> Fixture {
    let path = std::path::PathBuf::from(std::env::var_os("SOPHIA_TEST_PROVIDERS").unwrap())
        .join(format!("sophia-{}", name.as_str()));
    assert!(path.is_absolute() && path.is_file());
    let setup = Fixture::with_launcher(name.as_str(), path.to_str().unwrap(), name, launcher);
    let named = matches!(launcher, Launcher::Bubblewrap(_));
    assert_eq!(setup.provider.transport.named(), named);
    assert_eq!(setup.provider.spec.environment.is_empty(), !named);
    setup
}

fn live(f: &Fixture) -> u64 {
    let State::Running {
        child,
        registration,
        negotiated: true,
    } = &f.provider.state
    else {
        panic!("expected a negotiated provider");
    };
    let proof = child.supervisor.protection_evidence().unwrap();
    if f.provider.transport.named() {
        assert_eq!(proof.backend, ProtectionBackendKind::Bubblewrap);
    } else {
        assert_eq!(
            proof.backend,
            ProtectionBackendKind::LinuxProvider(service_id(f.provider.name))
        );
        assert_eq!(proof.peer_pid, proof.supervisor_pid);
    }
    registration.launch_generation()
}

#[test]
#[ignore = "requires the comparison host and SOPHIA_TEST_PROVIDERS"]
fn system_locks_restarts_and_withdraws_before_logout() {
    compare(ServiceName::System, check_system);
}

fn check_system(mut f: Fixture) {
    let host = f.provider.service.clone();
    f.until("no demand", |p| {
        p.service.state().system.demand().is_some_and(|d| !d.active)
    });
    let first = live(&f);
    assert!(!available(&f.provider));
    host.state().system.set_readers(1, f.now());
    f.until("system readings", available);
    let Available(facts) = host.state().system.current().1 else {
        unreachable!()
    };
    assert!(facts.logical_cpus.is_some() && facts.memory.is_some());
    host.state().set_locked(true, f.now());
    assert!(!available(&f.provider));
    assert!(!host.state().system.demand().unwrap().active);
    f.turn();
    host.state().set_locked(false, f.now());
    f.until("fresh system readings", available);
    assert_eq!(live(&f), first);

    let State::Running { child, .. } = &mut f.provider.state else {
        unreachable!()
    };
    child.supervisor.request_termination().unwrap();
    assert!(f.delay() <= Duration::from_secs(1));
    assert!(!available(&f.provider));
    assert!(host.state().system.demand().is_none());
    f.until("replacement", available);
    assert_ne!(live(&f), first);
    f.provider.transport.withdraw_for_shutdown(f.now());
    assert!(!available(&f.provider));
    let mut open = false;
    f.provider.transport.visit_poll_fds(|_| open = true);
    assert!(open);
}

#[test]
#[ignore = "requires the comparison host and SOPHIA_TEST_PROVIDERS"]
fn a_wider_environment_prevents_an_otherwise_working_provider_from_starting() {
    // Establish that this exact image can sign in before testing refusal.
    let system = || fixture(ServiceName::System, &Launcher::Native);
    let mut control = system();
    control.until("system sign-in", |p| {
        p.service.state().system.demand().is_some()
    });
    live(&control);
    drop(control);

    let mut wider = system();
    wider.provider.spec = wider.provider.spec.clone().env("EXTRA", "refuse");
    check_retry_schedule(wider);
}

#[test]
#[ignore = "requires the comparison host and SOPHIA_TEST_PROVIDERS"]
fn network_answers_with_the_host_route_socket() {
    compare(ServiceName::Network, check_network);
}

fn check_network(mut f: Fixture) {
    let host = f.provider.service.clone();
    host.state().network.set_readers(1, f.now());
    f.until("network readings", |p| {
        matches!(p.service.state().network.current().1, Available(_))
    });
    live(&f);
    host.state().network.set_readers(0, f.now());
    assert_eq!(host.state().network.current().1, Waiting);
}

#[test]
#[ignore = "requires the comparison host and SOPHIA_TEST_PROVIDERS"]
fn battery_distinguishes_an_empty_directory_from_no_access() {
    compare(ServiceName::Battery, check_battery);
}

fn check_battery(mut f: Fixture) {
    let host = f.provider.service.clone();
    host.state().battery.set_readers(1, f.now());
    f.until("battery report", |p| {
        p.service.state().battery.current().0 > 1
    });
    live(&f);
    let report = host.state().battery.current().1;
    if std::fs::read_dir(battery::SUPPLIES).is_ok_and(|mut entries| entries.next().is_none()) {
        assert_eq!(report, Unsupported);
    } else {
        assert!(matches!(report, Unsupported | Available(_)));
    }
}

#[test]
fn each_reader_negotiates_with_its_own_attachment_epoch() {
    let host = HostServices::new(false);
    let first = reader(&host, vec![ServiceId::System]);
    let second = reader(&host, vec![ServiceId::System]);
    assert_eq!(host.state().system.readers(), 2);
    drop(first);
    assert_eq!(host.state().system.readers(), 1);
    drop(second);
    assert_eq!(host.state().system.readers(), 0);
}

/// Other endpoints can already have allocated identities on the shared host.
pub(super) fn reader(
    host: &HostServices,
    services: Vec<ServiceId>,
) -> sophia_runtime::service_files::ServiceFileExport {
    use sophia_9p::{
        OpenFlags,
        connection::ConnectionId,
        export::{AttachContext, Export},
    };
    use sophia_protocol::service_files::{
        ServiceFileCandidate, ServiceFileSubmit, encode_service_file_candidate,
    };
    use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};
    use sophia_runtime::service_files::{ServiceFileExport, ServiceFileNode as Node};
    let access = ServiceAccess::Reader {
        services,
        actions: vec![],
    };
    let mut reader =
        ServiceFileExport::new(&access, ServiceFileLimits::default(), host.clone()).unwrap();
    let attachment = reader
        .prepare_authenticated_root(&AttachContext {
            connection: ConnectionId(1),
            peer: None,
            uname: b"service",
            aname: b"",
            n_uname: 0,
        })
        .unwrap()
        .publish();
    let epoch = attachment.epoch.0;
    let bytes = encode_service_file_candidate(
        epoch,
        1,
        ServiceFileCandidate::Negotiate {
            minimum_revision: 4,
            maximum_revision: 4,
        },
    )
    .unwrap();
    let mut transaction = reader.open(&Node::Transaction, OpenFlags(2)).unwrap();
    reader
        .write(&Node::Transaction, &mut transaction, 0, &bytes)
        .unwrap();
    let submit = ServiceFileSubmit {
        connection_epoch: epoch,
        submission_id: 1,
        candidate_bytes: bytes.len() as u32,
    }
    .encode()
    .unwrap();
    let mut control = reader.open(&Node::Submit, OpenFlags(1)).unwrap();
    reader
        .write(&Node::Submit, &mut control, 0, &submit)
        .unwrap();
    reader.release(Node::Submit, Some(control));
    reader.release(Node::Transaction, Some(transaction));
    assert!(reader.negotiated());
    reader
}

#[test]
#[ignore = "requires SOPHIA_TEST_PROVIDERS and an empty private XDG_RUNTIME_DIR"]
fn volume_reaches_a_disposable_sound_socket_and_reports_waiting() {
    compare(ServiceName::Volume, check_volume);
}

fn check_volume(mut f: Fixture) {
    use std::os::unix::{fs::DirBuilderExt, net::UnixListener};
    let directory = volume::directory().unwrap();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .unwrap();
    let path = directory.join("native");
    let server = UnixListener::bind(&path).unwrap();
    server.set_nonblocking(true).unwrap();

    let host = f.provider.service.clone();
    let _reader = reader(&host, vec![ServiceId::Volume]);
    assert_eq!(host.state().volume().readers(), 1);
    f.until("volume report", |p| {
        p.service.state().volume().current().0 > 1
    });
    live(&f);
    // No audio service or credentials are needed. Leave the request unanswered.
    let _connection = server
        .accept()
        .expect("the provider reached the private socket");
    assert_eq!(host.state().volume().current().1, Waiting);
    drop(f);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(directory).unwrap();
}

/// A separate selection for the isolated guest. Keep the ordinary
/// two-launcher comparison independent of the package fixture.
pub(super) fn check_packages() {
    let bin = Path::new("/usr/bin");
    assert_eq!(
        std::env::var_os("SOPHIA_TEST_PROVIDERS").as_deref(),
        Some(bin.as_os_str())
    );
    assert!(
        !Path::new(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH)
            .try_exists()
            .unwrap()
    );
    for (service, check) in [
        (ServiceName::System, check_system as fn(Fixture)),
        (ServiceName::Battery, check_battery),
        (ServiceName::Network, check_network),
        (ServiceName::Volume, check_volume),
    ] {
        let name = service.as_str();
        assert!(bin.join(format!("sophia-{name}.sophia-elf")).is_file());
        check(fixture(service, &Launcher::Native));
        eprintln!("packaged provider {name} passed");
    }
}
