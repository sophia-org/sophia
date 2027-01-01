#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-shell"
))]
//! Refuse unselected authority and replaced inputs before reaching the gate.
use sophia_runtime::{
    ExecGate, LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionPath,
    SupervisedProcessKind, SupervisorCommand, WmStreamHandoff,
    linux_shell::{ReservedSocket, ShellInputs},
};
use std::{
    fs::{self, Permissions},
    num::NonZeroU16,
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct Inputs(PathBuf);

fn socket(path: &Path) -> UnixListener {
    let listener = UnixListener::bind(path).unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o600)).unwrap();
    listener
}

impl Inputs {
    fn prepare() -> (Self, ProcessLaunchSpec) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("launch-{}-{nonce}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let shell = root.join("t533.9p");
        let reader = root.join("service-reader.sock");
        let config = root.join("panel.kdl");
        let _listener = socket(&shell);
        let _services = socket(&reader);
        fs::write(&config, "selected").unwrap();
        fs::set_permissions(&config, Permissions::from_mode(0o600)).unwrap();
        let shell = ReservedSocket::shell(&shell).unwrap();
        let reader = ReservedSocket::reader(&reader).unwrap();
        let inputs =
            ShellInputs::bar(&shell, &config, NonZeroU16::new(24).unwrap(), Some(&reader)).unwrap();
        let spec = ProcessLaunchSpec::linux_shell(Path::new("/absent"), inputs).unwrap();
        (Self(root), spec)
    }
}

impl Drop for Inputs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn channel() -> LaunchChannel {
    LaunchChannel::reserve(1).unwrap().1
}

fn refused(spec: ProcessLaunchSpec, launch: Option<LaunchChannel>, gate: bool, reason: &str) {
    let process = SupervisedProcessKind::Shell;
    let mut owner = ProcessSupervisor::new(process, spec);
    let (mut observer, child) = ExecGate::new(None).unwrap();
    if gate {
        owner = owner.with_exec_gate(child);
    }
    let error = match launch {
        Some(channel) => owner.start_with_launch_channel(channel).unwrap_err(),
        None => owner
            .apply(SupervisorCommand::StartProcess {
                process,
                delay: Duration::ZERO,
            })
            .unwrap_err(),
    };
    assert!(error.to_string().contains(reason), "{error}");
    assert!(owner.child_id().is_none() && owner.protection_evidence().is_none());
    assert!(!matches!(observer.poll(), Ok(Some(_))));
}

#[test]
fn requires_the_gate_relay_and_pixel_sources() {
    let (_dir, spec) = Inputs::prepare();
    refused(spec.clone(), None, true, "requires a launch channel");
    refused(
        spec.clone(),
        Some(channel()),
        false,
        "requires pixel placement",
    );
    refused(spec.clone(), Some(channel()), true, "requires pixel source");
    let (_, role) = WmStreamHandoff::pair().unwrap();
    refused(
        spec.clone(),
        Some(role.attach(channel()).unwrap()),
        true,
        "requires pixel source",
    );
    let (_, _, issuer) = LaunchChannel::reserve_for_issuer(1).unwrap();
    refused(spec, Some(issuer), true, "requires pixel source");
}

#[test]
fn no_ambient_environment_extra_paths_or_program_change() {
    let (_dir, spec) = Inputs::prepare();
    for key in [
        "SOPHIA_LAUNCH_AUTH_FD",
        "SOPHIA_PIXEL_SOURCE_FD",
        "SOPHIA_PIXEL_SOURCE_FDS",
        "SOPHIA_SERVICE_HOST_FD",
    ] {
        refused(
            spec.clone().env(key, "3"),
            Some(channel()),
            true,
            "ReservedEnvironment",
        );
    }
    let mut other = spec.clone();
    other.program = "/bin/true".into();
    let broader = spec
        .protection_domain
        .clone()
        .unwrap()
        .path(ProtectionPath::read_only("/etc"))
        .unwrap();
    for changed in [
        other,
        spec.clone().arg("--other"),
        spec.clone().env("SOPHIA_SHELL_CONFIG", "/other"),
        spec.clone().env("LD_PRELOAD", "/other"),
        spec.protection_domain(broader),
    ] {
        refused(changed, Some(channel()), true, "unexpected shell launch");
    }
}

#[test]
fn the_spawn_worker_keeps_the_original_pins_after_reservation() {
    for leaf in ["t533.9p", "service-reader.sock", "panel.kdl"] {
        let (dir, spec) = Inputs::prepare();
        let path = dir.0.join(leaf);
        fs::remove_file(&path).unwrap();
        if leaf == "panel.kdl" {
            fs::write(&path, "selected").unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        } else {
            let _ = socket(&path);
        }
        refused(spec, Some(channel()), true, "reserved shell input changed");
    }
}
