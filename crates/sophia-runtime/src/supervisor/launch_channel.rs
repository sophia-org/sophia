//! A fresh capability for one protected spawn, never part of a cloneable spec.

use std::{
    io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::Arc,
};

/// Names the inherited descriptor, not an authority claim. Session retains the
/// registration and generation; neither comes from this environment variable.
pub const LAUNCH_AUTH_FD_ENV: &str = "SOPHIA_LAUNCH_AUTH_FD";
pub const SERVICE_FD_ENV: &str = "SOPHIA_SERVICE_9P_FD";
pub const GRANT_ISSUER_FD_ENV: &str = "SOPHIA_GRANT_ISSUER_FD";
/// Names the socket of a [`HostNetwork`] in its provider's environment.
pub const SERVICE_HOST_FD_ENV: &str = "SOPHIA_SERVICE_HOST_FD";

/// Open a private duplicate of the inherited launch channel. Its descriptor
/// number is only a locator; the caller must still perform launch authentication.
pub fn inherited_launch_channel() -> io::Result<UnixStream> {
    let descriptor = std::env::var(LAUNCH_AUTH_FD_ENV)
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|descriptor| *descriptor >= 3)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid launch channel"))?;
    let stream = UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(descriptor)?);
    stream.peer_addr()?;
    Ok(stream)
}

#[derive(Debug)]
pub struct LaunchChannel {
    pub(super) generation: u64,
    pub(super) child: UnixStream,
    pub(super) issuer: Option<OwnedFd>,
    pub(super) host_network: Option<OwnedFd>,
    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
    pub(super) provider: Option<ProviderChild>,
    #[cfg(any(
        all(target_os = "macos", feature = "procage-headless"),
        all(
            target_os = "linux",
            any(feature = "test-support", feature = "experimental-linux-wm")
        )
    ))]
    pub(super) role_stream: Option<UnixStream>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    pub(crate) panel_source: Option<OwnedFd>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer",
        feature = "experimental-output-bindings"
    ))]
    pub(crate) panel_sources: Option<[OwnedFd; 2]>,
    pub(super) reservation: LaunchReservation,
}

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-resident-transfer",
    feature = "experimental-output-bindings"
))]
mod panel_sources;

/// Parent-only identity of one socketpair reservation. Equal numeric launch
/// generations in different owners cannot stand in for this exact handoff.
#[derive(Clone, Debug)]
pub struct LaunchReservation {
    generation: u64,
    identity: Arc<()>,
}
impl LaunchReservation {
    pub fn generation(&self) -> u64 {
        self.generation
    }
}
impl PartialEq for LaunchReservation {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }
}
impl Eq for LaunchReservation {}

impl LaunchChannel {
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    pub(super) fn has_panel_sources(&self) -> bool {
        #[cfg(feature = "experimental-output-bindings")]
        {
            self.panel_sources.is_some()
        }
        #[cfg(not(feature = "experimental-output-bindings"))]
        {
            false
        }
    }

    /// The issuer, a private role stream, a shell's pixel sources and the host's
    /// network socket share one slot. A native provider owns one typed handoff.
    /// Its network socket is never an independent second companion.
    pub(crate) fn companion_count(&self) -> usize {
        let count = usize::from(self.issuer.is_some()) + usize::from(self.host_network.is_some());
        #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
        let count = count + usize::from(self.provider.is_some());
        #[cfg(any(
            all(target_os = "macos", feature = "procage-headless"),
            all(
                target_os = "linux",
                any(feature = "test-support", feature = "experimental-linux-wm")
            )
        ))]
        let count = count + usize::from(self.role_stream.is_some());
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer"
        ))]
        let count = count
            + usize::from(self.panel_source.is_some())
            + usize::from(self.has_panel_sources());
        count
    }

    /// Both protected shell backends use the same source names and descriptor
    /// order. The supervisor has checked the role and exclusive companion.
    pub(super) fn inherit(
        self,
        command: &mut std::process::Command,
        extra: Option<OwnedFd>,
    ) -> io::Result<()> {
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer",
            feature = "experimental-output-bindings"
        ))]
        if let Some(sources) = self.panel_sources {
            return panel_sources::inherit(command, self.child.into(), sources);
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer"
        ))]
        let extra = if let Some(source) = self.panel_source {
            command.env("SOPHIA_PIXEL_SOURCE_FD", source.as_raw_fd().to_string());
            Some(source)
        } else {
            extra
        };
        sophia_linux_peer::inherit_launch_fds_on_exec(command, self.child.into(), extra)
    }

    /// Session reserves the monotonic generation before calling this. The first
    /// endpoint stays with its relay; the second can be consumed by one start.
    /// Dropping a failed/unused handoff closes the child end. This provisions a
    /// channel only: it does not activate a launch or authenticate a principal.
    pub fn reserve(generation: u64) -> io::Result<(UnixStream, Self)> {
        if generation == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero launch generation",
            ));
        }
        let (owner, child) = launch_stream_pair()?;
        let reservation = LaunchReservation {
            generation,
            identity: Arc::new(()),
        };
        Ok((
            owner,
            Self {
                generation,
                child,
                issuer: None,
                host_network: None,
                #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
                provider: None,
                #[cfg(any(
                    all(target_os = "macos", feature = "procage-headless"),
                    all(
                        target_os = "linux",
                        any(feature = "test-support", feature = "experimental-linux-wm")
                    )
                ))]
                role_stream: None,
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "experimental-resident-transfer"
                ))]
                panel_source: None,
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "experimental-resident-transfer",
                    feature = "experimental-output-bindings"
                ))]
                panel_sources: None,
                reservation,
            },
        ))
    }

    /// Reserve a fresh send-only issuer endpoint beside the protected application's
    /// authentication channel. The owner receives datagrams on the second return value.
    #[cfg(target_os = "linux")]
    pub fn reserve_for_issuer(generation: u64) -> io::Result<(UnixStream, OwnedFd, Self)> {
        use rustix::net::{AddressFamily, Shutdown, SocketFlags, SocketType, shutdown, socketpair};
        let (auth, mut channel) = Self::reserve(generation)?;
        let (owner, issuer) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        shutdown(&owner, Shutdown::Write)?;
        shutdown(&issuer, Shutdown::Read)?;
        channel.issuer = Some(above_stdio(issuer)?);
        Ok((auth, above_stdio(owner)?, channel))
    }

    /// An issuer needs its recipients pinned by a peer pidfd. Refused before
    /// anything is made or published.
    #[cfg(not(target_os = "linux"))]
    pub fn reserve_for_issuer(_generation: u64) -> io::Result<(UnixStream, OwnedFd, Self)> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn reservation(&self) -> LaunchReservation {
        self.reservation.clone()
    }
}

#[cfg(any(
    all(target_os = "macos", feature = "procage-headless"),
    all(
        target_os = "linux",
        any(feature = "test-support", feature = "experimental-linux-wm")
    )
))]
impl super::ProcessSupervisor {
    /// Provision a private role stream bound to one protected launch. No caller
    /// supplies a descriptor, and a failed spawn returns neither endpoint.
    pub fn start_with_private_role(
        &mut self,
        mut channel: LaunchChannel,
    ) -> Result<UnixStream, super::ProcessSupervisorError> {
        if channel.companion_count() != 0 {
            return Err(super::ProcessSupervisorError::SpawnFailed {
                process: self.process(),
                message: "launch channel already has a companion".into(),
            });
        }
        let (owner, child) =
            launch_stream_pair().map_err(|error| super::ProcessSupervisorError::SpawnFailed {
                process: self.process(),
                message: error.to_string(),
            })?;
        channel.role_stream = Some(child);
        self.start_with_launch_channel(channel)?;
        Ok(owner)
    }
}

/// A single-use WM endpoint. Only the supervisor can make this pair.
/// Session keeps the owner end private until the registration is active.
#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
pub struct WmStreamHandoff(UnixStream);

#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
impl WmStreamHandoff {
    pub fn pair() -> io::Result<(UnixStream, Self)> {
        let (owner, child) = launch_stream_pair()?;
        Ok((owner, Self(child)))
    }

    pub fn attach(self, mut channel: LaunchChannel) -> io::Result<LaunchChannel> {
        if channel.companion_count() != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        channel.role_stream = Some(self.0);
        Ok(channel)
    }
}

/// A socket that reads the host's interfaces and routes, for one start of the
/// `network` provider. The provider itself has no network. The socket also gives
/// addresses, so never attach it to another provider.
pub struct HostNetwork(OwnedFd);

impl HostNetwork {
    #[cfg(target_os = "linux")]
    pub fn open() -> io::Result<Self> {
        use rustix::net::{AddressFamily, SocketFlags, SocketType, socket_with};
        let socket = socket_with(
            AddressFamily::NETLINK,
            SocketType::RAW,
            SocketFlags::CLOEXEC,
            // The default protocol is NETLINK_ROUTE.
            None,
        )?;
        Ok(Self(above_stdio(socket)?))
    }

    /// Nothing here can yet limit a provider to the few values it needs.
    #[cfg(not(target_os = "linux"))]
    pub fn open() -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn attach(self, mut channel: LaunchChannel) -> io::Result<LaunchChannel> {
        if channel.companion_count() != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        channel.host_network = Some(self.0);
        Ok(channel)
    }
}

fn launch_stream_pair() -> io::Result<(UnixStream, UnixStream)> {
    let (owner, child) = UnixStream::pair()?;
    // A caller may have closed stdio. Neither end may occupy 0..=2: the
    // trusted relay end would otherwise leak as an inherited stdio stream.
    let owner = UnixStream::from(above_stdio(owner.into())?);
    let child = UnixStream::from(above_stdio(child.into())?);
    Ok((owner, child))
}

fn above_stdio(stream: OwnedFd) -> io::Result<OwnedFd> {
    if stream.as_raw_fd() < 3 {
        Ok(rustix::io::fcntl_dupfd_cloexec(&stream, 3)?)
    } else {
        Ok(stream)
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
use sophia_protocol::service_files::ServiceId;

#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
#[derive(Debug)]
pub(super) struct ProviderChild {
    pub(super) service: ServiceId,
    pub(super) stream: UnixStream,
    pub(super) network: Option<OwnedFd>,
}

/// The owner cannot be constructed from an arbitrary connected socket.
#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
pub struct ProviderStream {
    stream: UnixStream,
    reservation: LaunchReservation,
    service: ServiceId,
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
impl LaunchChannel {
    pub fn for_provider(mut self, service: ServiceId) -> io::Result<(Self, ProviderStream)> {
        if self.companion_count() != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let network = match service {
            ServiceId::Network => Some(HostNetwork::open()?.0),
            ServiceId::System | ServiceId::Battery | ServiceId::Volume => None,
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        let (stream, child) = launch_stream_pair()?;
        let owner = ProviderStream {
            stream,
            reservation: self.reservation(),
            service,
        };
        self.provider = Some(ProviderChild {
            service,
            stream: child,
            network,
        });
        Ok((self, owner))
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
impl ProviderStream {
    pub(crate) fn admit(
        self,
        service: ServiceId,
        supervisor: &mut super::ProcessSupervisor,
    ) -> io::Result<UnixStream> {
        use super::{ProtectionBackendKind, ProtectionDomainRole};
        if self.service != service
            || !supervisor
                .protection_evidence()
                .is_some_and(|e| e.backend == ProtectionBackendKind::LinuxProvider(service))
            || !supervisor
                .has_live_launch(&self.reservation, ProtectionDomainRole::ServiceProvider)
                .map_err(io::Error::other)?
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(self.stream)
    }
}
