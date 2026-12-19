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
    let (id, context, generation) = checked_pair(server, grant, &side)?;
    if let Some(switch) = pool.prebind(server.barrier_socket(id)?, side, generation)? {
        *server.export_mut().files_mut().binding_slot() = Some((context, Box::new(switch)));
    }
    Ok(())
}

/// A file transfer consumes this side channel instead of offering a ring.
pub fn verify_descriptor_channel<E: GrantFiles>(
    server: &mut Server<AuthenticatedFiles<E>>,
    grant: &EndpointGrantLease,
    side: &OwnedFd,
    expected: u64,
) -> io::Result<()> {
    use std::os::fd::AsFd;
    let (id, _, generation) = checked_pair(server, grant, side)?;
    if generation != expected {
        return Err(denied());
    }
    sophia_ring_transport::local::same_peer(server.barrier_socket(id)?.as_fd(), side.as_fd())
}

fn checked_pair<E: GrantFiles>(
    server: &mut Server<AuthenticatedFiles<E>>,
    grant: &EndpointGrantLease,
    side: &OwnedFd,
) -> io::Result<(ConnectionId, ClientAdmissionContext, u64)> {
    let addr = rustix::net::getpeername(side)?.ok_or_else(denied)?;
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
    Ok((id, context, grant_generation))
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
