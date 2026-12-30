//! Peer admission and exclusive role custody, independent of stream framing.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{ProtectionDomainEvidence, ProtectionDomainRole};

/// One exclusive policy role, and therefore one interface family.
///
/// Role admission identifies an authority before any wire negotiation. The
/// Unix stream may carry 9P or a legacy protocol; message bytes never grant a
/// different role. Each authority has a separate endpoint and protection grant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyRole {
    /// `sophia_wm_v1`, the spatial-policy family.
    Wm,
    /// `sophia_shell_v1`, the metadata-bearing shell family.
    Shell,
    /// The metadata broker family.
    ///
    /// A separate role rather than a message inside another family, because the
    /// broker is a separate authority with its own disclosure budget: it publishes
    /// rules to authorities and descriptors to Engine, and neither of those is
    /// spatial policy. Sharing the WM socket would also give a broker peer the WM's
    /// admission, which is exactly the conflation the role split exists to prevent.
    Broker,
    /// The exclusive output file authority, assigned to its own protected
    /// supervised process. WM and shell assignment confer no output grant.
    Output,
    /// The session lock provider (`sophia_lock_fs_v1`): it renders what a
    /// locked session shows and holds no other authority. It cannot enter,
    /// leave or delay the lock, and never sees the secret.
    Lock,
    /// A host service provider (`sophia_service_fs_v1`): it publishes the one
    /// service Session assigned and reads nothing back but demand.
    ServiceProvider,
    /// A reader of host services, held by a shell component beside its shell
    /// connection. The shell grant does not imply this one.
    ServiceReader,
}

impl PolicyRole {
    /// The socket file name beneath the session's private runtime directory.
    pub const fn socket_file_name(self) -> &'static str {
        match self {
            Self::Wm => "wm.sock",
            Self::Shell => "shell.sock",
            Self::Broker => "broker.sock",
            Self::Output => "output.sock",
            Self::Lock => "lock.sock",
            Self::ServiceProvider => "service-provider.sock",
            Self::ServiceReader => "service-reader.sock",
        }
    }

    /// The protection-domain role a peer must carry to hold this policy role.
    ///
    /// Total rather than optional, so evidence is checked the same way for every
    /// role and a later role cannot be added without answering the question.
    pub const fn domain_role(self) -> ProtectionDomainRole {
        match self {
            Self::Wm => ProtectionDomainRole::SpatialPolicy,
            Self::Shell => ProtectionDomainRole::MetadataShell,
            Self::Broker => ProtectionDomainRole::MetadataBroker,
            Self::Output => ProtectionDomainRole::OutputAuthority,
            Self::Lock => ProtectionDomainRole::LockProvider,
            Self::ServiceProvider => ProtectionDomainRole::ServiceProvider,
            Self::ServiceReader => ProtectionDomainRole::MetadataShell,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyPeerIdentity {
    pub uid: u32,
    pub pid: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RoleEndpointError {
    PathAlreadyExists,
    Io(String),
    UnauthorizedPeer {
        expected: PolicyPeerIdentity,
        actual: PolicyPeerIdentity,
    },
    PeerAlreadyActive,
    WrongReleasedPeer,
    PeerNotAuthorized,
    AcceptTimedOut,
    /// A metadata-bearing role was offered a peer with no protection domain.
    ProtectionDomainRequired {
        role: PolicyRole,
        required: ProtectionDomainRole,
    },
    /// A protection domain exists but does not carry this endpoint's role.
    ProtectionRoleMissing {
        required: ProtectionDomainRole,
        observed: BTreeSet<ProtectionDomainRole>,
    },
}

impl core::fmt::Display for RoleEndpointError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for RoleEndpointError {}

/// Owner-only, session-hosted listener for one exclusive policy role.
pub struct RoleEndpoint {
    directory: PathBuf,
    socket_path: PathBuf,
    role: PolicyRole,
    listener: UnixListener,
    #[cfg(feature = "experimental-resident-transfer")]
    ordinary: Option<(PathBuf, UnixListener)>,
    expected_uid: u32,
    expected_pid: Option<u32>,
    active_peer: Option<PolicyPeerIdentity>,
}

impl RoleEndpoint {
    /// Binds the owner-only listener for one role beneath a fresh mode-0700
    /// directory. The directory must not already exist, so two roles bind under
    /// separate parents rather than sharing one. No constructor names a PID:
    /// that would be admission on supervision alone.
    fn bind_role_inner(
        directory: impl AsRef<Path>,
        role: PolicyRole,
        expected_uid: u32,
    ) -> Result<Self, RoleEndpointError> {
        let directory = directory.as_ref().to_path_buf();
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(RoleEndpointError::PathAlreadyExists);
            }
            Err(error) => {
                return Err(RoleEndpointError::Io(format!(
                    "create role directory: {error}"
                )));
            }
        }
        if let Err(error) = fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)) {
            let _ = fs::remove_dir(&directory);
            return Err(RoleEndpointError::Io(format!(
                "set role directory permissions: {error}"
            )));
        }
        let socket_path = directory.join(role.socket_file_name());
        let listener = match UnixListener::bind(&socket_path) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = fs::remove_dir(&directory);
                return Err(RoleEndpointError::Io(format!("bind role socket: {error}")));
            }
        };
        if let Err(error) = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&socket_path);
            let _ = fs::remove_dir(&directory);
            return Err(RoleEndpointError::Io(format!(
                "set role socket permissions: {error}"
            )));
        }
        Ok(Self {
            directory,
            socket_path,
            role,
            listener,
            #[cfg(feature = "experimental-resident-transfer")]
            ordinary: None,
            expected_uid,
            expected_pid: None,
            active_peer: None,
        })
    }

    pub fn bind_for_supervised_uid(
        directory: impl AsRef<Path>,
        expected_uid: u32,
    ) -> Result<Self, RoleEndpointError> {
        Self::bind_role_for_supervised_uid(directory, PolicyRole::Wm, expected_uid)
    }

    /// Binds a role whose peer is not known until session supervision spawns it.
    ///
    /// Open to every role, including the metadata-bearing ones: this constructor
    /// names no PID, so it makes no admission claim. The claim is made later, by
    /// whichever `authorize_*` call the role allows.
    pub fn bind_role_for_supervised_uid(
        directory: impl AsRef<Path>,
        role: PolicyRole,
        expected_uid: u32,
    ) -> Result<Self, RoleEndpointError> {
        Self::bind_role_inner(directory, role, expected_uid)
    }

    /// Admits the peer a protection domain actually launched.
    ///
    /// The PID and the domain roles are read from one launch record rather than
    /// correlated by the caller, so a supervisor that spawned the process
    /// unprotected has no evidence to offer and cannot reach this call.
    ///
    /// `ProtectionDomainEvidence` stays a passive record whose fields any caller
    /// can write, so this is a declaration the supervisor makes, not a proof the
    /// endpoint verifies. The boundary it closes is silent omission: building no
    /// domain used to admit anyway. Hand-writing evidence that contradicts the
    /// launch is a visible lie in the source instead.
    pub fn authorize_protected_peer(
        &mut self,
        evidence: &ProtectionDomainEvidence,
    ) -> Result<(), RoleEndpointError> {
        let required = self.role.domain_role();
        if !evidence.roles.contains(&required) {
            return Err(RoleEndpointError::ProtectionRoleMissing {
                required,
                observed: evidence.roles.clone(),
            });
        }
        self.set_expected_pid(evidence.peer_pid)
    }

    fn set_expected_pid(&mut self, pid: u32) -> Result<(), RoleEndpointError> {
        if pid == 0 || self.active_peer.is_some() {
            return Err(RoleEndpointError::PeerNotAuthorized);
        }
        self.expected_pid = Some(pid);
        Ok(())
    }

    pub fn accept_expected(&mut self) -> Result<UnixStream, RoleEndpointError> {
        let expected = self.expected_peer()?;
        let (stream, _) = self
            .listener
            .accept()
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        self.admit_expected_stream(stream, expected)
    }

    /// One nonblocking accept attempt with the same protected-peer check as
    /// blocking admission. Restores the listener mode before returning; no
    /// retry loop, sleep, or change to the admitted peer on WouldBlock/EINTR.
    pub fn poll_expected(&mut self) -> Result<Option<UnixStream>, RoleEndpointError> {
        let expected = self.expected_peer()?;
        self.listener
            .set_nonblocking(true)
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        let accepted = self.listener.accept();
        self.listener
            .set_nonblocking(false)
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        match accepted {
            Ok((stream, _)) => self.admit_expected_stream(stream, expected).map(Some),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(RoleEndpointError::Io(error.to_string())),
        }
    }

    pub fn accept_expected_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<UnixStream, RoleEndpointError> {
        let expected = self.expected_peer()?;
        self.listener
            .set_nonblocking(true)
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        let deadline = Instant::now() + timeout;
        let accepted = loop {
            match self.listener.accept() {
                Ok((stream, _)) => break Ok(stream),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let now = Instant::now();
                    if now >= deadline {
                        break Err(RoleEndpointError::AcceptTimedOut);
                    }
                    std::thread::sleep(
                        deadline
                            .saturating_duration_since(now)
                            .min(Duration::from_millis(2)),
                    );
                }
                Err(error) => break Err(RoleEndpointError::Io(error.to_string())),
            }
        };
        self.listener
            .set_nonblocking(false)
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        self.admit_expected_stream(accepted?, expected)
    }

    fn expected_peer(&self) -> Result<PolicyPeerIdentity, RoleEndpointError> {
        if self.active_peer.is_some() {
            return Err(RoleEndpointError::PeerAlreadyActive);
        }
        let pid = self
            .expected_pid
            .ok_or(RoleEndpointError::PeerNotAuthorized)?;
        Ok(PolicyPeerIdentity {
            uid: self.expected_uid,
            pid,
        })
    }

    // A named Darwin stream cannot prove the identity of its connector.
    #[cfg(not(target_os = "linux"))]
    fn admit_expected_stream(
        &mut self,
        _: UnixStream,
        _: PolicyPeerIdentity,
    ) -> Result<UnixStream, RoleEndpointError> {
        Err(RoleEndpointError::PeerNotAuthorized)
    }

    #[cfg(target_os = "linux")]
    fn admit_expected_stream(
        &mut self,
        stream: UnixStream,
        expected: PolicyPeerIdentity,
    ) -> Result<UnixStream, RoleEndpointError> {
        #[cfg(feature = "experimental-resident-transfer")]
        if self.ordinary.is_some() {
            sophia_linux_peer::byte_stream::verify(stream.as_fd())
                .map_err(|e| RoleEndpointError::Io(format!("panel descriptor policy: {e}")))?;
        }
        let credentials = rustix::net::sockopt::socket_peercred(&stream)
            .map_err(|error| RoleEndpointError::Io(error.to_string()))?;
        let actual = PolicyPeerIdentity {
            uid: credentials.uid.as_raw(),
            pid: credentials.pid.as_raw_pid() as u32,
        };
        if actual != expected {
            return Err(RoleEndpointError::UnauthorizedPeer { expected, actual });
        }
        self.active_peer = Some(actual);
        Ok(stream)
    }

    pub fn release_peer(&mut self, peer: PolicyPeerIdentity) -> Result<(), RoleEndpointError> {
        if self.active_peer != Some(peer) {
            return Err(RoleEndpointError::WrongReleasedPeer);
        }
        self.active_peer = None;
        Ok(())
    }

    /// The listener, borrowed for an owner's wait, while an accept would be
    /// attempted: a peer is authorized and none holds the role.
    ///
    /// While a peer holds the role, a queued connection stays queued until
    /// release. Its readiness persists, and no turn can consume it.
    pub fn accept_readiness(&self) -> Option<BorrowedFd<'_>> {
        (self.active_peer.is_none() && self.expected_pid.is_some()).then(|| self.listener.as_fd())
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub const fn role(&self) -> PolicyRole {
        self.role
    }

    pub const fn active_peer(&self) -> Option<PolicyPeerIdentity> {
        self.active_peer
    }
}

#[cfg(feature = "experimental-resident-transfer")]
mod panel;
#[cfg(feature = "experimental-resident-transfer")]
pub(crate) use panel::byte_listener;

impl Drop for RoleEndpoint {
    fn drop(&mut self) {
        #[cfg(feature = "experimental-resident-transfer")]
        self.restore_ordinary();
        let _ = fs::remove_file(&self.socket_path);
        let _ = fs::remove_dir(&self.directory);
    }
}
