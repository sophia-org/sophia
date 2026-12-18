//! A private requester receives both endpoints from the same Session owner.
//! Never infer that registration from the credentials of a socket peer.
use super::*;
use rustix::event::poll;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_9p::unix::Server;
use sophia_runtime::local_transport::{self, Switch, TransportOwner};
use std::{io, os::fd::OwnedFd};

type Owner<A> = Server<PortalFileExport<A>>;

impl<A: PortalFileAuthority> PortalFileExport<A> {
    pub(crate) fn switch(&self) -> Option<&Switch> {
        self.connection.as_ref()?.transport.as_deref()
    }
}

impl<A: PortalFileAuthority> TransportOwner for PortalFileExport<A> {
    fn authorized_switch(&mut self) -> io::Result<Option<&mut Switch>> {
        let c = self.live().map_err(|_| io::ErrorKind::PermissionDenied)?;
        Ok(c.transport.as_deref_mut())
    }
}

pub(crate) fn bind<A: PortalFileAuthority>(
    server: &mut Owner<A>,
    id: ConnectionId,
    registration: u64,
) -> Result<Option<OwnedFd>, Errno> {
    let Some(pool) = server.export().authority().transport_pool() else {
        return Ok(None);
    };
    let (host, peer) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
    .map_err(|_| Errno::EIO)?;
    let stream = server.barrier_socket(id).map_err(|_| Errno::ESTALE)?;
    let switch = match pool.prebind(stream, host, registration) {
        Ok(Some(s)) => s,
        Ok(None) => return Ok(None),
        // A kernel without SO_PEERPIDFD cannot offer discovery.
        Err(e) if e.raw_os_error() == Some(rustix::io::Errno::NOPROTOOPT.raw_os_error()) => {
            return Ok(None);
        }
        Err(_) => return Err(Errno::EIO),
    };
    let c = server.export_mut().live()?;
    c.transport = Some(Box::new(switch));
    Ok(Some(peer))
}

pub(crate) fn visit<A: PortalFileAuthority>(
    server: &mut Owner<A>,
    id: ConnectionId,
    timeout: Option<Duration>,
) -> io::Result<()> {
    let mut wait = timeout;
    if let Some(side) = server.export().switch().and_then(Switch::poll_source) {
        let mut fds = server.poll_fds();
        fds.push(side);
        let limit = timeout.map(|t| t.try_into().expect("bounded portal wait"));
        match poll(&mut fds, limit.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(e.into()),
        }
        wait = Some(Duration::ZERO);
    }
    server.turn(wait)?;
    if server.connection_count() != 0 {
        local_transport::progress(server, id)?;
    }
    Ok(())
}
