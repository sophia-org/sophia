use super::*;
use crate::launch_authentication::grants::Life;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_runtime::{EndpointGrantLease, local_transport::Pool};
use std::{
    fs, io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::fs::PermissionsExt,
    },
};

pub(super) struct Listener {
    pub(super) socket: OwnedFd,
    pub(super) life: Arc<Life>,
    pool: Pool,
    grant: EndpointGrantLease,
    #[cfg(feature = "portal-transport")]
    pub(super) portal: EndpointGrantLease,
    #[cfg(feature = "portal-transport")]
    pub(super) objects: Arc<PortalObjectRecipient>,
}

impl Listener {
    pub(super) fn bind(
        endpoints: &[ClientEndpoint],
        inspection: &ApprovedEndpoint,
        #[cfg(feature = "portal-transport")] portal: &ApprovedEndpoint,
        #[cfg(feature = "portal-transport")] objects: &Arc<PortalObjectRecipient>,
        (life, pool): (Arc<Life>, Pool),
    ) -> io::Result<Self> {
        let endpoint = endpoints
            .iter()
            .find(|e| e.grant.endpoint().service == inspection.service)
            .ok_or(io::ErrorKind::NotFound)?;
        let directory = fs::File::open(endpoint.view.directory())?;
        #[cfg(feature = "portal-transport")]
        let recipient = endpoints
            .iter()
            .find(|e| {
                e.grant.endpoint().service == portal.service
                    && e.grant.endpoint().scope.namespace == objects.namespace()
                    && e.view.directory() == endpoint.view.directory()
            })
            .ok_or(io::ErrorKind::NotFound)?;
        let path = format!("/proc/self/fd/{}/transport", directory.as_raw_fd());
        let socket = net::socket_with(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            None,
        )?;
        net::bind(&socket, &SocketAddrUnix::new(path.as_str())?)?;
        if let Err(error) = fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .and_then(|_| net::listen(&socket, 4).map_err(io::Error::from))
        {
            let _ = fs::remove_file(path);
            return Err(error);
        }
        Ok(Self {
            socket,
            life,
            pool,
            grant: endpoint.grant.clone(),
            #[cfg(feature = "portal-transport")]
            portal: recipient.grant.clone(),
            #[cfg(feature = "portal-transport")]
            objects: objects.clone(),
        })
    }

    pub(super) fn accept(&self, connections: &mut [Connection]) -> io::Result<()> {
        // Across all connections sharing this granted directory, never retain an
        // unmatched channel or let a stream of attempts monopolize a turn.
        for _ in 0..4 {
            let (side, addr) = match net::acceptfrom_with(
                &self.socket,
                SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            ) {
                Ok(pair) => pair,
                Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INTR) => break,
                Err(e) => return Err(e.into()),
            };
            let Some(addr) = addr.and_then(|a| SocketAddrUnix::try_from(a).ok()) else {
                continue;
            };
            let Some(name) = addr.abstract_name() else {
                continue;
            };
            let mut matching = connections.iter_mut().filter(|c| match c {
                Connection::Inspection(c) => c.matches_transport(name),
                #[cfg(feature = "portal-transport")]
                Connection::Portal(c) => c.matches_transport(name),
                #[cfg(not(feature = "portal-transport"))]
                Connection::Portal(_) => false,
                Connection::Application(_) | Connection::Services(_) => false,
                #[cfg(all(test, t461_slot))]
                Connection::Trial(_) => false,
            });
            if let Some(connection) = matching.next()
                && matching.next().is_none()
            {
                match connection {
                    Connection::Inspection(c) => {
                        let _ = c.bind_transport(&self.pool, &self.grant, side);
                    }
                    #[cfg(feature = "portal-transport")]
                    Connection::Portal(c) => {
                        let _ = c.bind_transport(&self.pool, &self.portal, side);
                    }
                    #[cfg(not(feature = "portal-transport"))]
                    Connection::Portal(_) => {}
                    Connection::Application(_) | Connection::Services(_) => {}
                    #[cfg(all(test, t461_slot))]
                    Connection::Trial(_) => {}
                }
            }
        }
        Ok(())
    }
}
