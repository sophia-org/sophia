use super::{UnixStream, X11SetupSocketError, XServerFrontendPeerCredentials};
use std::os::fd::AsFd;

pub(super) fn x11_peer_credentials(
    stream: &UnixStream,
) -> Result<Option<XServerFrontendPeerCredentials>, X11SetupSocketError> {
    let (pid, user_id, group_id) = sophia_linux_peer::socket_peer_credentials(stream.as_fd())
        .map_err(|error| X11SetupSocketError::new(format!("X11 peer credentials: {error}")))?;
    Ok(Some(XServerFrontendPeerCredentials {
        process_id: pid as u32,
        user_id,
        group_id,
        // A task name captured later from a numeric PID cannot pin the peer.
        process_start_time: None,
    }))
}
