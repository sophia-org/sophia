use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};
use rustix::net::{AddressFamily, SocketType, socket};
use std::os::fd::OwnedFd;

// macOS lacks atomic socket flags. A concurrent fork between socket and
// F_SETFD can leave a descriptor open across exec in the child. The SDK
// launches no processes. Multithreaded 9P and image callers must exclude
// inheriting launches during setup. Namespace directory opens are Linux-only.
pub(crate) fn unix_socket(kind: SocketType) -> rustix::io::Result<OwnedFd> {
    let fd = socket(AddressFamily::UNIX, kind, None)?;
    // Set close-on-exec first. OwnedFd closes on any get or set failure.
    fcntl_setfd(&fd, fcntl_getfd(&fd)? | FdFlags::CLOEXEC)?;
    fcntl_setfl(&fd, fcntl_getfl(&fd)? | OFlags::NONBLOCK)?;
    Ok(fd)
}
