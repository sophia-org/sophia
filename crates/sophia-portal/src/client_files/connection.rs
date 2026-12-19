//! One adopted namespace-client transport, using the shared authentication owner.
use super::*;
use sophia_9p::{Limits, unix::Server};
use sophia_runtime::authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory};
#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
use sophia_runtime::local_transport::{
    self,
    grant::{self, Binding, GrantFiles},
};
use std::{
    io,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

pub struct PortalClientConnection {
    server: Server<AuthenticatedFiles<PortalClientFiles>>,
    factory: Box<dyn FileAuthenticationFactory>,
    closed: bool,
}
#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl GrantFiles for PortalClientFiles {
    const AUDIENCE: u64 = 4;
    fn live_connection(&self) -> Option<ConnectionId> {
        self.connection.filter(|_| self.attached)
    }
    fn binding(&self) -> Option<&Binding> {
        self.transport.as_ref()
    }
    fn binding_slot(&mut self) -> &mut Option<Binding> {
        &mut self.transport
    }
}

#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl PortalClientConnection {
    pub fn matches_transport(&self, name: &[u8]) -> bool {
        !self.closed
            && self.server.export().files().objects.notifications.is_none()
            && self.server.export().files().side.is_none()
            && grant::matches(&self.server, name)
    }
    pub fn bind_transport(
        &mut self,
        pool: &local_transport::Pool,
        grant: &sophia_runtime::EndpointGrantLease,
        side: std::os::fd::OwnedFd,
    ) -> io::Result<()> {
        let files = self.server.export().files();
        if files.objects.notifications.is_some() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if let Some(handoff) = files.objects.handoff.as_ref() {
            let identity = handoff.identity();
            if self.closed || files.side.is_some() || !identity.operation.file() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            grant::verify_descriptor_channel(&mut self.server, grant, &side, identity.grant)?;
            let files = self.server.export_mut().files_mut();
            if !files
                .objects
                .handoff
                .as_ref()
                .is_some_and(|grant| grant.claim_side())
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            files.side = Some(Arc::new(side));
            return Ok(());
        }
        grant::bind(&mut self.server, pool, grant, side)
    }
}
impl PortalClientConnection {
    /// Borrow the common driver's readiness set; this conveys no authority.
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        let fds = self.server.poll_fds();
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some((_, switch)) = &self.server.export().files().transport {
            let mut fds = fds;
            fds.extend(switch.poll_source());
            return fds;
        }
        fds
    }
    pub fn adopt(
        stream: UnixStream,
        namespace: NamespaceId,
        objects: Arc<PortalObjectRecipient>,
        epoch: u64,
        mut factory: Box<dyn FileAuthenticationFactory>,
    ) -> io::Result<Self> {
        let files = PortalClientFiles::new(namespace, objects, epoch).map_err(refused)?;
        let limits = Limits::new(64 * 1024, 512, 8, 16, 128 * 1024, 1)
            .map_err(|_| io::Error::other("invalid portal client limits"))?;
        let mut server = Server::new(AuthenticatedFiles::pending(files), limits)?;
        let connection = server.adopt(stream).map_err(|refused| refused.error)?;
        server
            .export_mut()
            .files_mut()
            .bind_connection(connection)
            .map_err(refused)?;
        let authentication = factory
            .create(connection, Instant::now(), server.wake())
            .map_err(refused)?;
        server
            .export_mut()
            .install(authentication)
            .map_err(refused)?;
        Ok(Self {
            server,
            factory,
            closed: false,
        })
    }
    /// Dispatch calls this on readiness and within its bounded idle cadence.
    /// Retried watch reads go through the same core check as fresh operations.
    pub fn poll(&mut self) -> io::Result<bool> {
        if self.closed {
            return Ok(false);
        }
        if self.server.export_mut().poll(Instant::now()).is_err() {
            self.close();
            return Ok(false);
        }
        self.server.export_mut().files().expire_clipboard();
        self.server.export_mut().files_mut().expire_policy();
        self.server.export_mut().files_mut().expire_handoff();
        if let Some(file) = &self.server.export().files().notices {
            file.expire();
        }
        let result = self.visit();
        if !matches!(result, Ok(true)) || self.server.connection_count() == 0 {
            self.close();
            return result.map(|_| false);
        }
        Ok(true)
    }
    fn visit(&mut self) -> io::Result<bool> {
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some((_, switch)) = &self.server.export().files().transport {
            let id = self
                .server
                .export()
                .files()
                .live_connection()
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let live = if switch.active() {
                self.server.visit_ring(id)?
            } else {
                self.server.wake().wake();
                self.server.turn(Some(Duration::ZERO))?
            };
            if live
                && self.server.connection_count() != 0
                && self.server.export().files().transport.is_some()
            {
                local_transport::progress(&mut self.server, id)?;
            }
            return Ok(live);
        }
        self.server.wake().wake();
        self.server.turn(Some(Duration::ZERO))
    }
    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.server.wake().stop();
        let _ = self.server.turn(Some(Duration::ZERO));
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            self.server.export_mut().files_mut().transport = None;
        }
        if let Some(owner) = self.server.export_mut().retire(Instant::now()) {
            let _ = self.factory.retire(owner);
        }
    }
}
impl Drop for PortalClientConnection {
    fn drop(&mut self) {
        self.close();
    }
}

fn refused(error: Errno) -> io::Error {
    io::Error::from_raw_os_error(error.0 as i32)
}
