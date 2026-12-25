use rustix::net::{SendFlags, sockopt::set_socket_nosigpipe};
use std::os::unix::net::UnixStream;

/// Darwin lacks atomic close-on-exec on incoming rights. Even a zero
/// control buffer failed to report discarded rights in the socket probe.
/// Refuse before reading until descriptor custody is established.
pub fn read_x11_core_request(
    _stream: &mut UnixStream,
    _byte_order: crate::XByteOrder,
    _big_requests: bool,
) -> Result<Option<super::X11ReceivedCoreRequest>, super::X11SetupSocketError> {
    Err(super::X11SetupSocketError::client_failure(
        "X11 request transport unavailable on Darwin",
    ))
}

pub(super) fn send_flags(stream: &UnixStream, descriptors: usize) -> rustix::io::Result<SendFlags> {
    if descriptors != 0 {
        return Err(rustix::io::Errno::NOTSUP);
    }
    set_socket_nosigpipe(stream, true)?;
    Ok(SendFlags::DONTWAIT)
}
