//! Private x86-64 glibc programs. Host library directories stay outside the child.
use super::{
    LAUNCH_AUTH_FD_ENV, LaunchReservation, ProtectedProcess, ProtectionDomainEvidence,
    ProtectionDomainLaunchError as Error, ProtectionDomainSpec,
};
use crate::supervisor::process::ProcessHandle;
use rustix::fs::{Mode, OFlags};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Spawn(format!("direct Linux launch: {error}"))
}

// Pin the selected inode before opening it for reading. A FIFO, directory,
// device, script or privileged executable is never a valid client. The
// program may be installed by root or built by the launching user. Only root
// may own the interpreter and libraries (pass 0 for those images).
fn regular(path: &Path, allowed_owner: u32) -> Result<File, Error> {
    let invalid = || Error::InvalidExecutable(path.into());
    let descriptor = rustix::fs::open(
        path,
        OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::PATH,
        Mode::empty(),
    )
    .map_err(failed)?;
    let descriptor = File::from(descriptor);
    let metadata = descriptor.metadata().map_err(failed)?;
    if !metadata.is_file()
        || (metadata.uid() != 0 && metadata.uid() != allowed_owner)
        || metadata.mode() & 0o6022 != 0
    {
        return Err(invalid());
    }
    let file = File::open(format!("/proc/self/fd/{}", descriptor.as_raw_fd())).map_err(failed)?;
    if file.as_raw_fd() < 3 {
        return Err(invalid());
    }
    Ok(file)
}

fn image(path: &Path, allowed_owner: u32) -> Result<File, Error> {
    let invalid = || Error::InvalidExecutable(path.into());
    let file = regular(path, allowed_owner)?;
    let mut header = [0; 20];
    file.read_exact_at(&mut header, 0).map_err(failed)?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || header[18..] != 62_u16.to_le_bytes()
        || !matches!(
            rustix::fs::fgetxattr(&file, c"security.capability", &mut [0_u8; 64][..]),
            Err(rustix::io::Errno::NODATA)
        )
    {
        return Err(invalid());
    }
    Ok(file)
}

pub(super) fn spawn(
    program: &Path,
    launch: UnixStream,
    role: UnixStream,
    reservation: LaunchReservation,
    domain: &ProtectionDomainSpec,
    profile: sophia_linux_peer::SingleProcess,
    network: Option<std::os::fd::OwnedFd>,
) -> Result<ProtectedProcess, Error> {
    let mut command = command(&profile);
    command
        .env(LAUNCH_AUTH_FD_ENV, launch.as_raw_fd().to_string())
        .env(
            if matches!(profile, sophia_linux_peer::SingleProcess::WindowManager) {
                "PROBE_ROLE_FD"
            } else {
                crate::supervisor::SERVICE_FD_ENV
            },
            role.as_raw_fd().to_string(),
        );
    if matches!(profile, sophia_linux_peer::SingleProcess::Volume(_)) {
        command.env("PULSE_SERVER", "unix:/pulse/native");
    }
    if let Some(network) = network {
        command.env(super::SERVICE_HOST_FD_ENV, network.as_raw_fd().to_string());
        sophia_linux_peer::inherit_network_provider_on_exec(
            &mut command,
            launch.into(),
            role.into(),
            network,
        )
        .map_err(failed)?;
    } else {
        sophia_linux_peer::inherit_launch_fds_on_exec(
            &mut command,
            launch.into(),
            Some(role.into()),
        )
        .map_err(failed)?;
    }
    start(program, command, domain, profile, Some(reservation))
}

fn command(profile: &sophia_linux_peer::SingleProcess) -> Command {
    let mut command = Command::new(profile.executable());
    command
        .env_clear()
        .env("LD_LIBRARY_PATH", "/lib")
        .current_dir("/")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn start(
    program: &Path,
    mut command: Command,
    domain: &ProtectionDomainSpec,
    profile: sophia_linux_peer::SingleProcess,
    reservation: Option<LaunchReservation>,
) -> Result<ProtectedProcess, Error> {
    let uid = rustix::process::geteuid().as_raw();
    if uid == 0 || uid != rustix::process::getuid().as_raw() {
        return Err(failed("requires an ordinary user"));
    }
    let executable = image(program, uid)?;
    restrict(&mut command, &executable, profile)?;
    let mut child = command.spawn().map_err(failed)?;
    drop(command);
    let pid = child.id();
    let pidfd = sophia_linux_peer::child_exit_handle(pid).map_err(|error| {
        let _ = child.kill();
        let _ = child.wait();
        failed(error)
    })?;
    Ok(ProtectedProcess {
        child: ProcessHandle::LinuxDirect(child, pidfd),
        inside: None,
        launch_reservation: reservation,
        evidence: ProtectionDomainEvidence {
            backend: domain.backend,
            supervisor_pid: pid,
            peer_pid: pid,
            roles: domain.roles.clone(),
        },
    })
}

#[cfg(all(
    feature = "experimental-linux-shell",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
mod package;

fn restrict(
    command: &mut Command,
    executable: &File,
    profile: sophia_linux_peer::SingleProcess,
) -> Result<(), Error> {
    #[cfg(all(
        feature = "experimental-linux-shell",
        target_arch = "x86_64",
        target_pointer_width = "64"
    ))]
    if matches!(profile, sophia_linux_peer::SingleProcess::Shell { .. })
        && let Some(package) = package::load(executable)?
    {
        // Keep the interpreter's own search paths. No host library fallback.
        command.env_remove("LD_LIBRARY_PATH");
        return package
            .restrict_on_exec(command, executable, profile)
            .map_err(failed);
    }
    // Resolve the ABI interpreter symlink on the host. Accept only its
    // root-owned glibc siblings, irrespective of the distribution layout.
    let interpreter = Path::new("/lib64/ld-linux-x86-64.so.2")
        .canonicalize()
        .map_err(failed)?;
    let loader = image(&interpreter, 0)?;
    let libraries = profile
        .libraries()
        .iter()
        .map(|name| image(&interpreter.with_file_name(name), 0))
        .collect::<Result<Vec<_>, _>>()?;
    // These names resolve only after the private root has been installed.
    sophia_linux_peer::restrict_single_process_on_exec(
        command, executable, &loader, &libraries, profile,
    )
    .map_err(failed)
}

#[cfg(feature = "experimental-linux-services")]
mod provider;
#[cfg(feature = "experimental-linux-services")]
pub(super) use provider::provider;

#[cfg(feature = "experimental-linux-wm")]
impl ProtectionDomainSpec {
    /// Opt-in, direct Linux WM. The executable is its only path grant.
    pub fn linux_wm_probe() -> Self {
        use super::{BTreeSet, ProtectionBackendKind, ProtectionDomainRole};
        Self::new(
            ProtectionBackendKind::LinuxWmProbe,
            BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
        )
    }
}

#[cfg(feature = "experimental-linux-lock")]
mod lock;
#[cfg(feature = "experimental-linux-broker")]
mod named;
#[cfg(feature = "experimental-linux-lock")]
pub(super) use lock::lock;
#[cfg(feature = "experimental-linux-broker")]
pub(super) use named::broker;
#[cfg(feature = "experimental-linux-output")]
pub(super) use named::output;

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-shell"
))]
mod shell;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-shell"
))]
pub(super) use shell::shell;
