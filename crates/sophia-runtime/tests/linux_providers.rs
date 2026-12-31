#![cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
//! One helper per private provider profile. No public desktop or device access.
#[path = "support/provider_access.rs"]
mod access;

use access::{PROVIDER, check_access, spec};
use sophia_protocol::service_files::ServiceId::{self, Battery, Network, System, Volume};
use sophia_runtime::{
    HostNetwork, LaunchChannel, ProcessSupervisor, ProtectionDomainSpec, ProtectionPath,
};
use std::os::unix::fs::DirBuilderExt;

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
                ProtectionDomainSpec::linux_namespace([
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

#[test]
#[ignore = "requires the x86-64 Linux comparison host, Landlock ABI 6 and cc"]
fn provider_access_and_live_reservations() {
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
    check_access(&program);
    fs::remove_file(program).unwrap();
    fs::remove_dir(dir).unwrap();
}
