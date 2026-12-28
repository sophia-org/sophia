//! A single outgoing sheet socket. The role owner supplies the live 9P
//! connection. This check establishes kernel identity, never a grant.
use crate::{byte_stream, peer_gone, socket_peer_pidfd};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub struct Listener {
    socket: OwnedFd,
    path: PathBuf,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub struct Peer {
    socket: OwnedFd,
    process: OwnedFd,
}

const FLAGS: SocketFlags = SocketFlags::CLOEXEC.union(SocketFlags::NONBLOCK);

impl Listener {
    /// Only inside the role's private directory. Never unlink on a failed bind.
    pub fn bind(path: &Path) -> io::Result<Self> {
        let socket = net::socket_with(AddressFamily::UNIX, SocketType::SEQPACKET, FLAGS, None)?;
        byte_stream::restrict(socket.as_fd())?;
        net::bind(&socket, &SocketAddrUnix::new(path)?)?;
        let listener = Self {
            socket,
            path: path.to_owned(),
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        net::listen(&listener.socket, 1)?;
        byte_stream::verify(listener.socket.as_fd())?;
        Ok(listener)
    }

    /// A missing or foreign first connector spends this listener too.
    pub fn join(self, control: BorrowedFd<'_>) -> io::Result<Peer> {
        let socket = net::accept_with(&self.socket, FLAGS)?;
        byte_stream::verify(control)?;
        byte_stream::verify(socket.as_fd())?;
        // The existing matcher pins both connectors, checks socket kinds
        // and compares live credentials, including pidfs for hidden PIDs.
        sophia_ring_transport::local::same_peer(control, socket.as_fd())?;
        if peer_gone(control)? {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let process = socket_peer_pidfd(socket.as_fd())?;
        let peer = Peer { socket, process };
        peer.checked_socket()?;
        Ok(peer)
    }
}

impl Peer {
    /// Recheck on the worker just before the only send. Never retain a
    /// duplicate of the control socket that could hold 9P open on teardown.
    pub fn checked_socket(&self) -> io::Result<BorrowedFd<'_>> {
        let mut pending = [
            PollFd::new(&self.process, PollFlags::IN),
            // There is no panel-to-owner message on this socket.
            PollFd::new(&self.socket, PollFlags::IN | PollFlags::RDHUP),
        ];
        if poll(&mut pending, Some(&Timespec::default()))? != 0 {
            return Err(io::ErrorKind::NotConnected.into());
        }
        Ok(self.socket.as_fd())
    }
}
