//! Linux socket options for the private panel trial.
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};

const RIGHTS: libc::c_int = linux_raw_sys::net::SO_PASSRIGHTS as libc::c_int;
const SIZE: libc::socklen_t = size_of::<libc::c_int>() as libc::socklen_t;

/// Refuse incoming descriptors from the outset. Set on a fresh socket
/// before listen or connect. An unknown option is a setup error.
pub fn restrict(fd: BorrowedFd<'_>) -> io::Result<()> {
    let off: libc::c_int = 0;
    // SAFETY: the borrowed socket and the integer of size SIZE live across the call.
    let result = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            RIGHTS,
            (&raw const off).cast(),
            SIZE,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    verify(fd)
}

/// A connection inherits the listener setting at connect, before accept.
/// Read it back without trying to repair an unprotected receive queue.
pub fn verify(fd: BorrowedFd<'_>) -> io::Result<()> {
    let mut value: libc::c_int = -1;
    let mut len = SIZE;
    // SAFETY: both outputs are writable for their full lengths throughout.
    let result = unsafe {
        libc::getsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            RIGHTS,
            (&raw mut value).cast(),
            &mut len,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: F_GETFD takes no third argument and the descriptor is borrowed.
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFD) };
    if flags == -1 {
        return Err(io::Error::last_os_error());
    }
    if len != SIZE || value != 0 || flags & libc::FD_CLOEXEC == 0 {
        return Err(io::Error::other("missing byte stream protection"));
    }
    Ok(())
}
