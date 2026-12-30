//! One protected Linux endpoint, for a provider or a reader. macOS hands the
//! same export an inherited stream instead. The owner polls every endpoint of
//! a service in turn, so a change that one makes reaches the others.
use std::io;
use std::path::Path;
use std::time::Instant;

use rustix::event::{PollFd, PollFlags};
use sophia_9p::Errno;
use sophia_protocol::service_files::ServiceFileLimits;

use super::connection::{NEGOTIATION, ServiceConnection};
use super::{HostServices, ServiceAccess};
use crate::authenticated_files::FileAuthenticationFactory;
use crate::{PolicyRole, PolicyRoleEndpoint, PolicyRoleEndpointError, ProcessSupervisor};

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
    access: ServiceAccess,
    /// Who connects here, however often. See `ServiceFileExport::set_component`.
    component: u64,
    limits: ServiceFileLimits,
    service: HostServices,
    /// Creates a login only while its own launch is alive.
    launch: Option<Box<dyn FileAuthenticationFactory>>,
    connection: Option<ServiceConnection>,
    /// When a launched provider must have negotiated, connected or not.
    deadline: Option<Instant>,
}

impl ServiceFileTransport {
    pub fn bind(
        directory: impl AsRef<Path>,
        uid: u32,
        access: ServiceAccess,
        limits: ServiceFileLimits,
        service: HostServices,
    ) -> Result<Self, PolicyRoleEndpointError> {
        let role = match access {
            ServiceAccess::Provider(_) => PolicyRole::ServiceProvider,
            ServiceAccess::Reader { .. } => PolicyRole::ServiceReader,
        };
        let component = service
            .0
            .epochs
            .allocate(1)
            .map_err(|error| PolicyRoleEndpointError::Io(format!("{error:?}")))?;
        Ok(Self {
            endpoint: PolicyRoleEndpoint::bind_role_for_supervised_uid(directory, role, uid)?,
            access,
            component,
            limits,
            service,
            launch: None,
            connection: None,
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
        matches!(self.access, ServiceAccess::Provider(_))
    }

    /// Readiness that ends the owner's wait, given only while a turn would act on it.
    pub fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(PollFd<'a>)) {
        if let Some(connection) = &self.connection {
            connection.visit_poll_fds(visit);
        } else if self.launch.is_some()
            && let Some(listener) = self.endpoint.accept_readiness()
        {
            visit(PollFd::from_borrowed_fd(listener, PollFlags::IN));
        }
    }

    /// Withdraw facts and settle outstanding actions without waking a live
    /// provider with a broken stream. The owner has stopped polling and will
    /// drop the transport after reaping the process.
    pub fn withdraw_for_shutdown(&mut self, now: Instant) {
        if let Some(connection) = &mut self.connection {
            connection.withdraw(now);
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
        let turn = match &mut self.connection {
            Some(connection) => connection.serve(now).map(|live| {
                if live {
                    ServiceTurn::Connected
                } else {
                    ServiceTurn::Ended
                }
            }),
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
        let launch = self
            .launch
            .as_mut()
            .ok_or_else(|| io::Error::from_raw_os_error(Errno::EACCES.0 as i32))?;
        self.connection = Some(ServiceConnection::adopt(
            stream,
            &self.access,
            Some(self.component),
            self.limits,
            self.service.clone(),
            launch.as_mut(),
            self.deadline.unwrap_or(now + NEGOTIATION),
            now,
        )?);
        Ok(ServiceTurn::Connected)
    }

    fn disconnect(&mut self, now: Instant) {
        if let Some(mut connection) = self.connection.take()
            && let Some(login) = connection.close(now)
            && let Some(launch) = &mut self.launch
        {
            let _ = launch.retire(login);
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
