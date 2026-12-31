#![cfg(all(target_os = "linux", feature = "experimental-linux-output"))]
//! Session's C output proof covers successful launches. These refusals must
//! precede exec and must leave no protected child or admission evidence.
use sophia_protocol::output_files::OutputFileLimits;
use sophia_runtime::{
    LaunchChannel, OutputFileTransport, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec,
    ProtectionPath, SupervisedProcessKind, WmStreamHandoff,
};
use std::os::unix::{fs::PermissionsExt, net::UnixListener};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn transport() -> OutputFileTransport {
    let directory = std::env::temp_dir().join(format!(
        "output-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    OutputFileTransport::bind_for_supervised_uid(
        directory,
        rustix::process::geteuid().as_raw(),
        1,
        OutputFileLimits::default(),
    )
    .unwrap()
}

fn spec(transport: &OutputFileTransport) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(std::env::current_exe().unwrap())
        .process_group()
        .protection_domain(ProtectionDomainSpec::linux_output(transport).unwrap())
}

fn channel() -> LaunchChannel {
    LaunchChannel::reserve(1).unwrap().1
}

fn refused(spec: ProcessLaunchSpec, channel: Option<LaunchChannel>, reason: &str) {
    let mut owner = ProcessSupervisor::new(SupervisedProcessKind::OutputAuthority, spec);
    let result = match channel {
        Some(channel) => owner.start_with_launch_channel(channel).map(Some),
        None => owner.apply(sophia_runtime::SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::OutputAuthority,
            delay: Duration::ZERO,
        }),
    };
    let error = result.unwrap_err();
    assert!(error.to_string().contains(reason), "{error}");
    assert!(owner.child_id().is_none());
    assert!(owner.protection_evidence().is_none());
}

#[test]
fn direct_output_requires_exactly_the_launch_channel_and_socket() {
    let transport = transport();
    let base = spec(&transport);
    refused(base.clone(), None, "output requires a launch channel");
    let extra = WmStreamHandoff::pair()
        .unwrap()
        .1
        .attach(channel())
        .unwrap();
    refused(base.clone(), Some(extra), "unexpected output launch");
    let (_, _, issuer) = LaunchChannel::reserve_for_issuer(1).unwrap();
    refused(base.clone(), Some(issuer), "unexpected output launch");
    refused(
        base.clone().env("SOPHIA_OUTPUT_9P_SOCKET", "/elsewhere"),
        Some(channel()),
        "unexpected output launch",
    );
    refused(
        base.clone().env("SOPHIA_PIXEL_SOURCE_FD", "5"),
        Some(channel()),
        "ReservedEnvironment",
    );
    let domain = ProtectionDomainSpec::linux_output(&transport)
        .unwrap()
        .path(ProtectionPath::read_only("/etc/hosts"))
        .unwrap();
    refused(
        base.protection_domain(domain),
        Some(channel()),
        "expected one output socket",
    );
}

#[test]
fn direct_output_refuses_a_different_listener_with_the_same_owner_and_mode() {
    let transport = transport();
    let base = spec(&transport);
    let path = transport.socket_path();
    std::fs::remove_file(path).unwrap();
    let _replacement = UnixListener::bind(path).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    refused(
        base,
        Some(channel()),
        "output socket or launch policy changed",
    );
}
