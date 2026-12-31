//! The listener uses Linux peer credentials. Socket tests supply evidence.
//! Session tests launch the protected peer.
#![cfg(target_os = "linux")]
use sophia_9p::Errno;
use sophia_protocol::broker_files::*;
use sophia_runtime::{
    ProtectionBackendKind, ProtectionDomainEvidence, ProtectionDomainRole, broker_files::*,
};
use std::{
    io::Read,
    os::unix::net::UnixStream,
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[path = "support/shell_file_peer.rs"]
mod raw_peer;
struct Owner;
impl BrokerFileEffects for Owner {
    type Prepared = ();
    fn prepare(&mut self, _: &BrokerFileResponseSet<'_>) -> Result<(), Errno> {
        Ok(())
    }
    fn commit(&mut self, _: ()) {}
}
fn evidence() -> ProtectionDomainEvidence {
    ProtectionDomainEvidence {
        backend: ProtectionBackendKind::LinuxNamespace,
        supervisor_pid: std::process::id(),
        peer_pid: std::process::id(),
        roles: [ProtectionDomainRole::MetadataBroker].into_iter().collect(),
    }
}
fn listener(name: &str) -> BrokerFileListener {
    let directory = std::env::temp_dir().join(format!(
        "sophia-broker-file-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    BrokerFileListener::bind(directory, rustix::process::geteuid().as_raw()).unwrap()
}
#[test]
fn service_accepts_exact_kernel_peer_and_cleans_endpoint() {
    let listener = listener("exact");
    let path = listener.socket_path().to_owned();
    let client = UnixStream::connect(&path).unwrap();
    let mut service = listener
        .accept(
            Owner,
            &evidence(),
            7,
            1,
            0,
            BrokerFileLimits::default(),
            Duration::from_secs(2),
        )
        .unwrap();
    assert!(!service.export().custody().closed());
    drop(client);
    for _ in 0..10 {
        if !service.turn(Duration::from_millis(10)).unwrap() {
            break;
        }
    }
    assert!(service.export().custody().closed());
    drop(service);
    assert!(!path.exists());
}

#[test]
fn owner_failure_ends_service_without_waiting_for_client_traffic() {
    struct FailedOwner(bool);
    impl BrokerFileEffects for FailedOwner {
        type Prepared = ();
        fn prepare(&mut self, _: &BrokerFileResponseSet<'_>) -> Result<(), Errno> {
            Ok(())
        }
        fn commit(&mut self, _: ()) {}
        fn failed(&self) -> bool {
            self.0
        }
    }
    let listener = listener("owner-failure");
    let mut client = UnixStream::connect(listener.socket_path()).unwrap();
    let mut service = listener
        .accept(
            FailedOwner(false),
            &evidence(),
            7,
            1,
            0,
            BrokerFileLimits::default(),
            Duration::from_secs(2),
        )
        .unwrap();
    service.export_mut().owner_mut().0 = true;
    assert!(!service.turn(Duration::from_secs(30)).unwrap());
    assert!(service.export().custody().closed());
    client
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    assert_eq!(client.read(&mut [0]).unwrap(), 0);
    drop(service);
}
#[test]
fn missing_protection_role_is_rejected() {
    let listener = listener("role");
    let mut evidence = evidence();
    evidence.roles.clear();
    assert!(
        listener
            .accept(
                Owner,
                &evidence,
                7,
                1,
                0,
                BrokerFileLimits::default(),
                Duration::from_millis(10)
            )
            .is_err()
    );
}
#[test]
fn foreign_process_is_rejected_before_attach() {
    let listener = listener("foreign");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "foreign_connection_helper",
            "--ignored",
            "--nocapture",
        ])
        .env("SOPHIA_TEST_BROKER_SOCKET", listener.socket_path())
        .spawn()
        .unwrap();
    let result = listener.accept(
        Owner,
        &evidence(),
        7,
        1,
        0,
        BrokerFileLimits::default(),
        Duration::from_secs(2),
    );
    assert!(result.is_err());
    assert!(child.wait().unwrap().success());
}
#[test]
#[ignore = "subprocess of foreign_process_is_rejected_before_attach"]
fn foreign_connection_helper() {
    let path = std::env::var_os("SOPHIA_TEST_BROKER_SOCKET").expect("parent socket");
    let mut stream = UnixStream::connect(path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut byte = [0; 1];
    assert_eq!(stream.read(&mut byte).unwrap(), 0);
}

/// The status line over a real 9P connection from the admitted peer (t257):
/// before negotiation, after it, at offsets, and after the acknowledgement.
#[test]
fn status_is_read_over_the_admitted_connection() {
    let listener = listener("status");
    let path = listener.socket_path().to_owned();
    let stream = UnixStream::connect(&path).unwrap();
    let mut service = listener
        .accept(
            Owner,
            &evidence(),
            7,
            1,
            0,
            BrokerFileLimits::default(),
            Duration::from_secs(2),
        )
        .unwrap();
    let client = std::thread::spawn(move || {
        let mut peer = raw_peer::Peer::from_stream(stream);
        peer.setup();
        let fresh = "sophia-broker-status version=1 epoch=7 revision=none journal_records=0 journal_bytes=0\n";
        peer.open(20, b"status", 0);
        assert_eq!(peer.read(20, 0), fresh.as_bytes());
        // Read-only: write and read-write opens are refused, and no other
        // spelling of the name exists.
        for (fid, mode) in [(21u32, 1u32), (22, 2)] {
            peer.walk(fid, b"status");
            let refused = peer
                .rpc(12, &[fid.to_le_bytes(), mode.to_le_bytes()].concat())
                .unwrap();
            assert_eq!(refused.0, 7);
            assert_eq!(u32::from_le_bytes(refused.1.try_into().unwrap()), 13);
            peer.clunk(fid);
        }
        let absent = peer.walk_reply(23, b"status2");
        assert_eq!(absent.0, 7);
        assert_eq!(u32::from_le_bytes(absent.1.try_into().unwrap()), 2);
        // Negotiate revision 2.
        peer.open(5, b"transaction", 2);
        let mut candidate = [0u8; 40];
        candidate[0] = 40;
        candidate[4] = 1;
        candidate[7] = 1;
        candidate[8] = 7;
        candidate[16] = 1;
        candidate[32] = 2;
        candidate[34] = 2;
        assert_eq!(peer.write(5, &candidate).0, 119);
        let mut control = [0u8; 24];
        control[0] = 7;
        control[8] = 1;
        control[16] = 40;
        assert_eq!(peer.write(3, &control).0, 119);
        let events = peer.read(2, 0);
        let (mut at, mut records) = (0, 0);
        while at < events.len() {
            at += u32::from_le_bytes(events[at..at + 4].try_into().unwrap()) as usize;
            records += 1;
        }
        assert_eq!(records, 2);
        let held = format!(
            "sophia-broker-status version=1 epoch=7 revision=2 journal_records=2 journal_bytes={}\n",
            events.len()
        );
        peer.open(24, b"status", 0);
        assert_eq!(peer.read(24, 0), held.as_bytes());
        assert_eq!(peer.read(24, 7), held.as_bytes()[7..].to_vec());
        assert!(peer.read(24, held.len() as u64).is_empty());
        assert!(peer.read(24, u64::MAX).is_empty());
        assert_eq!(peer.read(20, 0), fresh.as_bytes());
        // Acknowledge both events, then reopen.
        let mut ack = [0u8; 16];
        ack[0] = 7;
        ack[8] = 2;
        assert_eq!(peer.write(4, &ack).0, 119);
        peer.open(25, b"status", 0);
        assert_eq!(
            peer.read(25, 0),
            b"sophia-broker-status version=1 epoch=7 revision=2 journal_records=0 journal_bytes=0\n"
        );
        assert_eq!(peer.read(24, 0), held.as_bytes());
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !client.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "broker status client stalled"
        );
        service.turn(Duration::from_millis(5)).unwrap();
    }
    client.join().unwrap();
    drop(service);
    assert!(!path.exists());
}

#[cfg(feature = "experimental-linux-broker")]
#[test]
fn direct_broker_rejects_extra_authority_and_a_replaced_socket() {
    use sophia_runtime::{
        LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProcessSupervisorError,
        ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind, SupervisorCommand,
    };
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};

    let listener = listener("pinned");
    let domain = ProtectionDomainSpec::linux_metadata_broker(&listener).unwrap();
    let process = SupervisedProcessKind::MetadataBroker;
    let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
        .process_group()
        .protection_domain(domain.clone());
    let refused = |spec: ProcessLaunchSpec, reason: &str| {
        let mut owner = ProcessSupervisor::new(process, spec);
        let result = owner.apply(SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        });
        let Err(ProcessSupervisorError::ProtectionDomainFailed { message, .. }) = result else {
            panic!("expected a launch refusal, got {result:?}");
        };
        assert!(message.contains(reason), "{message}");
        assert!(owner.child_id().is_none());
        assert!(owner.protection_evidence().is_none());
    };
    let changed = "broker socket or launch policy changed";
    refused(spec.clone().arg("extra"), changed);
    refused(
        spec.clone()
            .env("SOPHIA_BROKER_DEFAULT_DISCLOSURE", "other"),
        changed,
    );
    refused(
        spec.clone().env("SOPHIA_PIXEL_SOURCE_FD", "4"),
        "ReservedEnvironment",
    );
    refused(
        spec.clone().protection_domain(
            domain
                .path(ProtectionPath::read_only("/etc/hosts"))
                .unwrap(),
        ),
        "expected one broker socket",
    );
    let mut owner = ProcessSupervisor::new(process, spec.clone());
    let (_, channel) = LaunchChannel::reserve(1).unwrap();
    assert!(owner.start_with_launch_channel(channel).is_err());
    assert!(owner.child_id().is_none());

    let path = listener.socket_path();
    std::fs::remove_file(path).unwrap();
    let _other = UnixListener::bind(path).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    refused(spec, changed);
}
