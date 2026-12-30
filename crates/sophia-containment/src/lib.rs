//! Host-independent constraints on a protected launch. Validation checks
//! the request only. The supervisor must obtain enforcement from the host.
//! These checks neither open resources nor grant any role or 9P access.
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ProtectionDomainRole {
    SpatialPolicy,
    MetadataShell,
    MetadataBroker,
    PortalBroker,
    ApplicationFrontend,
    OutputAuthority,
    LockProvider,
    /// An ordinary X application confined to one client group. Never shares
    /// a domain with another role, and no supervised process kind requires
    /// it, so a supervised role can neither be launched into an application
    /// domain nor carry one.
    ConfinedXApplication,
    /// Custody for a recipe client, not a shell, broker or frontend role.
    /// In a domain this requires confinement; the explicit host-client path
    /// uses this custody role without claiming protection evidence.
    NamespaceClient,
    /// Publishes one host service and holds no other authority.
    ServiceProvider,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionNetworkAccess {
    Denied,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionPathAccess {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProtectionDomainSpecError {
    NoRoles,
    ForbiddenRoleComposition {
        spatial_policy: ProtectionDomainRole,
        conflicting: ProtectionDomainRole,
    },
    /// A role that must be alone in its domain was composed with another.
    ExclusiveRole {
        exclusive: ProtectionDomainRole,
        conflicting: ProtectionDomainRole,
    },
    RelativePath(PathBuf),
    NonNormalizedPath(PathBuf),
    RootBinding(PathBuf),
    OverlappingDestination {
        existing: PathBuf,
        requested: PathBuf,
    },
    InvalidDeviceSource(PathBuf),
    InvalidDeviceDestination(PathBuf),
    UnsupportedInheritedFd(i32),
    FilesystemMaterialization(String),
}

impl fmt::Display for ProtectionDomainSpecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ProtectionDomainSpecError {}

/// Reject empty domains and roles which must never share a process.
pub fn validate_role_composition(
    roles: &BTreeSet<ProtectionDomainRole>,
) -> Result<(), ProtectionDomainSpecError> {
    if roles.is_empty() {
        return Err(ProtectionDomainSpecError::NoRoles);
    }
    for exclusive in [
        ProtectionDomainRole::ConfinedXApplication,
        ProtectionDomainRole::NamespaceClient,
        ProtectionDomainRole::ServiceProvider,
    ] {
        if roles.contains(&exclusive)
            && let Some(conflicting) = roles.iter().copied().find(|role| *role != exclusive)
        {
            return Err(ProtectionDomainSpecError::ExclusiveRole {
                exclusive,
                conflicting,
            });
        }
    }
    if roles.contains(&ProtectionDomainRole::SpatialPolicy) {
        for conflicting in [
            ProtectionDomainRole::MetadataShell,
            ProtectionDomainRole::MetadataBroker,
            ProtectionDomainRole::PortalBroker,
            ProtectionDomainRole::ApplicationFrontend,
        ] {
            if roles.contains(&conflicting) {
                return Err(ProtectionDomainSpecError::ForbiddenRoleComposition {
                    spatial_policy: ProtectionDomainRole::SpatialPolicy,
                    conflicting,
                });
            }
        }
    }
    Ok(())
}

/// Check a binding name lexically. The host must still verify its target.
pub fn validate_binding_path(path: &Path) -> Result<(), ProtectionDomainSpecError> {
    if !path.is_absolute() {
        return Err(ProtectionDomainSpecError::RelativePath(path.to_path_buf()));
    }
    if path == Path::new("/") {
        return Err(ProtectionDomainSpecError::RootBinding(path.to_path_buf()));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(ProtectionDomainSpecError::NonNormalizedPath(
            path.to_path_buf(),
        ));
    }
    Ok(())
}

/// Check both directions so a grant cannot shadow an existing subtree.
pub fn paths_overlap(first: &Path, second: &Path) -> bool {
    first.starts_with(second) || second.starts_with(first)
}
