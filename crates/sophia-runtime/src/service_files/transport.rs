//! One protected Linux endpoint, for a provider or a reader. macOS hands the
//! same export an inherited stream instead. The owner polls every endpoint of
//! a service in turn, so a change that one makes reaches the others.
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags};
use sophia_9p::records::Limits;
use sophia_9p::{Errno, unix::Server};
use sophia_protocol::service_files::{ServiceFileLimits, ServiceProfile};

use super::{ServiceFileExport, SystemService};
use crate::authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory};
use crate::{PolicyRole, PolicyRoleEndpoint, PolicyRoleEndpointError, ProcessSupervisor};

const NEGOTIATION: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceTurn {
    /// Nobody is connected.
    Waiting,
    Connected,
    /// A connection ended, or a provider never negotiated. For a provider this
    /// is the failure of its launch. A reader may connect again.
    Ended,
}

pub struct ServiceFileTransport {
    endpoint: PolicyRoleEndpoint,
    profile: ServiceProfile,
    limits: ServiceFileLimits,
    service: SystemService,
    /// Creates a login only while its own launch is alive.
    launch: Option<Box<dyn FileAuthenticationFactory>>,
    server: Option<Server<AuthenticatedFiles<ServiceFileExport>>>,
    /// When the current launch or connection must have negotiated.
    deadline: Option<Instant>,
}

fn failed(error: Errno) -> io::Error {
    io::Error::from_raw_os_error(error.0 as i32)
}

impl ServiceFileTransport {
    pub fn bind(
        directory: impl AsRef<Path>,
        uid: u32,
        profile: ServiceProfile,
        limits: ServiceFileLimits,
        service: SystemService,
    ) -> Result<Self, PolicyRoleEndpointError> {
        let role = match profile {
            ServiceProfile::Provider(_) => PolicyRole::ServiceProvider,
            ServiceProfile::Reader => PolicyRole::ServiceReader,
        };
        Ok(Self {
            endpoint: PolicyRoleEndpoint::bind_role_for_supervised_uid(directory, role, uid)?,
            profile,
            limits,
            service,
            launch: None,
            server: None,
            deadline: None,
        })
    }

    pub fn socket_path(&self) -> &Path {
        self.endpoint.socket_path()
    }

    /// Admit the process that `supervisor` launched, once `login` verifies it.
    /// Refused while an earlier connection is still open.
    pub fn authorize(
        &mut self,
        supervisor: &ProcessSupervisor,
        login: Box<dyn FileAuthenticationFactory>,
        now: Instant,
    ) -> Result<(), PolicyRoleEndpointError> {
        let role = self.endpoint.role();
        let evidence = supervisor.protection_evidence().ok_or(
            PolicyRoleEndpointError::ProtectionDomainRequired {
                role,
                required: role.domain_role(),
            },
        )?;
        self.endpoint.authorize_protected_peer(evidence)?;
        self.launch = Some(login);
        self.deadline = self.provider().then(|| now + NEGOTIATION);
        Ok(())
    }

    fn provider(&self) -> bool {
        matches!(self.profile, ServiceProfile::Provider(_))
    }

    /// Readiness that ends the owner's wait, given only while a turn would act on it.
    pub fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(PollFd<'a>)) {
        if let Some(server) = &self.server {
            server.visit_poll_fds(visit);
        } else if self.launch.is_some()
            && let Some(listener) = self.endpoint.accept_readiness()
        {
            visit(PollFd::from_borrowed_fd(listener, PollFlags::IN));
        }
    }

    /// End the connection and refuse others until the next `authorize`.
    pub fn revoke(&mut self, now: Instant) {
        self.disconnect(now);
        self.launch = None;
    }

    /// One bounded turn that never waits. An error also ends the connection.
    pub fn poll(&mut self, now: Instant) -> io::Result<ServiceTurn> {
        if self.launch.is_none() {
            return Ok(ServiceTurn::Waiting);
        }
        let turn = match &self.server {
            Some(_) => self.serve(now),
            None => self.accept(now),
        };
        if !matches!(turn, Ok(ServiceTurn::Waiting | ServiceTurn::Connected)) {
            if self.provider() {
                self.revoke(now);
            } else {
                self.disconnect(now);
            }
        }
        turn
    }

    fn accept(&mut self, now: Instant) -> io::Result<ServiceTurn> {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            return Ok(ServiceTurn::Ended);
        }
        let stream = match self.endpoint.poll_expected() {
            Ok(Some(stream)) => stream,
            // Another process must not be able to end this launch.
            Ok(None) | Err(PolicyRoleEndpointError::UnauthorizedPeer { .. }) => {
                return Ok(ServiceTurn::Waiting);
            }
            Err(error) => return Err(io::Error::other(error)),
        };
        let files = ServiceFileExport::new(self.profile, self.limits, self.service.clone())
            .map_err(failed)?;
        let limits =
            Limits::new(65_536, 512, 16, 32, 131_072, 1).map_err(|_| failed(Errno::EINVAL))?;
        let mut server = Server::new(AuthenticatedFiles::pending(files), limits)?;
        let connection = server.adopt(stream).map_err(|refused| refused.error)?;
        let launch = self.launch.as_mut().ok_or_else(|| failed(Errno::EACCES))?;
        let login = launch
            .create(connection, now, server.wake())
            .map_err(failed)?;
        server.export_mut().install(login).map_err(failed)?;
        self.server = Some(server);
        self.deadline.get_or_insert(now + NEGOTIATION);
        Ok(ServiceTurn::Connected)
    }

    fn serve(&mut self, now: Instant) -> io::Result<ServiceTurn> {
        let Some(server) = &mut self.server else {
            return Ok(ServiceTurn::Waiting);
        };
        let login = server.export_mut().poll(now);
        let files = server.export_mut().files_mut();
        if files.negotiated() {
            self.deadline = None;
        }
        if login.is_err() || self.deadline.is_some_and(|deadline| now >= deadline) {
            return Ok(ServiceTurn::Ended);
        }
        if files.advance(now).map_err(failed)? {
            server.wake().wake();
        }
        let running = server.turn(Some(Duration::ZERO))?;
        let live =
            running && server.connection_count() != 0 && !server.export().files().is_revoked();
        Ok(if live {
            ServiceTurn::Connected
        } else {
            ServiceTurn::Ended
        })
    }

    fn disconnect(&mut self, now: Instant) {
        if let Some(mut server) = self.server.take() {
            server.export_mut().files_mut().revoke(now);
            // Answer waiting reads. A peer that does not listen is not waited for.
            server.wake().wake();
            let _ = server.turn(Some(Duration::ZERO));
            if let Some(login) = server.export_mut().retire(now)
                && let Some(launch) = &mut self.launch
            {
                let _ = launch.retire(login);
            }
        }
        self.deadline = None;
        if let Some(peer) = self.endpoint.active_peer() {
            let _ = self.endpoint.release_peer(peer);
        }
    }
}

impl Drop for ServiceFileTransport {
    fn drop(&mut self) {
        self.disconnect(Instant::now());
    }
}
