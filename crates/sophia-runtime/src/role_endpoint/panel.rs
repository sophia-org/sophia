//! A resident trial owns a new listener. Keep the ordinary listener
//! unchanged so a successor negotiates afresh with its usual transport.
use super::*;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_linux_peer::byte_stream;

pub(crate) fn byte_listener(path: &Path) -> io::Result<UnixListener> {
    let fd = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC,
        None,
    )?;
    byte_stream::restrict(fd.as_fd())?;
    net::bind(&fd, &SocketAddrUnix::new(path)?)?;
    let result = (|| {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        net::listen(&fd, 4)?;
        byte_stream::verify(fd.as_fd())?;
        Ok(UnixListener::from(fd))
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

impl RoleEndpoint {
    pub(crate) fn prepare_panel(&mut self) -> Result<(), RoleEndpointError> {
        if self.role != PolicyRole::Shell || self.active_peer.is_some() || self.ordinary.is_some() {
            return Err(RoleEndpointError::PeerNotAuthorized);
        }
        let path = self.directory.join("t533.9p");
        let listener = byte_listener(&path)
            .map_err(|e| RoleEndpointError::Io(format!("panel descriptor policy: {e}")))?;
        self.ordinary = Some((
            std::mem::replace(&mut self.socket_path, path),
            std::mem::replace(&mut self.listener, listener),
        ));
        self.expected_pid = None;
        Ok(())
    }

    pub(crate) fn has_panel_listener(&self) -> bool {
        self.ordinary.is_some()
    }

    pub(crate) fn restore_ordinary(&mut self) {
        if let Some((path, listener)) = self.ordinary.take() {
            let _ = fs::remove_file(&self.socket_path);
            self.socket_path = path;
            self.listener = listener;
            self.expected_pid = None;
        }
    }
}
