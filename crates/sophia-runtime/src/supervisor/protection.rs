use super::inside_process::{InsideProcess, hold_started};
use super::*;
pub use sophia_containment::{
    ProtectionDomainRole, ProtectionDomainSpecError, ProtectionNetworkAccess, ProtectionPathAccess,
};
use sophia_containment::{paths_overlap, validate_binding_path, validate_role_composition};

use std::collections::BTreeSet;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

mod backend;
#[cfg(all(
    target_os = "linux",
    any(
        feature = "experimental-linux-wm",
        feature = "experimental-linux-services"
    )
))]
mod linux;
mod namespace;
pub use backend::{ProtectionBackendKind, ProtectionDomainEvidence};
mod owned_filesystem;
#[cfg(target_os = "linux")]
pub mod power_supply;
#[cfg(all(
    target_os = "linux",
    any(feature = "test-support", feature = "experimental-linux-wm")
))]
mod private_role;
use owned_filesystem::OwnedProtectionFilesystem;
pub use owned_filesystem::{ProtectionFilesystemEntry, ProtectionFilesystemManifest};

pub const DEFAULT_BUBBLEWRAP_PATH: &str = "/usr/bin/bwrap";
/// Stable local hostname used by protected applications and their Xauthority records.
pub const PROTECTION_DOMAIN_HOSTNAME: &str = "sophia-domain";
const NAMESPACE_STARTUP_TIMEOUT: Duration = Duration::from_secs(5);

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
    /// The launcher checks it again when pinning the file. The child verifies the
    /// detached mount against the same identity before exposing the device.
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
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-linux-shell"
    ))]
    shell: Option<super::linux_shell::Files>,
}

impl ProtectionDomainSpec {
    pub fn linux_namespace(
        roles: impl IntoIterator<Item = ProtectionDomainRole>,
    ) -> Result<Self, ProtectionDomainSpecError> {
        let roles = roles.into_iter().collect::<BTreeSet<_>>();
        validate_role_composition(&roles)?;
        Ok(Self::new(ProtectionBackendKind::LinuxNamespace, roles))
    }

    // Removed along with the remaining constructor callers during the migration.
    pub fn bubblewrap(
        roles: impl IntoIterator<Item = ProtectionDomainRole>,
    ) -> Result<Self, ProtectionDomainSpecError> {
        Self::linux_namespace(roles)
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
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-linux-shell"
            ))]
            shell: None,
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
    if domain.backend != ProtectionBackendKind::LinuxNamespace {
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
            || key == crate::supervisor::SERVICE_FD_ENV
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
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-linux-shell"
    ))]
    if domain.backend == ProtectionBackendKind::LinuxShell {
        return linux::shell(
            process,
            launch,
            domain,
            channel,
            exec_gate,
            stderr.is_some() || pipes.is_some(),
        );
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-broker"))]
    if matches!(
        domain.backend,
        ProtectionBackendKind::LinuxMetadataBroker { .. }
    ) {
        let extra = channel.is_some() || stderr.is_some() || pipes.is_some() || exec_gate.is_some();
        return linux::broker(process, launch, domain, extra);
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-lock"))]
    if matches!(
        domain.backend,
        ProtectionBackendKind::LinuxLockProvider { .. }
    ) {
        return linux::lock(
            process,
            launch,
            domain,
            channel,
            stderr.is_some() || pipes.is_some() || exec_gate.is_some(),
        );
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-output"))]
    if matches!(
        domain.backend,
        ProtectionBackendKind::LinuxOutputAuthority { .. }
    ) {
        return linux::output(
            process,
            launch,
            domain,
            channel,
            stderr.is_some() || pipes.is_some() || exec_gate.is_some(),
        );
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
    if matches!(domain.backend, ProtectionBackendKind::LinuxProvider(_))
        || channel
            .as_ref()
            .is_some_and(|channel| channel.provider.is_some())
    {
        return linux::provider(
            process,
            launch,
            domain,
            channel,
            stderr.is_some() || pipes.is_some() || exec_gate.is_some(),
        );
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
            private_role::validate_private_wm(
                process,
                launch,
                domain,
                extra.is_some() || stderr.is_some() || pipes.is_some() || exec_gate.is_some(),
            )?;
            #[cfg(feature = "experimental-linux-wm")]
            if domain.backend == ProtectionBackendKind::LinuxWmProbe {
                return linux::spawn(
                    Path::new(&launch.program),
                    channel.child,
                    stream,
                    channel.reservation,
                    domain,
                    sophia_linux_peer::SingleProcess::WindowManager,
                    None,
                );
            }
            configured = configured.env("PROBE_ROLE_FD", stream.as_raw_fd().to_string());
            Some(stream.into())
        } else {
            extra
        };
        let mut command = namespace_command(&configured, domain, |command| {
            if let Some(gate) = exec_gate {
                gate.install(command);
            }
        })?;
        sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), extra)
            .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
        command
    } else {
        namespace_command(launch, domain, |command| {
            if let Some(gate) = exec_gate {
                gate.install(command);
            }
        })?
    };
    if let Some(stderr) = stderr {
        command.stderr(Stdio::from(stderr));
    }
    if let Some([stdin, stdout]) = pipes {
        command.stdin(stdin).stdout(stdout).stderr(Stdio::null());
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
            backend: ProtectionBackendKind::LinuxNamespace,
            supervisor_pid,
            peer_pid,
            roles: domain.roles.clone(),
        },
    })
}

pub(crate) fn namespace_command(
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    prepare_host: impl FnOnce(&mut Command),
) -> Result<Command, ProtectionDomainLaunchError> {
    if domain.bubblewrap != Path::new(DEFAULT_BUBBLEWRAP_PATH) {
        return Err(ProtectionDomainLaunchError::InvalidBubblewrap(
            domain.bubblewrap.clone(),
        ));
    }
    namespace::command(launch, domain, prepare_host)
}

pub(crate) use namespace_command as bubblewrap_command;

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

pub(super) fn wait_for_namespace_peer(
    child: &mut Child,
    supervisor_pid: u32,
) -> Result<u32, ProtectionDomainLaunchError> {
    let children = PathBuf::from(format!(
        "/proc/{supervisor_pid}/task/{supervisor_pid}/children"
    ));
    let deadline = std::time::Instant::now() + NAMESPACE_STARTUP_TIMEOUT;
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

#[path = "../../tests/support/protection_store.rs"]
mod protection_store;

#[path = "../../tests/support/protection_command.rs"]
mod protection_command;
