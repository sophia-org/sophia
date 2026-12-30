use super::inside_process::{InsideProcess, hold_started};
use super::*;
pub use sophia_containment::{
    ProtectionDomainRole, ProtectionDomainSpecError, ProtectionNetworkAccess, ProtectionPathAccess,
};
use sophia_containment::{paths_overlap, validate_binding_path, validate_role_composition};

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
mod linux_wm;
mod owned_filesystem;
use owned_filesystem::OwnedProtectionFilesystem;
pub use owned_filesystem::{ProtectionFilesystemEntry, ProtectionFilesystemManifest};

pub const DEFAULT_BUBBLEWRAP_PATH: &str = "/usr/bin/bwrap";
/// Stable local hostname used by protected applications and their Xauthority records.
pub const PROTECTION_DOMAIN_HOSTNAME: &str = "sophia-domain";
/// A host's Nix store. Programs built there load their interpreter and
/// libraries from it, so every domain sees it read-only when it exists.
const NIX_STORE: &str = "/nix/store";
const BUBBLEWRAP_STARTUP_TIMEOUT: Duration = Duration::from_secs(5);
const MINIMUM_BUBBLEWRAP_VERSION: (u32, u32, u32) = (0, 11, 2);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionPath {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub access: ProtectionPathAccess,
    _owner: Option<Arc<OwnedProtectionFilesystem>>,
}

/// One required character device exposed at a fixed path in a private `/dev`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionDevice {
    pub source: PathBuf,
    pub destination: PathBuf,
    identity: Option<ProtectionDeviceIdentity>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionDeviceIdentity {
    filesystem_device: u64,
    inode: u64,
    device_number: u64,
}

impl ProtectionDeviceIdentity {
    /// Preserve a previously validated character-device identity across the
    /// handoff into the generic protection launcher.
    pub const fn new(filesystem_device: u64, inode: u64, device_number: u64) -> Self {
        Self {
            filesystem_device,
            inode,
            device_number,
        }
    }
}

impl ProtectionDevice {
    pub fn required_at(source: impl Into<PathBuf>, destination: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            identity: None,
        }
    }

    /// Require `source` to retain an identity validated by its policy owner.
    ///
    /// The launcher checks it again immediately before spawning Bubblewrap.
    /// This narrows startup replacement races but does not claim atomic device
    /// pinning across Bubblewrap's later pathname resolution.
    pub fn required_at_exact(
        source: impl Into<PathBuf>,
        destination: impl Into<PathBuf>,
        identity: ProtectionDeviceIdentity,
    ) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            identity: Some(identity),
        }
    }
}

impl ProtectionPath {
    pub fn read_only(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            source: path.clone(),
            destination: path,
            access: ProtectionPathAccess::ReadOnly,
            _owner: None,
        }
    }

    pub fn read_write(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            source: path.clone(),
            destination: path,
            access: ProtectionPathAccess::ReadWrite,
            _owner: None,
        }
    }

    pub fn read_write_at(source: impl Into<PathBuf>, destination: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            access: ProtectionPathAccess::ReadWrite,
            _owner: None,
        }
    }

    pub fn read_only_at(source: impl Into<PathBuf>, destination: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            access: ProtectionPathAccess::ReadOnly,
            _owner: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionDomainSpec {
    pub(super) backend: ProtectionBackendKind,
    roles: BTreeSet<ProtectionDomainRole>,
    paths: Vec<ProtectionPath>,
    devices: Vec<ProtectionDevice>,
    inherited_fds: BTreeSet<i32>,
    network: ProtectionNetworkAccess,
    bubblewrap: PathBuf,
}

impl ProtectionDomainSpec {
    pub fn bubblewrap(
        roles: impl IntoIterator<Item = ProtectionDomainRole>,
    ) -> Result<Self, ProtectionDomainSpecError> {
        let roles = roles.into_iter().collect::<BTreeSet<_>>();
        validate_role_composition(&roles)?;
        Ok(Self::new(ProtectionBackendKind::Bubblewrap, roles))
    }

    /// Opt-in, direct Linux WM. The executable is its only path grant.
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    pub fn linux_wm_probe() -> Self {
        Self::new(
            ProtectionBackendKind::LinuxWmProbe,
            BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
        )
    }

    /// Experimental single-process WM. Grant the candidate and checkpoint
    /// directory explicitly. Named connections also need the socket directory.
    #[cfg(all(target_os = "macos", feature = "experimental-procage-wm"))]
    pub fn procage_wm() -> Self {
        Self::new(
            ProtectionBackendKind::ProcageWm,
            BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
        )
    }

    /// One provider, one inherited role stream and the launch relay. No paths.
    #[cfg(all(target_os = "macos", feature = "procage-headless"))]
    pub fn procage_provider() -> Self {
        Self::procage_service(sophia_protocol::service_files::ServiceId::System)
    }

    /// The Session owner selects the service before the provider starts.
    #[cfg(all(target_os = "macos", feature = "procage-headless"))]
    pub fn procage_service(service: sophia_protocol::service_files::ServiceId) -> Self {
        Self::new(
            ProtectionBackendKind::ProcageProvider(service),
            BTreeSet::from([ProtectionDomainRole::ServiceProvider]),
        )
    }

    /// Private WM fixture. The launch carries no host path grants.
    #[cfg(all(target_os = "macos", feature = "experimental-private-wm-test"))]
    pub fn procage_wm_probe() -> Self {
        Self::new(
            ProtectionBackendKind::ProcageWmProbe,
            BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
        )
    }

    /// Test one shell launch with a private role stream and no path grants.
    #[cfg(all(target_os = "macos", feature = "experimental-private-wm-test"))]
    pub fn procage_shell_probe() -> Self {
        Self::new(
            ProtectionBackendKind::ProcageShellProbe,
            BTreeSet::from([ProtectionDomainRole::MetadataShell]),
        )
    }

    fn new(backend: ProtectionBackendKind, roles: BTreeSet<ProtectionDomainRole>) -> Self {
        Self {
            backend,
            roles,
            paths: Vec::new(),
            devices: Vec::new(),
            inherited_fds: [0, 1, 2].into_iter().collect(),
            network: ProtectionNetworkAccess::Denied,
            bubblewrap: PathBuf::from(DEFAULT_BUBBLEWRAP_PATH),
        }
    }

    pub fn path(mut self, path: ProtectionPath) -> Result<Self, ProtectionDomainSpecError> {
        validate_binding_path(&path.source)?;
        validate_binding_path(&path.destination)?;
        if let Some(existing) = self
            .paths
            .iter()
            .find(|existing| paths_overlap(&existing.destination, &path.destination))
        {
            return Err(ProtectionDomainSpecError::OverlappingDestination {
                existing: existing.destination.clone(),
                requested: path.destination,
            });
        }
        self.paths.push(path);
        Ok(self)
    }

    /// Materialize and retain a bounded filesystem tree mounted read-only at
    /// `destination` for the lifetime of this protection-domain specification.
    pub fn read_only_filesystem(
        self,
        destination: impl Into<PathBuf>,
        manifest: ProtectionFilesystemManifest,
    ) -> Result<Self, ProtectionDomainSpecError> {
        let owner = Arc::new(
            OwnedProtectionFilesystem::materialize(manifest)
                .map_err(ProtectionDomainSpecError::FilesystemMaterialization)?,
        );
        let path = ProtectionPath {
            source: owner.root().to_path_buf(),
            destination: destination.into(),
            access: ProtectionPathAccess::ReadOnly,
            _owner: Some(owner),
        };
        self.path(path)
    }

    pub fn device(
        mut self,
        mut device: ProtectionDevice,
    ) -> Result<Self, ProtectionDomainSpecError> {
        validate_binding_path(&device.source)?;
        validate_binding_path(&device.destination)?;
        if !device.destination.starts_with("/dev/") || device.destination == Path::new("/dev") {
            return Err(ProtectionDomainSpecError::InvalidDeviceDestination(
                device.destination,
            ));
        }
        let metadata = std::fs::symlink_metadata(&device.source)
            .map_err(|_| ProtectionDomainSpecError::InvalidDeviceSource(device.source.clone()))?;
        if !metadata.file_type().is_char_device() {
            return Err(ProtectionDomainSpecError::InvalidDeviceSource(
                device.source,
            ));
        }
        let observed = ProtectionDeviceIdentity {
            filesystem_device: metadata.dev(),
            inode: metadata.ino(),
            device_number: metadata.rdev(),
        };
        if device
            .identity
            .as_ref()
            .is_some_and(|expected| expected != &observed)
        {
            return Err(ProtectionDomainSpecError::InvalidDeviceSource(
                device.source,
            ));
        }
        device.identity = Some(observed);
        if let Some(existing) = self
            .paths
            .iter()
            .map(|path| &path.destination)
            .chain(self.devices.iter().map(|device| &device.destination))
            .find(|existing| paths_overlap(existing, &device.destination))
        {
            return Err(ProtectionDomainSpecError::OverlappingDestination {
                existing: existing.clone(),
                requested: device.destination,
            });
        }
        self.devices.push(device);
        Ok(self)
    }

    pub fn inherited_fds(
        mut self,
        fds: impl IntoIterator<Item = i32>,
    ) -> Result<Self, ProtectionDomainSpecError> {
        let fds = fds.into_iter().collect::<BTreeSet<_>>();
        if let Some(fd) = fds.iter().find(|fd| !matches!(fd, 0..=2)) {
            return Err(ProtectionDomainSpecError::UnsupportedInheritedFd(*fd));
        }
        self.inherited_fds = fds;
        Ok(self)
    }

    pub fn bubblewrap_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.bubblewrap = path.into();
        self
    }

    pub fn roles(&self) -> &BTreeSet<ProtectionDomainRole> {
        &self.roles
    }

    pub fn paths(&self) -> &[ProtectionPath] {
        &self.paths
    }

    pub fn devices(&self) -> &[ProtectionDevice] {
        &self.devices
    }

    pub const fn network(&self) -> ProtectionNetworkAccess {
        self.network
    }

    pub fn bubblewrap_executable(&self) -> &Path {
        &self.bubblewrap
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionBackendKind {
    Bubblewrap,
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    LinuxWmProbe,
    #[cfg(all(target_os = "macos", feature = "procage-headless"))]
    ProcageProvider(sophia_protocol::service_files::ServiceId),
    #[cfg(all(target_os = "macos", feature = "experimental-procage-wm"))]
    ProcageWm,
    #[cfg(all(target_os = "macos", feature = "experimental-private-wm-test"))]
    ProcageShellProbe,
    #[cfg(all(target_os = "macos", feature = "experimental-private-wm-test"))]
    ProcageWmProbe,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionDomainEvidence {
    pub backend: ProtectionBackendKind,
    pub supervisor_pid: u32,
    pub peer_pid: u32,
    pub roles: BTreeSet<ProtectionDomainRole>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProtectionDomainLaunchError {
    ReservedEnvironment,
    RoleMismatch {
        process: SupervisedProcessKind,
        required: ProtectionDomainRole,
    },
    InvalidExecutable(PathBuf),
    InvalidWorkingDirectory(PathBuf),
    InvalidBubblewrap(PathBuf),
    InvalidBinding(PathBuf),
    Spawn(String),
    StartupTimedOut,
    ExitedBeforeReady {
        process: u32,
        status: std::process::ExitStatus,
    },
    InvalidStatus(String),
    UnsupportedVersion(String),
}

impl fmt::Display for ProtectionDomainLaunchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ProtectionDomainLaunchError {}

pub(crate) struct ProtectedProcess {
    pub(super) child: super::process::ProcessHandle,
    /// The program inside, until it has ended.
    pub(super) inside: Option<InsideProcess>,
    pub evidence: ProtectionDomainEvidence,
    pub launch_reservation: Option<LaunchReservation>,
}

pub(crate) fn spawn_protected_with_io(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<LaunchChannel>,
    stderr: Option<std::os::fd::OwnedFd>,
    pipes: Option<[std::os::fd::OwnedFd; 2]>,
    exec_gate: Option<sophia_linux_peer::ExecGateChild>,
) -> Result<ProtectedProcess, ProtectionDomainLaunchError> {
    let required_role = required_role(process);
    if !domain.roles.contains(&required_role) {
        return Err(ProtectionDomainLaunchError::RoleMismatch {
            process,
            required: required_role,
        });
    }
    #[cfg(all(target_os = "macos", feature = "procage-headless"))]
    if domain.backend != ProtectionBackendKind::Bubblewrap {
        if stderr.is_some()
            || pipes.is_some()
            || exec_gate.is_some()
            || domain.bubblewrap != Path::new(DEFAULT_BUBBLEWRAP_PATH)
            || domain.inherited_fds != BTreeSet::from([0, 1, 2])
            || !domain.devices.is_empty()
        {
            return Err(ProtectionDomainLaunchError::Spawn(
                "unsupported Procage launch options".into(),
            ));
        }
        return super::procage_darwin::spawn(launch, domain, channel);
    }
    #[cfg(all(target_os = "macos", feature = "procage-headless"))]
    if channel.as_ref().is_some_and(|c| c.role_stream.is_some()) {
        return Err(ProtectionDomainLaunchError::Spawn(
            "private role stream requires Procage".into(),
        ));
    }
    if launch.environment.iter().any(|(key, _)| {
        key == GRANT_ISSUER_FD_ENV
            || key == LAUNCH_AUTH_FD_ENV
            || key == "SOPHIA_PIXEL_SOURCE_FD"
            || key == "PROBE_ROLE_FD"
            || key == SERVICE_HOST_FD_ENV
    }) {
        return Err(ProtectionDomainLaunchError::ReservedEnvironment);
    }
    if channel
        .as_ref()
        .is_some_and(|channel| channel.companion_count() > 1)
    {
        return Err(ProtectionDomainLaunchError::Spawn(
            "launch channel has multiple companions".into(),
        ));
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    if domain.backend == ProtectionBackendKind::LinuxWmProbe
        && channel.as_ref().is_none_or(|c| c.role_stream.is_none())
    {
        return Err(ProtectionDomainLaunchError::Spawn(
            "private Linux WM requires both streams".into(),
        ));
    }
    let reservation = channel.as_ref().map(LaunchChannel::reservation);
    let mut command = if let Some(channel) = channel {
        use std::os::fd::AsRawFd as _;
        let mut configured = launch
            .clone()
            .env(LAUNCH_AUTH_FD_ENV, channel.child.as_raw_fd().to_string());
        if let Some(issuer) = &channel.issuer {
            if process != SupervisedProcessKind::NamespaceClient {
                return Err(ProtectionDomainLaunchError::RoleMismatch {
                    process,
                    required: ProtectionDomainRole::NamespaceClient,
                });
            }
            configured = configured.env(GRANT_ISSUER_FD_ENV, issuer.as_raw_fd().to_string());
        }
        let extra = channel.issuer;
        // More than one companion was refused above.
        let extra = if let Some(socket) = channel.host_network {
            if process != SupervisedProcessKind::ServiceProvider {
                return Err(ProtectionDomainLaunchError::RoleMismatch {
                    process,
                    required: ProtectionDomainRole::ServiceProvider,
                });
            }
            configured = configured.env(SERVICE_HOST_FD_ENV, socket.as_raw_fd().to_string());
            Some(socket)
        } else {
            extra
        };
        // A source belongs solely to one protected shell. It never has
        // issuer authority or an issuer environment variable.
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer"
        ))]
        let extra = if let Some(source) = channel.panel_source {
            if process != SupervisedProcessKind::Shell || extra.is_some() {
                return Err(ProtectionDomainLaunchError::RoleMismatch {
                    process,
                    required: ProtectionDomainRole::MetadataShell,
                });
            }
            configured = configured.env("SOPHIA_PIXEL_SOURCE_FD", source.as_raw_fd().to_string());
            Some(source)
        } else {
            extra
        };
        #[cfg(all(
            target_os = "linux",
            any(feature = "test-support", feature = "experimental-linux-wm")
        ))]
        let extra = if let Some(stream) = channel.role_stream {
            // Only the private WM control can use the second slot. It cannot
            // combine the stream with an issuer, a socket or a host resource.
            let mut expected = ProtectionDomainSpec::new(
                domain.backend,
                BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
            )
            .path(ProtectionPath::read_only(&launch.program))
            .map_err(|_| {
                ProtectionDomainLaunchError::InvalidBinding(launch.program.clone().into())
            })?;
            // Session selects the trusted wrapper for every Bubblewrap
            // domain. A direct launch must retain the unused default.
            if domain.backend == ProtectionBackendKind::Bubblewrap {
                expected.bubblewrap = domain.bubblewrap.clone();
            }
            if process != SupervisedProcessKind::WindowManager
                || domain != &expected
                || extra.is_some()
                || !launch.args.is_empty()
                || !launch.environment.is_empty()
                || !launch.removed_environment.is_empty()
                || launch.working_directory.is_some()
                || !launch.process_group
                || stderr.is_some()
                || pipes.is_some()
                || exec_gate.is_some()
            {
                return Err(ProtectionDomainLaunchError::Spawn(
                    "expected only the private WM executable and streams".into(),
                ));
            }
            #[cfg(feature = "experimental-linux-wm")]
            if domain.backend == ProtectionBackendKind::LinuxWmProbe {
                return linux_wm::spawn(
                    Path::new(&launch.program),
                    channel.child,
                    stream,
                    channel.reservation,
                    domain,
                );
            }
            configured = configured.env("PROBE_ROLE_FD", stream.as_raw_fd().to_string());
            Some(stream.into())
        } else {
            extra
        };
        let mut command = bubblewrap_command(&configured, domain, prepare_launch_host)?;
        sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), extra)
            .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
        command
    } else {
        bubblewrap_command(launch, domain, |_| {})?
    };
    if let Some(stderr) = stderr {
        command.stderr(Stdio::from(stderr));
    }
    if let Some([stdin, stdout]) = pipes {
        command.stdin(stdin).stdout(stdout).stderr(Stdio::null());
    }
    if let Some(gate) = exec_gate {
        gate.install(&mut command);
    }
    let mut child = command
        .spawn()
        .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
    // Releases the parent's captured child endpoint immediately after spawn.
    drop(command);
    let supervisor_pid = child.id();
    let (peer_pid, inside) = hold_started(&mut child)?;
    Ok(ProtectedProcess {
        child: super::process::ProcessHandle::Native(child),
        inside,
        launch_reservation: reservation,
        evidence: ProtectionDomainEvidence {
            backend: ProtectionBackendKind::Bubblewrap,
            supervisor_pid,
            peer_pid,
            roles: domain.roles.clone(),
        },
    })
}

fn prepare_launch_host(command: &mut Command) {
    command.env_clear();
    sophia_linux_peer::cloexec_inherited_fds_on_exec(command);
}

/// The unspawned Bubblewrap command for one domain: every check
/// `spawn_protected_with_io` makes after the role, the argument list, the process
/// group and the stdio nulling. The role check stays with the caller.
/// `prepare_host` applies the caller's launch restrictions to both the
/// version probe and the final command; existing roles leave them unchanged.
pub(crate) fn bubblewrap_command(
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    prepare_host: fn(&mut Command),
) -> Result<Command, ProtectionDomainLaunchError> {
    if domain.backend != ProtectionBackendKind::Bubblewrap {
        return Err(ProtectionDomainLaunchError::Spawn(
            "expected Bubblewrap domain".into(),
        ));
    }
    let program = PathBuf::from(&launch.program);
    if !program.is_absolute() || !program.is_file() {
        return Err(ProtectionDomainLaunchError::InvalidExecutable(program));
    }
    for binding in &domain.paths {
        if !binding.source.exists() {
            return Err(ProtectionDomainLaunchError::InvalidBinding(
                binding.source.clone(),
            ));
        }
    }
    for device in &domain.devices {
        let current = std::fs::symlink_metadata(&device.source).ok();
        let unchanged = current.as_ref().is_some_and(|metadata| {
            metadata.file_type().is_char_device()
                && device.identity.as_ref().is_some_and(|identity| {
                    metadata.dev() == identity.filesystem_device
                        && metadata.ino() == identity.inode
                        && metadata.rdev() == identity.device_number
                })
        });
        if !unchanged {
            return Err(ProtectionDomainLaunchError::InvalidBinding(
                device.source.clone(),
            ));
        }
    }
    // Never a name looked up on PATH: the launcher runs exactly the file the
    // trusted configuration named.
    let bubblewrap = &domain.bubblewrap;
    let executable = std::fs::metadata(bubblewrap)
        .is_ok_and(|metadata| metadata.is_file() && metadata.mode() & 0o111 != 0);
    if !bubblewrap.is_absolute() || !executable {
        return Err(ProtectionDomainLaunchError::InvalidBubblewrap(
            bubblewrap.clone(),
        ));
    }
    let observed_version = bubblewrap_version_prepared(bubblewrap.as_os_str(), prepare_host)?;
    let parsed_version = parse_bubblewrap_version(&observed_version)
        .ok_or_else(|| ProtectionDomainLaunchError::UnsupportedVersion(observed_version.clone()))?;
    if parsed_version < MINIMUM_BUBBLEWRAP_VERSION {
        return Err(ProtectionDomainLaunchError::UnsupportedVersion(
            observed_version,
        ));
    }

    let args = bubblewrap_arguments(launch, domain, &program, visible_store())?;
    let mut command = Command::new(&domain.bubblewrap);
    command.args(args);
    if launch.process_group {
        command.process_group(0);
    }
    if launch.null_stdin || !domain.inherited_fds.contains(&0) {
        command.stdin(Stdio::null());
    }
    if !domain.inherited_fds.contains(&1) {
        command.stdout(Stdio::null());
    }
    if !domain.inherited_fds.contains(&2) {
        command.stderr(Stdio::null());
    }
    prepare_host(&mut command);
    Ok(command)
}

fn required_role(process: SupervisedProcessKind) -> ProtectionDomainRole {
    match process {
        SupervisedProcessKind::ServiceProvider => ProtectionDomainRole::ServiceProvider,
        SupervisedProcessKind::WindowManager => ProtectionDomainRole::SpatialPolicy,
        SupervisedProcessKind::PortalBroker => ProtectionDomainRole::PortalBroker,
        SupervisedProcessKind::MetadataBroker => ProtectionDomainRole::MetadataBroker,
        SupervisedProcessKind::Shell => ProtectionDomainRole::MetadataShell,
        SupervisedProcessKind::OutputAuthority => ProtectionDomainRole::OutputAuthority,
        SupervisedProcessKind::LockProvider => ProtectionDomainRole::LockProvider,
        SupervisedProcessKind::SophiaXAuthority => ProtectionDomainRole::ApplicationFrontend,
        SupervisedProcessKind::NamespaceClient => ProtectionDomainRole::NamespaceClient,
    }
}

/// The bubblewrap flags one network policy requires.
///
/// Kept in this backend rather than on `ProtectionNetworkAccess`, because the
/// policy is backend-neutral by design and `--unshare-net` is a bubblewrap
/// spelling of it. A Landlock-based backend would satisfy the same `Denied` with
/// a handled-access mask instead, and `docs/pnut-evaluation.md` names that as the
/// intended second occupant of this seam.
fn network_arguments(network: ProtectionNetworkAccess) -> Vec<OsString> {
    match network {
        ProtectionNetworkAccess::Denied => vec!["--unshare-net".into()],
    }
}

/// The store to show read-only, when the host has a real one. A symlink is
/// not followed: the binding must name the directory the loader resolves.
fn visible_store() -> Option<&'static Path> {
    let store = Path::new(NIX_STORE);
    std::fs::symlink_metadata(store)
        .is_ok_and(|metadata| metadata.is_dir())
        .then_some(store)
}

// Both layouts stay inside the existing read-only /usr grant. Never copy
// an arbitrary host symlink into the sandbox.
fn lib64_target(link: Option<&Path>) -> &'static str {
    match link {
        Some(path) if path == Path::new("usr/lib64") || path == Path::new("/usr/lib64") => {
            "usr/lib64"
        }
        _ => "usr/lib",
    }
}

fn bubblewrap_arguments(
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    program: &Path,
    store: Option<&Path>,
) -> Result<Vec<OsString>, ProtectionDomainLaunchError> {
    // A working directory names an already visible directory. It never adds
    // a host bind; Bubblewrap refuses an absent path inside the sandbox.
    let working_directory = launch
        .working_directory
        .as_deref()
        .unwrap_or(Path::new("/"));
    if !working_directory.is_absolute()
        || working_directory
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(ProtectionDomainLaunchError::InvalidWorkingDirectory(
            working_directory.into(),
        ));
    }
    // A grant at, above or inside the store would replace or shadow part of
    // it, possibly writable; the store stays exactly the host's, read-only.
    if let Some(store) = store
        && let Some(binding) = domain
            .paths
            .iter()
            .find(|binding| paths_overlap(&binding.destination, store))
    {
        return Err(ProtectionDomainLaunchError::InvalidBinding(
            binding.destination.clone(),
        ));
    }
    let mut args: Vec<OsString> = vec![
        "--unshare-user".into(),
        "--unshare-ipc".into(),
        "--unshare-pid".into(),
    ];
    // In the slot the literal `--unshare-net` used to occupy, so the emitted
    // command line is byte-identical and this change is provably inert. The
    // flag and the field agreed only because the enum has one variant, and
    // nothing made them: a second variant would have been accepted by the
    // builder and dropped here, which is the shape of the fail-open the Pnut
    // audit found -- a network policy whose configuration never reached
    // enforcement. This is the one isolation claim the spec lets a caller
    // state, so it is the one that has to be read back.
    args.extend(network_arguments(domain.network()));
    args.extend([
        "--unshare-uts".into(),
        "--unshare-cgroup".into(),
        "--disable-userns".into(),
        "--assert-userns-disabled".into(),
        "--new-session".into(),
        "--die-with-parent".into(),
        "--as-pid-1".into(),
        "--cap-drop".into(),
        "ALL".into(),
        "--hostname".into(),
        PROTECTION_DOMAIN_HOSTNAME.into(),
        "--clearenv".into(),
        "--ro-bind".into(),
        "/usr".into(),
        "/usr".into(),
        "--symlink".into(),
        "usr/bin".into(),
        "/bin".into(),
        "--symlink".into(),
        "usr/lib".into(),
        "/lib".into(),
        "--symlink".into(),
        lib64_target(std::fs::read_link("/lib64").ok().as_deref()).into(),
        "/lib64".into(),
        "--dir".into(),
        "/etc".into(),
        "--ro-bind".into(),
        "/etc/ld.so.cache".into(),
        "/etc/ld.so.cache".into(),
        "--proc".into(),
        "/proc".into(),
        "--dev".into(),
        "/dev".into(),
        "--tmpfs".into(),
        "/tmp".into(),
        "--dir".into(),
        "/run".into(),
        "--dir".into(),
        "/home".into(),
    ]);

    let mut created = BTreeSet::new();
    created.extend([
        PathBuf::from("/etc"),
        PathBuf::from("/run"),
        PathBuf::from("/home"),
    ]);
    if let Some(store) = store {
        append_parent_directories(&mut args, &mut created, store, false)?;
        args.extend(["--ro-bind".into(), store.into(), store.into()]);
    }
    if !program.starts_with("/usr/") && !store.is_some_and(|store| program.starts_with(store)) {
        append_parent_directories(&mut args, &mut created, program, true)?;
        args.extend(["--ro-bind".into(), program.into(), program.into()]);
    }
    for binding in &domain.paths {
        append_parent_directories(
            &mut args,
            &mut created,
            &binding.destination,
            binding.source.is_file(),
        )?;
        let option = match binding.access {
            ProtectionPathAccess::ReadOnly => "--ro-bind",
            ProtectionPathAccess::ReadWrite => "--bind",
        };
        args.extend([
            option.into(),
            binding.source.as_os_str().to_owned(),
            binding.destination.as_os_str().to_owned(),
        ]);
    }
    for device in &domain.devices {
        append_parent_directories(&mut args, &mut created, &device.destination, true)?;
        args.extend([
            "--dev-bind".into(),
            device.source.as_os_str().to_owned(),
            device.destination.as_os_str().to_owned(),
        ]);
    }
    for (key, value) in &launch.environment {
        if !launch.removed_environment.contains(key) {
            args.extend(["--setenv".into(), key.clone(), value.clone()]);
        }
    }
    args.extend(["--setenv".into(), "PATH".into(), "/usr/bin".into()]);
    for key in &launch.removed_environment {
        args.extend(["--unsetenv".into(), key.clone()]);
    }
    args.extend([
        "--chdir".into(),
        working_directory.as_os_str().to_owned(),
        "--".into(),
        program.as_os_str().to_owned(),
    ]);
    args.extend(launch.args.iter().cloned());
    Ok(args)
}

fn append_parent_directories(
    args: &mut Vec<OsString>,
    created: &mut BTreeSet<PathBuf>,
    destination: &Path,
    destination_is_file: bool,
) -> Result<(), ProtectionDomainLaunchError> {
    if !destination.is_absolute() || destination == Path::new("/") {
        return Err(ProtectionDomainLaunchError::InvalidBinding(
            destination.to_path_buf(),
        ));
    }
    let parent = if destination_is_file {
        destination.parent()
    } else {
        Some(destination)
    };
    let mut parents = parent
        .into_iter()
        .flat_map(Path::ancestors)
        .filter(|path| *path != Path::new("/"))
        .map(Path::to_path_buf)
        .collect::<Vec<_>>();
    parents.reverse();
    for parent in parents {
        if created.insert(parent.clone()) {
            args.extend(["--dir".into(), parent.into_os_string()]);
        }
    }
    Ok(())
}

pub(super) fn wait_for_bubblewrap_peer(
    child: &mut Child,
    supervisor_pid: u32,
) -> Result<u32, ProtectionDomainLaunchError> {
    let children = PathBuf::from(format!(
        "/proc/{supervisor_pid}/task/{supervisor_pid}/children"
    ));
    let deadline = std::time::Instant::now() + BUBBLEWRAP_STARTUP_TIMEOUT;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?
        {
            return Err(ProtectionDomainLaunchError::ExitedBeforeReady {
                process: supervisor_pid,
                status,
            });
        }
        if let Ok(value) = std::fs::read_to_string(&children)
            && let Some(pid) = parse_single_child_pid(&value)
        {
            return Ok(pid);
        }
        if std::time::Instant::now() >= deadline {
            return Err(ProtectionDomainLaunchError::StartupTimedOut);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn parse_single_child_pid(value: &str) -> Option<u32> {
    let mut children = value.split_ascii_whitespace();
    let pid = children.next()?.parse::<u32>().ok()?;
    if pid == 0 || children.next().is_some() {
        return None;
    }
    Some(pid)
}

pub fn bubblewrap_version(path: impl AsRef<OsStr>) -> Result<String, ProtectionDomainLaunchError> {
    bubblewrap_version_prepared(path.as_ref(), |_| {})
}

fn bubblewrap_version_prepared(
    path: &OsStr,
    prepare_host: fn(&mut Command),
) -> Result<String, ProtectionDomainLaunchError> {
    let mut command = Command::new(path);
    command.arg("--version");
    prepare_host(&mut command);
    let output = command
        .output()
        .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
    if !output.status.success() {
        return Err(ProtectionDomainLaunchError::Spawn(
            "bubblewrap --version failed".to_owned(),
        ));
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_owned())
        .map_err(|error| ProtectionDomainLaunchError::InvalidStatus(error.to_string()))
}

fn parse_bubblewrap_version(value: &str) -> Option<(u32, u32, u32)> {
    let version = value.strip_prefix("bubblewrap ")?.trim();
    let mut components = version.split('.');
    let major = components.next()?.parse().ok()?;
    let minor = components.next()?.parse().ok()?;
    let patch = components.next()?.parse().ok()?;
    if components.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[path = "../../tests/support/protection_store.rs"]
mod protection_store;

#[path = "../../tests/support/protection_command.rs"]
mod protection_command;
