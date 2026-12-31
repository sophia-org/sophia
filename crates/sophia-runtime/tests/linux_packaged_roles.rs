#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-lock"
))]
//! Disposable image with a root-installed linux_role_peer.c and ELF lists.
//! Session tests cover 9P authentication after exec and endpoint selection.
use sophia_protocol::{lock_files::LockFileLimits, output_files::OutputFileLimits};
use sophia_runtime::{
    LaunchChannel, OutputFileTransport, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec,
    ProtectionPath, SupervisedProcessKind as Kind, SupervisorCommand,
    broker_files::BrokerFileListener, lock_files::LockFileTransport,
};
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/bin/role-test";

fn wm(program: &str) -> ProtectionDomainSpec {
    ProtectionDomainSpec::linux_wm_probe()
        .path(ProtectionPath::read_only(program))
        .unwrap()
}

fn owner(kind: Kind, program: &str, domain: ProtectionDomainSpec) -> ProcessSupervisor {
    ProcessSupervisor::new(
        kind,
        ProcessLaunchSpec::new(program)
            .process_group()
            .protection_domain(domain),
    )
}

fn check(kind: Kind, domain: ProtectionDomainSpec) {
    let mut child = owner(kind, PROGRAM, domain);
    let _relay;
    let _role;
    if kind == Kind::MetadataBroker {
        child
            .apply(SupervisorCommand::StartProcess {
                process: kind,
                delay: Duration::ZERO,
            })
            .unwrap();
    } else {
        let channel;
        (_relay, channel) = LaunchChannel::reserve(1).unwrap();
        if kind == Kind::WindowManager {
            _role = child.start_with_private_role(channel).unwrap();
        } else {
            child.start_with_launch_channel(channel).unwrap();
        }
    }
    assert!(child.child_id().is_some());
    assert_eq!(child.child_id(), child.peer_id());
    let limit = Instant::now() + Duration::from_secs(3);
    while child.poll().unwrap().is_none() {
        assert!(Instant::now() < limit, "{kind:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
    let status = child.exit_status().unwrap();
    assert!(status.success(), "{kind:?} {status}");
}

#[test]
#[ignore = "requires the disposable packaged role image"]
fn four_code_only_roots_keep_their_own_channels() {
    let uid = rustix::process::geteuid().as_raw();
    assert_ne!(uid, 0);
    // These must exist outside the root or the peer's negative checks are vacuous.
    assert!(std::path::Path::new("/etc/hidden").is_file());
    let list = std::fs::read_to_string(format!("{PROGRAM}.sophia-elf")).unwrap();
    let libc = list
        .lines()
        .find(|l| l.starts_with("library "))
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap();
    assert!(
        std::path::Path::new(libc)
            .with_file_name("unlisted")
            .is_file()
    );
    check(Kind::WindowManager, wm(PROGRAM));
    let broker = BrokerFileListener::bind("/tmp/broker-test", uid).unwrap();
    let output = OutputFileTransport::bind_for_supervised_uid(
        "/tmp/output-test",
        uid,
        1,
        OutputFileLimits::default(),
    )
    .unwrap();
    let lock = LockFileTransport::bind_for_supervised_uid(
        "/tmp/lock-test",
        uid,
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
    .unwrap();
    check(
        Kind::MetadataBroker,
        ProtectionDomainSpec::linux_metadata_broker(&broker).unwrap(),
    );
    check(
        Kind::OutputAuthority,
        ProtectionDomainSpec::linux_output(&output).unwrap(),
    );
    check(
        Kind::LockProvider,
        ProtectionDomainSpec::linux_lock(&lock, None).unwrap(),
    );
}

#[test]
#[ignore = "requires the disposable packaged role image"]
fn extra_grants_and_wrong_loader_digest_refuse_before_exec() {
    for program in [
        "/usr/bin/bad-font",
        "/usr/bin/bad-loader",
        "/usr/bin/bad-library",
    ] {
        let mut child = owner(Kind::WindowManager, program, wm(program));
        let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
        let error = child.start_with_private_role(channel).unwrap_err();
        assert!(
            error.to_string().contains("invalid Linux runtime list"),
            "{error}"
        );
        assert!(child.child_id().is_none() && child.protection_evidence().is_none());
    }
}

#[test]
fn a_code_list_only_narrows_the_role_library_names() {
    use sophia_linux_peer::{ProcessPackage, SingleProcess};
    use std::path::Path;
    let wm = SingleProcess::WindowManager;
    let libc = Path::new("/nix/store/a/lib/libc.so.6");
    let libm = Path::new("/nix/store/b/lib/libm.so.6");
    assert!(ProcessPackage::accepts_code(&wm, [libc].into_iter()));
    assert!(ProcessPackage::accepts_code(&wm, [libm, libc].into_iter()));
    for other in ["libc.so.6", "libgcc_s.so.1"] {
        let extra = Path::new("/nix/store/b/lib").join(other);
        assert!(!ProcessPackage::accepts_code(
            &wm,
            [libc, &extra].into_iter()
        ));
    }
    let shell = SingleProcess::Shell {
        socket: std::fs::File::open("/dev/null").unwrap(),
        reader: None,
        config: None,
    };
    assert!(!ProcessPackage::accepts_code(&shell, [libc].into_iter()));
}

#[test]
fn only_a_packaged_lock_can_supply_the_complete_graphics_library_set() {
    use sophia_linux_peer::{ProcessPackage, SingleProcess};
    use std::path::Path;

    let file = || std::fs::File::open("/dev/null").unwrap();
    let lock = SingleProcess::LockProvider {
        directory: file(),
        socket: file(),
        config: None,
    };
    let libraries = [
        "libm.so.6",
        "librt.so.1",
        "libgbm.so.1",
        "libEGL.so.1",
        "libGLESv2.so.2",
        "libdl.so.2",
        "libpthread.so.0",
        "libc.so.6",
        "libdrm.so.2",
        "libgcc_s.so.1",
        "libGLdispatch.so.0",
    ]
    .map(|name| Path::new("/nix/store/a/lib").join(name));
    let paths = || libraries.iter().map(|path| path.as_path());
    assert_eq!(lock.libraries(), &["libc.so.6", "libm.so.6"]);
    assert!(ProcessPackage::accepts_code(&lock, paths().rev()));
    for skip in &libraries {
        assert!(!ProcessPackage::accepts_code(
            &lock,
            paths().filter(|path| *path != skip)
        ));
    }
    for extra in [
        "/nix/store/b/lib/libdrm.so.2",
        "/nix/store/b/lib/libX11.so.6",
    ] {
        assert!(!ProcessPackage::accepts_code(
            &lock,
            paths().chain([Path::new(extra)])
        ));
    }
    for other in [
        SingleProcess::WindowManager,
        SingleProcess::MetadataBroker(file()),
        SingleProcess::OutputAuthority(file()),
        SingleProcess::Shell {
            socket: file(),
            reader: None,
            config: None,
        },
        SingleProcess::System,
        SingleProcess::Battery(Vec::new()),
        SingleProcess::Network,
        SingleProcess::Volume("/run/user/1000".into()),
    ] {
        assert!(!ProcessPackage::accepts_code(&other, paths()));
    }
    let libc = Path::new("/nix/store/a/lib/libc.so.6");
    let libm = Path::new("/nix/store/a/lib/libm.so.6");
    for subset in [&[libc][..], &[libm], &[libm, libc]] {
        assert!(ProcessPackage::accepts_code(&lock, subset.iter().copied()));
    }
    assert!(!ProcessPackage::accepts_code(&lock, std::iter::empty()));
}
