//! Darwin socket metadata and explicit refusal of unavailable guarantees.
use crate::{ReceivedRights, SealedMapping};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};

mod frames;
mod launch;
pub use frames::{FRAME_BYTES, FrameInbox, FrameOffer, publish_ring_entry, publish_snapshot};
mod spawn;
pub use spawn::DarwinProcess;
mod pacing;
pub use pacing::FrameTimer;
mod usage;
pub use usage::resident_bytes;
mod wait;
pub use launch::DarwinChild;
pub use wait::{SocketEvents, wait_socket};

/// Connection metadata only. The caller still has to pin the live launch.
pub fn socket_peer_credentials(socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    let mut pid: libc::pid_t = 0;
    let mut length = size_of::<libc::pid_t>() as libc::socklen_t;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: all output pointers name live scalars of the requested types.
    unsafe {
        if libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &mut length,
        ) != 0
            || libc::getpeereid(socket.as_raw_fd(), &mut uid, &mut gid) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    if length as usize != size_of::<libc::pid_t>() || pid <= 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "LOCAL_PEERPID"));
    }
    Ok((pid, uid, gid))
}

// Even a plain receive must account for unexpected rights before returning.
// Darwin's stream probe could not confirm cleanup on ancillary truncation.
pub fn recv_plain(_socket: BorrowedFd<'_>, _buffer: &mut [u8], _peek: bool) -> io::Result<usize> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn receive_rights(_socket: BorrowedFd<'_>, _bytes: &mut [u8]) -> io::Result<ReceivedRights> {
    Err(io::ErrorKind::Unsupported.into())
}

impl SealedMapping {
    pub fn map(_file: OwnedFd, _expected_bytes: usize) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

// These run in pre_exec. Return a raw error without allocating or
// substituting a weaker launch policy.
pub(super) fn set_no_new_privs() -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
}

pub(super) fn set_parent_death_kill() -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
}

pub(super) fn mark_non_stdio_cloexec() -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
}
