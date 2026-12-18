//! Pair a descriptor channel with exactly one admitted namespace role.
use super::{Pool, Switch, TransportOwner};
use crate::{
    EndpointGrantLease,
    authenticated_files::{AuthenticatedFiles, ProtectedFiles},
};
use sophia_9p::{ConnectionId, unix::Server};
use sophia_protocol::{ClientAdmissionContext, ClientAuthenticationMethod};
use std::{
    io,
    os::{fd::OwnedFd, linux::net::SocketAddrExt, unix::net::UnixStream},
    time::Instant,
};

pub type Binding = (ClientAdmissionContext, Box<Switch>);

pub trait GrantFiles: ProtectedFiles {
    const AUDIENCE: u64;
    fn live_connection(&self) -> Option<ConnectionId>;
    fn binding(&self) -> Option<&Binding>;
    fn binding_slot(&mut self) -> &mut Option<Binding>;
}

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

pub fn matches<E: GrantFiles>(server: &Server<AuthenticatedFiles<E>>, name: &[u8]) -> bool {
    let files = server.export().files();
    name.len() == 32
        && server.export().admitted()
        && files.binding().is_none()
        && files.live_connection().is_some_and(|id| {
            server
                .barrier_socket(id)
                .and_then(UnixStream::peer_addr)
                .is_ok_and(|addr| addr.as_abstract_name() == Some(name))
        })
}

pub fn bind<E: GrantFiles>(
    server: &mut Server<AuthenticatedFiles<E>>,
    pool: &Pool,
    grant: &EndpointGrantLease,
    side: OwnedFd,
) -> io::Result<()> {
    let addr = rustix::net::getpeername(&side)?.ok_or_else(denied)?;
    let addr = rustix::net::SocketAddrUnix::try_from(addr).map_err(|_| denied())?;
    if !matches(server, addr.abstract_name().ok_or_else(denied)?) {
        return Err(denied());
    }
    let id = server
        .export()
        .files()
        .live_connection()
        .ok_or_else(denied)?;
    let context = server
        .export_mut()
        .check_side_channel(id, Instant::now())
        .map_err(|_| denied())?;
    let method = context.auth_provenance.method;
    let ClientAuthenticationMethod::FactotumGrant {
        grant_generation, ..
    } = method
    else {
        return Err(denied());
    };
    if server.export().endpoint() != Some(grant.endpoint())
        || !grant.permits(context.namespace.id, method, E::AUDIENCE)
        || server.export().files().live_connection() != Some(id)
    {
        return Err(denied());
    }
    if let Some(switch) = pool.prebind(server.barrier_socket(id)?, side, grant_generation)? {
        *server.export_mut().files_mut().binding_slot() = Some((context, Box::new(switch)));
    }
    Ok(())
}

impl<E: GrantFiles> TransportOwner for AuthenticatedFiles<E> {
    fn authorized_switch(&mut self) -> io::Result<Option<&mut Switch>> {
        let id = self.files().live_connection().ok_or_else(denied)?;
        let current = self
            .check_side_channel(id, Instant::now())
            .map_err(|_| denied())?;
        if self.files().live_connection() != Some(id) {
            return Err(denied());
        }
        let (bound, switch) = self
            .files_mut()
            .binding_slot()
            .as_mut()
            .ok_or_else(denied)?;
        if current != *bound {
            return Err(denied());
        }
        Ok(Some(switch))
    }
}
