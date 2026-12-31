//! Single-connection provider. The supervisor gives this owner the other
//! end of the authenticated launch's private socketpair, never a pathname.
use super::connection::{NEGOTIATION, ServiceConnection};
use super::{HostServices, ServiceAccess, ServiceTurn};
use crate::{ProcessSupervisor, ProviderStream, authenticated_files::FileAuthenticationFactory};
use rustix::event::PollFd;
use sophia_protocol::service_files::{ServiceFileLimits, ServiceId};
use std::{io, time::Instant};

pub struct InheritedProvider {
    connection: ServiceConnection,
    login: Box<dyn FileAuthenticationFactory>,
    closed: bool,
}

impl InheritedProvider {
    pub fn authorize(
        owner: ProviderStream,
        service: ServiceId,
        host: HostServices,
        supervisor: &mut ProcessSupervisor,
        mut login: Box<dyn FileAuthenticationFactory>,
        now: Instant,
    ) -> io::Result<Self> {
        let stream = owner.admit(service, supervisor)?;
        let connection = ServiceConnection::adopt(
            stream,
            &ServiceAccess::Provider(service),
            // Providers publish facts. They never submit a component's Session question.
            None,
            ServiceFileLimits::default(),
            host,
            login.as_mut(),
            now + NEGOTIATION,
            now,
        )?;
        Ok(Self {
            connection,
            login,
            closed: false,
        })
    }

    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(PollFd<'a>)) {
        self.connection.visit_poll_fds(visit);
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<ServiceTurn> {
        Ok(if self.connection.serve(now)? {
            ServiceTurn::Connected
        } else {
            ServiceTurn::Ended
        })
    }

    pub fn withdraw_for_shutdown(&mut self, now: Instant) {
        self.connection.withdraw(now);
    }

    pub fn revoke(&mut self, now: Instant) {
        if !std::mem::replace(&mut self.closed, true)
            && let Some(login) = self.connection.close(now)
        {
            let _ = self.login.retire(login);
        }
    }
}

impl Drop for InheritedProvider {
    fn drop(&mut self) {
        self.revoke(Instant::now());
    }
}
