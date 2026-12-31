//! The command that launches one X application into one confined client group.
//!
//! The caller owns the unspawned command, its child and the wait for exit.
//! Supervised namespace clients use the same X grants and keep the monitor
//! and authenticated peer identities separately.
//!
//! The native Linux domain exposes the group's socket directory and session
//! cookie at fixed read-only paths. It can also expose the system font
//! settings and cache. The application gets private namespaces and no host
//! home, runtime directory, control or inspection socket. Only stdio survives
//! exec. Check each grant before giving it to the namespace launcher.

use super::protection::namespace_command;
use super::{
    ProcessLaunchSpec, ProtectionDomainLaunchError, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionDomainSpecError, ProtectionPath,
};

use std::ffi::OsString;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

/// Where the group's socket directory appears inside the sandbox.
pub const CONFINED_X_SOCKET_DIRECTORY: &str = "/tmp/.X11-unix";
/// Where the session cookie file appears inside the sandbox.
pub const CONFINED_X_AUTHORITY_FILE: &str = "/run/sophia-x/Xauthority";

/// Without them each GTK or Qt program reads every installed font at its start,
/// which can take more than a minute.
const FONT_DIRECTORIES: [&str; 2] = ["/etc/fonts", "/var/cache/fontconfig"];

/// One confined X launch, as the caller resolved it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfinedXApplicationLaunch {
    /// Absolute path of the application, as for every protected launch.
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    /// The group directory, holding exactly the socket `X<display_number>`.
    pub group_directory: PathBuf,
    /// The session cookie file. Only this file is bound, never its directory.
    pub cookie_file: PathBuf,
    pub display_number: u32,
}

/// Why a confined launch was refused before any process existed.
#[derive(Debug)]
pub enum ConfinedXApplicationError {
    GroupDirectory {
        path: PathBuf,
        fault: ConfinedXPathFault,
    },
    CookieFile {
        path: PathBuf,
        fault: ConfinedXPathFault,
    },
    Domain(ProtectionDomainSpecError),
    Launch(ProtectionDomainLaunchError),
}

/// What was wrong with a path the launch would have bound.
#[derive(Debug)]
pub enum ConfinedXPathFault {
    Relative,
    Unreadable(std::io::Error),
    /// Refused, never followed.
    SymbolicLink,
    NotADirectory,
    NotARegularFile,
    /// Owned by another user.
    Foreign(u32),
    /// Group or other have permissions that they must not have.
    Reachable(u32),
    /// The group directory holds an entry other than its socket.
    Occupied(OsString),
    /// The group directory does not hold its socket.
    MissingSocket,
    /// The entry named `X<n>` is not a socket.
    NotASocket,
}

impl core::fmt::Display for ConfinedXApplicationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::GroupDirectory { path, fault } => {
                write!(formatter, "group directory {}: {fault:?}", path.display())
            }
            Self::CookieFile { path, fault } => {
                write!(formatter, "cookie file {}: {fault:?}", path.display())
            }
            Self::Domain(error) => write!(formatter, "confined domain: {error}"),
            Self::Launch(error) => write!(formatter, "confined launch: {error}"),
        }
    }
}

impl std::error::Error for ConfinedXApplicationError {}

impl ConfinedXApplicationLaunch {
    /// Validate the grants and prepare a confined application.
    ///
    /// The application receives PATH, DISPLAY, XAUTHORITY and PWD. The
    /// caller may redirect stdio and set a process group, and must keep
    /// other descriptors private. Spawn from a thread that lives at least
    /// as long as the application.
    pub fn command(&self) -> Result<Command, ConfinedXApplicationError> {
        let launch = self.spec_for_role(ProtectionDomainRole::ConfinedXApplication)?;
        namespace_command(
            &launch,
            launch.protection_domain.as_ref().expect("confined domain"),
            |_| {},
        )
        .map_err(ConfinedXApplicationError::Launch)
    }

    /// The same X group and cookie grants, owned by the authenticated namespace
    /// supervisor. This does not spawn, register or approve a client.
    pub fn namespace_client_spec(&self) -> Result<ProcessLaunchSpec, ConfinedXApplicationError> {
        self.spec_for_role(ProtectionDomainRole::NamespaceClient)
    }

    fn spec_for_role(
        &self,
        role: ProtectionDomainRole,
    ) -> Result<ProcessLaunchSpec, ConfinedXApplicationError> {
        check_group_directory(&self.group_directory, self.display_number).map_err(|fault| {
            ConfinedXApplicationError::GroupDirectory {
                path: self.group_directory.clone(),
                fault,
            }
        })?;
        check_cookie_file(&self.cookie_file).map_err(|fault| {
            ConfinedXApplicationError::CookieFile {
                path: self.cookie_file.clone(),
                fault,
            }
        })?;
        let domain = ProtectionDomainSpec::linux_namespace([role])
            .and_then(|domain| {
                domain.path(ProtectionPath::read_only_at(
                    &self.group_directory,
                    CONFINED_X_SOCKET_DIRECTORY,
                ))
            })
            .and_then(|domain| {
                domain.path(ProtectionPath::read_only_at(
                    &self.cookie_file,
                    CONFINED_X_AUTHORITY_FILE,
                ))
            })
            .map_err(ConfinedXApplicationError::Domain)?;
        let domain = font_directories()
            .into_iter()
            .try_fold(domain, |domain, path| {
                domain.path(ProtectionPath::read_only(path))
            })
            .map_err(ConfinedXApplicationError::Domain)?;
        let launch = self
            .args
            .iter()
            .fold(ProcessLaunchSpec::new(&self.executable), |launch, arg| {
                launch.arg(arg.clone())
            })
            .env("DISPLAY", format!(":{}", self.display_number))
            .env("XAUTHORITY", CONFINED_X_AUTHORITY_FILE);
        Ok(launch.protection_domain(domain))
    }
}

/// Those that may be shown. The others are named once in the log.
fn font_directories() -> Vec<&'static str> {
    static TOLD: [Once; 2] = [const { Once::new() }; 2];
    let mut shown = Vec::new();
    for (path, told) in FONT_DIRECTORIES.into_iter().zip(&TOLD) {
        match check_system_directory(Path::new(path), 0) {
            Ok(()) => shown.push(path),
            Err(fault) => told.call_once(|| {
                tracing::warn!(
                    path,
                    ?fault,
                    "confined X programs do not get this directory"
                );
            }),
        }
    }
    shown
}

/// A real directory of `owner` that nobody else may write.
pub fn check_system_directory(path: &Path, owner: u32) -> Result<(), ConfinedXPathFault> {
    let metadata = std::fs::symlink_metadata(path).map_err(ConfinedXPathFault::Unreadable)?;
    if metadata.file_type().is_symlink() {
        return Err(ConfinedXPathFault::SymbolicLink);
    }
    if !metadata.is_dir() {
        return Err(ConfinedXPathFault::NotADirectory);
    }
    if metadata.uid() != owner {
        return Err(ConfinedXPathFault::Foreign(metadata.uid()));
    }
    let mode = metadata.permissions().mode() & 0o777;
    if mode & 0o022 != 0 {
        return Err(ConfinedXPathFault::Reachable(mode));
    }
    Ok(())
}

/// Owner-only, ours, a real directory, and holding exactly its socket: the
/// directory is mounted whole, so whatever else is in it is mounted too.
fn check_group_directory(path: &Path, display_number: u32) -> Result<(), ConfinedXPathFault> {
    check_owned(path, true)?;
    let socket = OsString::from(format!("X{display_number}"));
    let mut found = false;
    for entry in std::fs::read_dir(path).map_err(ConfinedXPathFault::Unreadable)? {
        let entry = entry.map_err(ConfinedXPathFault::Unreadable)?;
        if entry.file_name() != socket {
            return Err(ConfinedXPathFault::Occupied(entry.file_name()));
        }
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(ConfinedXPathFault::Unreadable)?;
        if metadata.file_type().is_symlink() {
            return Err(ConfinedXPathFault::SymbolicLink);
        }
        if !metadata.file_type().is_socket() {
            return Err(ConfinedXPathFault::NotASocket);
        }
        found = true;
    }
    if !found {
        return Err(ConfinedXPathFault::MissingSocket);
    }
    Ok(())
}

fn check_cookie_file(path: &Path) -> Result<(), ConfinedXPathFault> {
    check_owned(path, false)
}

fn check_owned(path: &Path, directory: bool) -> Result<(), ConfinedXPathFault> {
    if !path.is_absolute() {
        return Err(ConfinedXPathFault::Relative);
    }
    let metadata = std::fs::symlink_metadata(path).map_err(ConfinedXPathFault::Unreadable)?;
    let kind = metadata.file_type();
    if kind.is_symlink() {
        return Err(ConfinedXPathFault::SymbolicLink);
    }
    if directory && !kind.is_dir() {
        return Err(ConfinedXPathFault::NotADirectory);
    }
    if !directory && !kind.is_file() {
        return Err(ConfinedXPathFault::NotARegularFile);
    }
    let owner = metadata.uid();
    if owner != rustix::process::geteuid().as_raw() {
        return Err(ConfinedXPathFault::Foreign(owner));
    }
    let mode = metadata.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(ConfinedXPathFault::Reachable(mode));
    }
    Ok(())
}
