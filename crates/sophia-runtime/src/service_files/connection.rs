//! One adopted stream, whichever way Session accepted it.
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rustix::event::PollFd;
use sophia_9p::records::Limits;
use sophia_9p::{Errno, unix::Server};
use sophia_protocol::service_files::{ServiceFileLimits, ServiceId};

use super::{HostServices, ServiceAccess, ServiceFileExport};
use crate::authenticated_files::{
    AuthenticatedFiles, FileAuthentication, FileAuthenticationFactory,
};

pub(super) const NEGOTIATION: Duration = Duration::from_secs(10);
/// Programs that a namespace recipe started and that read at the same time.
/// Shell components have places of their own, so these cannot keep a bar out.
const RECIPE_READERS: usize = 4;

fn failed(error: Errno) -> io::Error {
    io::Error::from_raw_os_error(error.0 as i32)
}

pub(super) struct ServiceConnection {
    server: Server<AuthenticatedFiles<ServiceFileExport>>,
    /// When it must have negotiated.
    deadline: Option<Instant>,
}

impl ServiceConnection {
    pub(super) fn adopt(
        stream: UnixStream,
        access: &ServiceAccess,
        component: Option<u64>,
        limits: ServiceFileLimits,
        service: HostServices,
        launch: &mut dyn FileAuthenticationFactory,
        deadline: Instant,
        now: Instant,
    ) -> io::Result<Self> {
        let mut files = ServiceFileExport::new(access, limits, service).map_err(failed)?;
        if let Some(component) = component {
            files.set_component(component);
        }
        let limits =
            Limits::new(65_536, 512, 16, 32, 131_072, 1).map_err(|_| failed(Errno::EINVAL))?;
        let mut server = Server::new(AuthenticatedFiles::pending(files), limits)?;
        let connection = server.adopt(stream).map_err(|refused| refused.error)?;
        let login = launch
            .create(connection, now, server.wake())
            .map_err(failed)?;
        server.export_mut().install(login).map_err(failed)?;
        Ok(Self {
            server,
            deadline: Some(deadline),
        })
    }

    pub(super) fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(PollFd<'a>)) {
        self.server.visit_poll_fds(visit);
    }

    pub(super) fn negotiated(&self) -> bool {
        self.server.export().files().negotiated()
    }

    /// One bounded turn that never waits. False means that it has ended.
    pub(super) fn serve(&mut self, now: Instant) -> io::Result<bool> {
        let server = &mut self.server;
        let login = server.export_mut().poll(now);
        let files = server.export_mut().files_mut();
        if files.negotiated() {
            self.deadline = None;
        }
        if login.is_err() || self.deadline.is_some_and(|deadline| now >= deadline) {
            return Ok(false);
        }
        if files.advance(now).map_err(failed)? {
            server.wake().wake();
        }
        let running = server.turn(Some(Duration::ZERO))?;
        Ok(running && server.connection_count() != 0 && !server.export().files().is_revoked())
    }

    pub(super) fn withdraw(&mut self, now: Instant) {
        self.server.export_mut().files_mut().revoke(now);
    }

    /// End it, and give back a login whose launch still has to retire it.
    pub(super) fn close(&mut self, now: Instant) -> Option<Box<dyn FileAuthentication>> {
        self.withdraw(now);
        let server = &mut self.server;
        // Answer waiting reads. A peer that does not listen is not waited for.
        server.wake().wake();
        let _ = server.turn(Some(Duration::ZERO));
        server.export_mut().retire(now)
    }
}

/// A program that a namespace recipe lets read, on a stream that its own
/// endpoint accepted. Its worker polls it on readiness and at a short interval,
/// because a change made by the provider does not wake it.
pub struct ServiceReader {
    connection: ServiceConnection,
    launch: Box<dyn FileAuthenticationFactory>,
    service: HostServices,
    closed: bool,
}

/// The services that one recipe grants, and nothing about any other.
#[derive(Clone)]
pub struct ServiceGrant {
    pub host: HostServices,
    pub services: Vec<ServiceId>,
    /// Those of them whose actions may be used. A recipe grants none.
    pub actions: Vec<ServiceId>,
}

impl ServiceGrant {
    pub fn access(&self) -> ServiceAccess {
        ServiceAccess::Reader {
            services: self.services.clone(),
            actions: self.actions.clone(),
        }
    }
}

impl ServiceGrant {
    pub fn adopt_reader(
        &self,
        stream: UnixStream,
        mut launch: Box<dyn FileAuthenticationFactory>,
    ) -> io::Result<ServiceReader> {
        let now = Instant::now();
        self.host
            .0
            .recipe_readers
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < RECIPE_READERS).then_some(count + 1)
            })
            .map_err(|_| io::Error::other("service reader capacity"))?;
        let connection = ServiceConnection::adopt(
            stream,
            &self.access(),
            // A recipe may use no action, so nothing needs to know its program.
            None,
            ServiceFileLimits::default(),
            self.host.clone(),
            launch.as_mut(),
            now + NEGOTIATION,
            now,
        );
        match connection {
            Ok(connection) => Ok(ServiceReader {
                connection,
                launch,
                service: self.host.clone(),
                closed: false,
            }),
            Err(error) => {
                self.host.0.recipe_readers.fetch_sub(1, Ordering::AcqRel);
                Err(error)
            }
        }
    }
}

impl ServiceReader {
    pub fn poll_fds(&self) -> Vec<PollFd<'_>> {
        let mut fds = Vec::new();
        self.connection.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    /// Whether this connection counts as demand for the service.
    pub fn reading(&self) -> bool {
        !self.closed && self.connection.negotiated()
    }

    /// False once it has ended.
    pub fn poll(&mut self) -> io::Result<bool> {
        if self.closed {
            return Ok(false);
        }
        let live = self.connection.serve(Instant::now());
        if !matches!(live, Ok(true)) {
            self.close();
        }
        live
    }

    fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        if let Some(login) = self.connection.close(Instant::now()) {
            // A failed handoff drops the login, which also ends it.
            let _ = self.launch.retire(login);
        }
        self.service.0.recipe_readers.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Drop for ServiceReader {
    fn drop(&mut self) {
        self.close();
    }
}
