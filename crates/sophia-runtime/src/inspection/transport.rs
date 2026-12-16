use super::*;
use crate::local_transport::{Pool, Switch, TransportOwner};
use sophia_protocol::ClientAuthenticationMethod;
use std::os::{fd::OwnedFd, linux::net::SocketAddrExt};

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

impl InspectionConnection {
    /// The abstract address only routes a channel. The current admission,
    /// live process and one-use Offer must independently match.
    pub fn matches_transport(&self, name: &[u8]) -> bool {
        self.admitted()
            && self.server.export().files().transport.is_none()
            && name.len() == 32
            && self
                .server
                .barrier_socket(self.connection)
                .and_then(UnixStream::peer_addr)
                .is_ok_and(|addr| addr.as_abstract_name() == Some(name))
    }

    pub fn bind_transport(
        &mut self,
        pool: &Pool,
        grant: &crate::EndpointGrantLease,
        side: OwnedFd,
    ) -> io::Result<()> {
        let addr = rustix::net::getpeername(&side)?.ok_or_else(denied)?;
        let addr = rustix::net::SocketAddrUnix::try_from(addr).map_err(|_| denied())?;
        if !self.matches_transport(addr.abstract_name().ok_or_else(denied)?) {
            return Err(denied());
        }
        let context = self
            .server
            .export_mut()
            .check_side_channel(self.connection, Instant::now())
            .map_err(|_| denied())?;
        let method = context.auth_provenance.method;
        let ClientAuthenticationMethod::FactotumGrant {
            grant_generation, ..
        } = method
        else {
            return Err(denied());
        };
        if self.server.export().endpoint() != Some(grant.endpoint())
            || !grant.permits(context.namespace.id, method, 5)
            || !self.server.export().files().authorized()
        {
            return Err(denied());
        }
        if let Some(switch) = pool.prebind(
            self.server.barrier_socket(self.connection)?,
            side,
            grant_generation,
        )? {
            self.server.export_mut().files_mut().transport = Some((context, Box::new(switch)));
        }
        Ok(())
    }
}

impl TransportOwner for AuthenticatedFiles<InspectionExport> {
    fn authorized_switch(&mut self) -> io::Result<Option<&mut Switch>> {
        let id = self.files().attached.ok_or_else(denied)?;
        let current = self
            .check_side_channel(id, Instant::now())
            .map_err(|_| denied())?;
        if !self.files().authorized() {
            return Err(denied());
        }
        let (bound, switch) = self.files_mut().transport.as_mut().ok_or_else(denied)?;
        if current != *bound {
            return Err(denied());
        }
        Ok(Some(switch))
    }
}
