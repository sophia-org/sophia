#![cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
//! One helper per private provider profile. No public desktop or device access.
use sophia_protocol::service_files::ServiceId::{self, Battery, Network, System, Volume};
use sophia_runtime::{
    HostNetwork, LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionBackendKind,
    ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind,
};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::time::{Duration, Instant};

const PROVIDER: SupervisedProcessKind = SupervisedProcessKind::ServiceProvider;

fn spec(program: &Path, service: ServiceId) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(ProtectionDomainSpec::linux_provider(service).unwrap())
}

#[test]
fn only_one_typed_provider_handoff_fits_a_launch() {
    for id in [ServiceId::Session, ServiceId::Power] {
        assert!(ProtectionDomainSpec::linux_provider(id).is_err());
        assert!(
            LaunchChannel::reserve(1)
                .unwrap()
                .1
                .for_provider(id)
                .is_err()
        );
    }
    let (_, _, issuer) = LaunchChannel::reserve_for_issuer(1).unwrap();
    assert!(issuer.for_provider(System).is_err());
    let channel = || LaunchChannel::reserve(1).unwrap().1;
    let private = || channel().for_provider(System).unwrap().0;
    assert!(private().for_provider(System).is_err());
    #[cfg(feature = "experimental-linux-wm")]
    assert!(
        sophia_runtime::WmStreamHandoff::pair()
            .unwrap()
            .1
            .attach(private())
            .is_err()
    );
    assert!(HostNetwork::open().unwrap().attach(private()).is_err());
    let network = HostNetwork::open().unwrap().attach(channel()).unwrap();
    assert!(network.for_provider(Network).is_err());
}

#[test]
fn a_missing_mismatched_or_widened_profile_cannot_launch() {
    let program = std::env::current_exe().unwrap();
    let base = spec(&program, System);
    let mut owner = ProcessSupervisor::new(PROVIDER, base.clone());
    assert!(
        owner
            .start_with_launch_channel(LaunchChannel::reserve(1).unwrap().1)
            .is_err()
    );
    let extra = |id, path| {
        spec(&program, id).protection_domain(
            ProtectionDomainSpec::linux_provider(id)
                .unwrap()
                .path(path)
                .unwrap(),
        )
    };
    for (request, service) in [
        (base.clone(), Battery),
        (base.clone().arg("extra"), System),
        (base.clone().env("SOPHIA_SERVICE_9P_FD", "3"), System),
        (base.clone().env("SOPHIA_SERVICE_HOST_FD", "4"), System),
        (base.clone().env("SOPHIA_PIXEL_SOURCE_FD", "5"), System),
        (
            base.clone().env("SOPHIA_SERVICE_9P_SOCKET", "/tmp/other"),
            System,
        ),
        (base.clone().current_dir("/"), System),
        (
            base.protection_domain(
                ProtectionDomainSpec::bubblewrap([
                    sophia_runtime::ProtectionDomainRole::ServiceProvider,
                ])
                .unwrap(),
            ),
            System,
        ),
        (
            extra(System, ProtectionPath::read_only("/etc/hosts")),
            System,
        ),
        (
            extra(
                Battery,
                ProtectionPath::read_only("/sys/class/power_supply/BAT0/serial_number"),
            ),
            Battery,
        ),
        (
            extra(
                Battery,
                ProtectionPath::read_only_at("/etc/passwd", "/sys/class/power_supply/BAT0/type"),
            ),
            Battery,
        ),
        (extra(Volume, ProtectionPath::read_only("/tmp")), Volume),
        (spec(&program, Volume), Volume),
    ] {
        let mut owner = ProcessSupervisor::new(PROVIDER, request);
        let (_, channel) = LaunchChannel::reserve(1).unwrap();
        let (channel, _stream) = channel.for_provider(service).unwrap();
        assert!(owner.start_with_launch_channel(channel).is_err());
        assert!(owner.protection_evidence().is_none());
        assert!(owner.child_id().is_none());
    }
}

/// Admission of a stale stream must fail before allocating a login.
struct NoLogin;
impl sophia_runtime::authenticated_files::FileAuthenticationFactory for NoLogin {
    fn create(
        &mut self,
        _: sophia_9p::connection::ConnectionId,
        _: Instant,
        _: sophia_9p::unix::Wake,
    ) -> Result<Box<dyn sophia_runtime::authenticated_files::FileAuthentication>, sophia_9p::Errno>
    {
        panic!("wrong stream reached Factotum")
    }
}

#[test]
#[ignore = "requires the x86-64 Linux comparison host, Landlock ABI 6 and cc"]
fn provider_access_and_live_reservations() {
    use sophia_runtime::service_files::{HostServices, InheritedProvider};
    use std::fs::{self, DirBuilder};
    let dir = std::env::temp_dir().join(format!("sophia-provider-{}", std::process::id()));
    DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let program = dir.join("provider");
    assert!(
        std::process::Command::new("cc")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "tests/support/provider_process.c",
                "-o"
            ])
            .arg(&program)
            .status()
            .unwrap()
            .success()
    );
    for (id, expected) in [
        (System, b's'),
        (Battery, b'b'),
        (Network, b'n'),
        (Volume, b'v'),
    ] {
        let mut request = spec(&program, id);
        let pulse = (id == Volume).then(|| {
            let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap())
                .join("pulse");
            DirBuilder::new().mode(0o700).create(&path).unwrap();
            let listener = std::os::unix::net::UnixListener::bind(path.join("native")).unwrap();
            let domain = request.protection_domain.take().unwrap();
            request.protection_domain =
                Some(domain.path(ProtectionPath::read_only(&path)).unwrap());
            (listener, path)
        });
        let mut owner = ProcessSupervisor::new(PROVIDER, request);
        let (mut relay, channel) = LaunchChannel::reserve(17).unwrap();
        let (channel, stream) = channel.for_provider(id).unwrap();
        owner.start_with_launch_channel(channel).unwrap();
        let proof = owner.protection_evidence().unwrap();
        assert_eq!(proof.backend, ProtectionBackendKind::LinuxProvider(id));
        let peer = proof.peer_pid;
        relay
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut response = [0];
        if let Err(e) = relay.read_exact(&mut response) {
            let _ = owner.poll();
            panic!("{id:?}: {e}, probe exit {:?}", owner.exit_status());
        }
        assert_eq!(response, [expected]);
        assert_ne!(
            fs::read_link(format!("/proc/{peer}/ns/net")).unwrap(),
            fs::read_link("/proc/self/ns/net").unwrap()
        );
        let inherited = fs::read_dir(format!("/proc/{peer}/fd")).unwrap().count();
        assert_eq!(inherited, 5 + usize::from(id == Network));

        // Same generation and service, different reservation.
        let (_, other) = LaunchChannel::reserve(17)
            .unwrap()
            .1
            .for_provider(id)
            .unwrap();
        let refused = |stream, service, owner: &mut ProcessSupervisor| {
            let refused = InheritedProvider::authorize(
                stream,
                service,
                HostServices::new(false),
                owner,
                Box::new(NoLogin),
                Instant::now(),
            )
            .err()
            .unwrap();
            assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
        };
        refused(other, id, &mut owner);
        if id == System {
            refused(stream, Battery, &mut owner);
        } else {
            relay.write_all(&[1]).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while owner.poll().unwrap().is_none() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(owner.exit_status().unwrap().success());
            refused(stream, id, &mut owner);
        }
        drop(owner);
        if let Some((listener, path)) = pulse {
            drop(listener);
            fs::remove_file(path.join("native")).unwrap();
            fs::remove_dir(path).unwrap();
        }
    }
    fs::remove_file(program).unwrap();
    fs::remove_dir(dir).unwrap();
}
