#![cfg(test)]

use super::*;
use sophia_runtime::{ProtectionDomainRole, ProtectionDomainSpec, ProtectionFilesystemManifest};

#[path = "metadata_shell_gpu/sysfs.rs"]
mod sysfs_projection;

fn identity(path: &Path) -> LiveRenderDeviceIdentitySnapshot {
    let metadata = std::fs::symlink_metadata(path).unwrap();
    LiveRenderDeviceIdentitySnapshot {
        node: path.to_path_buf(),
        device: metadata.dev(),
        inode: metadata.ino(),
        device_number: metadata.rdev(),
        physical_device: Path::new("/sys/devices/virtual/mem/null").to_path_buf(),
    }
}

fn base() -> ProcessLaunchSpec {
    ProcessLaunchSpec::new("/bin/true").protection_domain(
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell]).unwrap(),
    )
}

fn revalidated(major: u32, minor: u32) -> RevalidatedGpuDevice {
    let mut sysfs = ProtectionFilesystemManifest::new();
    sysfs.directory("devices").unwrap();
    RevalidatedGpuDevice {
        major,
        minor,
        render_name: format!("renderD{minor}"),
        pci_bus_id: Some("0000:03:00.0".into()),
        pci_ids: Some((0x1002, 0x744c)),
        sysfs,
    }
}

#[test]
fn denied_policy_carries_no_device_or_grant_environment() {
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Denied, None).unwrap();
    let original = base().arg("--serve");
    let (prepared, evidence) = policy.prepare_observed(&original, 7).unwrap();
    assert_eq!(prepared, original);
    assert_eq!(evidence, None);
    assert!(prepared.environment.is_empty());
    assert!(prepared.protection_domain.unwrap().devices().is_empty());
}

#[test]
fn direct_component_rechecks_the_bound_node_before_exec_on_every_attempt() {
    let device = identity(Path::new("/dev/null"));
    let mut directory = base();
    directory.program = "/usr".into();
    assert!(domain::prepare(directory, &device).is_err());
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(device.clone())).unwrap();
    let launch = |epoch| {
        let (spec, _) = policy
            .prepare_with_revalidation(&base().arg("--serve"), epoch, |_| Ok(revalidated(1, 3)))
            .unwrap();
        domain::prepare(spec, &device).unwrap()
    };
    let first = launch(9);
    let next = launch(10);
    let id = domain::observation(&first).unwrap();
    assert_eq!(id.len(), 32);
    assert_ne!(domain::observation(&next).unwrap(), id);
    for (spec, epoch) in [(&first, 9), (&next, 10)] {
        assert_eq!(spec.program, std::env::current_exe().unwrap());
        assert_eq!(
            spec.args,
            [
                "sophia-shell-gpu-proof-exec",
                "--client=/bin/true",
                "--client-arg=--serve"
            ]
        );
        let domain = spec.protection_domain.as_ref().unwrap();
        assert!(
            domain
                .paths()
                .iter()
                .any(|p| p.destination == Path::new("/bin/true"))
        );
        for (key, value) in [
            (GPU_GRANT_EPOCH_ENV, epoch.to_string()),
            ("SOPHIA_GPU_PROOF_NODE_DEV", device.device.to_string()),
            ("SOPHIA_GPU_PROOF_NODE_INO", device.inode.to_string()),
        ] {
            assert!(spec.environment.contains(&(key.into(), value.into())));
        }
    }
}

#[test]
fn direct_policy_binds_exact_device_and_current_epoch() {
    let source = Path::new("/dev/null");
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(identity(source))).unwrap();
    let (prepared, evidence) = policy
        .prepare_with_revalidation(&base(), 9, |_| Ok(revalidated(1, 3)))
        .unwrap();
    let environment = prepared
        .environment
        .iter()
        .map(|(key, value)| (key.to_str().unwrap(), value.to_str().unwrap()))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(environment[GPU_MODE_ENV], "direct");
    assert_eq!(environment[GPU_GRANT_EPOCH_ENV], "9");
    assert_eq!(environment[GPU_RENDER_NODE_ENV], "/dev/dri/renderD3");
    assert_eq!(environment[GPU_DEVICE_MAJOR_ENV], "1");
    assert_eq!(environment[GPU_DEVICE_MINOR_ENV], "3");
    let protection_domain = prepared.protection_domain.unwrap();
    let device = &protection_domain.devices()[0];
    assert_eq!(device.source, source);
    assert_eq!(device.destination, Path::new("/dev/dri/renderD3"));
    assert_eq!(protection_domain.paths()[0].destination, Path::new("/sys"));
    let evidence = evidence.unwrap();
    assert_eq!(evidence.epoch, 9);
    assert_eq!(evidence.render_node, Path::new("/dev/dri/renderD3"));
}

#[test]
fn pci_identity_is_diagnostic_evidence_from_the_validated_projection() {
    let source = Path::new("/dev/null");
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(identity(source))).unwrap();
    let (prepared, evidence) = policy
        .prepare_with_revalidation(&base(), 9, |_| Ok(revalidated(1, 3)))
        .unwrap();
    let environment = prepared
        .environment
        .iter()
        .map(|(key, value)| (key.to_str().unwrap(), value.to_str().unwrap()))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(environment[GPU_PCI_BUS_ID_ENV], "0000:03:00.0");
    assert_eq!(environment[GPU_PCI_VENDOR_ID_ENV], "1002");
    assert_eq!(environment[GPU_PCI_DEVICE_ID_ENV], "744c");
    assert_eq!(evidence.unwrap().pci_vendor_id, Some(0x1002));
}

#[test]
fn direct_policy_refuses_zero_epoch_and_changed_identity() {
    let source = Path::new("/dev/null");
    let mut changed = identity(source);
    changed.inode = changed.inode.saturating_add(1);
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(changed)).unwrap();
    assert!(policy.prepare(&base(), 7).is_err());

    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(identity(source))).unwrap();
    assert!(policy.prepare(&base(), 0).is_err());
}

#[test]
fn policy_shape_must_match_the_declared_mode() {
    assert!(ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, None).is_err());
    assert!(
        ShellGpuLaunchPolicy::new(ShellGpuMode::Denied, Some(identity(Path::new("/dev/null"))))
            .is_err()
    );
}

#[test]
fn only_direct_policy_observes_device_replacement() {
    let device = identity(Path::new("/dev/null"));
    let mut denied = ShellGpuLaunchPolicy::new(ShellGpuMode::Denied, None).unwrap();
    assert!(!denied.replace_device(Some(&device)));

    let mut direct = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some(device.clone())).unwrap();
    assert!(!direct.replace_device(Some(&device)));
    assert!(direct.replace_device(None));
    assert!(!direct.replace_device(None));
}

/// The external conformance client must exit successfully only after rendering
/// through the exact grant. It must refuse an absent grant, without probing
/// other devices. This exercises Session's actual sysfs projection and the
/// runtime's LockProvider protection domain, without an input or card device.
/// The outer fixture exposes /dev/null sentinels at card0, renderD999 and
/// input/event0 so an accidental broad device bind is observable by the client.
#[test]
#[ignore = "requires an explicit render node and external GPU conformance client"]
fn granted_gpu_client_runs_inside_the_lock_provider_domain() {
    use sophia_runtime::{ProcessSupervisor, SupervisedProcessKind, SupervisorCommand};
    use std::time::{Duration, Instant};

    let node = std::env::var_os("SOPHIA_TEST_GPU_RENDER_NODE").unwrap();
    let client = std::env::var_os("SOPHIA_TEST_GPU_CLIENT").unwrap();
    assert!(Path::new(&node).is_absolute());
    assert!(Path::new(&client).is_absolute());
    let sentinel_device = std::fs::metadata("/dev/null").unwrap().rdev();
    for sentinel in ["/dev/dri/card0", "/dev/dri/renderD999", "/dev/input/event0"] {
        let metadata = std::fs::metadata(sentinel).expect("outer device sentinel missing");
        assert!(metadata.file_type().is_char_device());
        assert_eq!(metadata.rdev(), sentinel_device);
    }
    let metadata = std::fs::symlink_metadata(&node).unwrap();
    assert!(metadata.file_type().is_char_device());
    let device = LiveRenderDeviceIdentitySnapshot {
        node: node.into(),
        device: metadata.dev(),
        inode: metadata.ino(),
        device_number: metadata.rdev(),
        physical_device: std::fs::canonicalize(format!(
            "/sys/dev/char/{}:{}/device",
            rustix::fs::major(metadata.rdev()),
            rustix::fs::minor(metadata.rdev()),
        ))
        .unwrap(),
    };
    let launch = ProcessLaunchSpec::new(client).protection_domain(
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::LockProvider]).unwrap(),
    );
    for direct in [false, true] {
        let mode = if direct {
            ShellGpuMode::Direct
        } else {
            ShellGpuMode::Denied
        };
        let policy = ShellGpuLaunchPolicy::new(mode, direct.then(|| device.clone())).unwrap();
        let (prepared, evidence) = policy.prepare(&launch, 1).unwrap();
        assert_eq!(evidence.is_some(), direct);
        let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::LockProvider, prepared);
        supervisor
            .apply(SupervisorCommand::StartProcess {
                process: SupervisedProcessKind::LockProvider,
                delay: Duration::ZERO,
            })
            .unwrap();
        assert!(supervisor.protection_evidence().is_some());
        let deadline = Instant::now() + Duration::from_secs(10);
        while supervisor.poll().unwrap().is_none() {
            assert!(Instant::now() < deadline, "GPU client did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            supervisor.exit_status().unwrap().code(),
            Some(if direct { 0 } else { 2 })
        );
    }
}
