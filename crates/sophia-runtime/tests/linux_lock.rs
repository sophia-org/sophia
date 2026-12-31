#![cfg(all(target_os = "linux", feature = "experimental-linux-lock"))]
//! Negative controls for the CPU lock renderer. A selected direct launch
//! cannot inherit additional channels, retry with a wrapper or take new files.
use sophia_protocol::lock_files::LockFileLimits;
use sophia_runtime::{
    LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec, ProtectionPath,
    SupervisedProcessKind, SupervisorCommand, WmStreamHandoff, lock_files::LockFileTransport,
};
use std::os::unix::{fs::PermissionsExt, net::UnixListener};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn transport() -> LockFileTransport {
    let directory = std::env::temp_dir().join(format!(
        "lk-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    LockFileTransport::bind_for_supervised_uid(
        directory,
        rustix::process::geteuid().as_raw(),
        1,
        LockFileLimits {
            max_outputs: 1,
            upload_slots: 1,
            max_chords: 0,
            max_width_px: 8,
            max_height_px: 8,
            max_resource_bytes: 256,
            max_live_resources: 2,
            journal_records: 32,
            journal_bytes: 8192,
            assembly_timeout_ms: 2000,
            ack_progress_timeout_ms: 2000,
        },
    )
    .unwrap()
}

fn spec(domain: ProtectionDomainSpec) -> ProcessLaunchSpec {
    ProcessLaunchSpec::new(std::env::current_exe().unwrap())
        .process_group()
        .protection_domain(domain)
}

fn refused(launch: ProcessLaunchSpec, channel: Option<LaunchChannel>, expected: &str) {
    let process = SupervisedProcessKind::LockProvider;
    let mut owner = ProcessSupervisor::new(process, launch);
    let result = match channel {
        Some(channel) => owner.start_with_launch_channel(channel).map(Some),
        None => owner.apply(SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        }),
    };
    let error = result.unwrap_err();
    assert!(error.to_string().contains(expected), "{error}");
    assert!(owner.child_id().is_none() && owner.protection_evidence().is_none());
}

fn channel() -> Option<LaunchChannel> {
    Some(LaunchChannel::reserve(1).unwrap().1)
}

#[test]
fn lock_has_one_relay_and_no_unselected_authority() {
    let endpoint = transport();
    let domain = ProtectionDomainSpec::linux_lock(&endpoint, None).unwrap();
    let request = spec(domain.clone());
    refused(request.clone(), None, "lock requires a launch channel");
    let (_, _, issuer) = LaunchChannel::reserve_for_issuer(1).unwrap();
    refused(request.clone(), Some(issuer), "unexpected lock launch");
    let (_, role) = WmStreamHandoff::pair().unwrap();
    refused(
        request.clone(),
        Some(role.attach(channel().unwrap()).unwrap()),
        "unexpected lock launch",
    );
    refused(
        request.clone().env("SOPHIA_PIXEL_SOURCE_FD", "7"),
        channel(),
        "ReservedEnvironment",
    );
    for changed in [
        request.clone().arg("extra"),
        request.clone().env("SOPHIA_LOCK_9P_SOCKET", "/other"),
        request.env("SOPHIA_LOCK_CONFIG", "/elsewhere"),
    ] {
        refused(
            changed,
            channel(),
            "lock endpoint, config or launch policy changed",
        );
    }
    refused(
        spec(
            domain
                .path(ProtectionPath::read_only("/etc/hosts"))
                .unwrap(),
        ),
        channel(),
        "unexpected lock paths",
    );
}

#[test]
fn lock_refuses_a_new_listener_at_the_reserved_path() {
    let endpoint = transport();
    let request = spec(ProtectionDomainSpec::linux_lock(&endpoint, None).unwrap());
    let path = endpoint.socket_path();
    std::fs::remove_file(path).unwrap();
    let _other = UnixListener::bind(path).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    // Refuse substitution before the first selection as well as after it.
    assert!(ProtectionDomainSpec::linux_lock(&endpoint, None).is_err());
    refused(
        request,
        channel(),
        "lock endpoint, config or launch policy changed",
    );
}

#[test]
fn lock_config_must_stay_the_selected_ordinary_file() {
    let endpoint = transport();
    let directory = endpoint.socket_path().parent().unwrap();
    assert!(ProtectionDomainSpec::linux_lock(&endpoint, Some(directory)).is_err());
    let path = directory.with_extension("kdl");
    let file = std::fs::File::create_new(&path).unwrap();
    file.set_permissions(std::fs::Permissions::from_mode(0o644))
        .unwrap();
    let config = || ProtectionDomainSpec::linux_lock(&endpoint, Some(&path));
    let request = spec(config().unwrap());
    std::fs::remove_file(&path).unwrap();
    let new = std::fs::File::create_new(&path).unwrap();
    new.set_permissions(std::fs::Permissions::from_mode(0o644))
        .unwrap();
    refused(
        request,
        channel(),
        "lock endpoint, config or launch policy changed",
    );
    new.set_permissions(std::fs::Permissions::from_mode(0o666))
        .unwrap();
    assert!(config().is_err());
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", &path).unwrap();
    assert!(config().is_err());
    std::fs::remove_file(&path).unwrap();
    drop(file);
}
