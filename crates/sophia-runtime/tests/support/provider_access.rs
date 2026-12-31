//! Match the same process and descriptor checks on standalone and packaged providers.
use sophia_protocol::service_files::ServiceId::{self, Battery, Network, System, Volume};
use sophia_runtime::{
    LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionBackendKind,
    ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind,
};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::time::{Duration, Instant};

pub(super) const PROVIDER: SupervisedProcessKind = SupervisedProcessKind::ServiceProvider;

pub(super) fn spec(program: &Path, service: ServiceId) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(ProtectionDomainSpec::linux_provider(service).unwrap())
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

pub(super) fn check_access(program: &Path) {
    use sophia_runtime::service_files::{HostServices, InheritedProvider};
    use std::fs::{self, DirBuilder};
    for (id, expected) in [
        (System, b's'),
        (Battery, b'b'),
        (Network, b'n'),
        (Volume, b'v'),
    ] {
        let mut request = spec(program, id);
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
}
