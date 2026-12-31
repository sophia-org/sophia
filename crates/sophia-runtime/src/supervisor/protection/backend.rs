//! Backend and process identity carried by a supervised launch.
use super::{BTreeSet, ProtectionDomainRole};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionBackendKind {
    LinuxNamespace,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-linux-shell"
    ))]
    LinuxShell,
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    LinuxWmProbe,
    #[cfg(all(target_os = "linux", feature = "experimental-linux-broker"))]
    LinuxMetadataBroker {
        device: u64,
        inode: u64,
    },
    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
    LinuxProvider(sophia_protocol::service_files::ServiceId),
    #[cfg(all(target_os = "linux", feature = "experimental-linux-lock"))]
    LinuxLockProvider {
        directory: (u64, u64),
        socket: (u64, u64),
        config: Option<(u64, u64)>,
    },
    #[cfg(all(target_os = "linux", feature = "experimental-linux-output"))]
    LinuxOutputAuthority {
        device: u64,
        inode: u64,
    },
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
