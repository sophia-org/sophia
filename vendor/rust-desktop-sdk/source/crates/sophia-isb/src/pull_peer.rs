//! Linux asm-generic socket options for the x86-64 same-Session check.
//! SO_PEERCRED may legitimately return zero across a PID namespace.
#![allow(unsafe_code)]
use crate::{ExclusivePanel, PullSource};
use std::{
    io,
    os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
};

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn getpeername(fd: i32, addr: *mut std::ffi::c_void, len: *mut u32) -> i32;
    fn poll(fds: *mut PollFd, count: usize, timeout: i32) -> i32;
    fn getsockopt(fd: i32, level: i32, opt: i32, data: *mut std::ffi::c_void, len: *mut u32)
    -> i32;
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn option<const N: usize>(fd: i32, opt: i32) -> io::Result<[u32; N]> {
    let mut data = [0u32; N];
    let mut len = size_of_val(&data) as u32;
    // SAFETY: kernel writes at most len bytes. No ownership of the
    // inherited descriptor is assumed, even if its number is invalid.
    if unsafe { getsockopt(fd, 1, opt, data.as_mut_ptr().cast(), &mut len) } < 0 {
        return Err(io::Error::last_os_error());
    }
    if len as usize != size_of_val(&data) {
        return Err(invalid());
    }
    Ok(data)
}

fn credentials(fd: i32) -> io::Result<[u32; 3]> {
    const SO_TYPE: i32 = 3;
    const SO_PEERCRED: i32 = 17;
    const AF_UNIX: u16 = 1;
    const SOCK_STREAM: u32 = 1;
    let mut family = 0u16;
    let mut len = size_of_val(&family) as u32;
    // SAFETY: only the address family is needed. getpeername truncates
    // to the supplied length and refuses listening or disconnected sockets.
    if unsafe { getpeername(fd, (&raw mut family).cast(), &mut len) } < 0
        || len < size_of_val(&family) as u32
        || family != AF_UNIX
        || option(fd, SO_TYPE)? != [SOCK_STREAM]
    {
        return Err(invalid());
    }
    option(fd, SO_PEERCRED)
}

fn pin(fd: i32) -> io::Result<OwnedFd> {
    const SO_PEERPIDFD: i32 = 77;
    let [raw] = option(fd, SO_PEERPIDFD)?;
    let raw = i32::try_from(raw).map_err(|_| invalid())?;
    // SAFETY: SO_PEERPIDFD installs one fresh descriptor on success.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

fn identity(fd: &OwnedFd) -> io::Result<(u64, u64)> {
    const PID_FS_MAGIC: u64 = 0x50494446;
    if rustix::fs::fstatfs(fd)?.f_type as u64 != PID_FS_MAGIC {
        return Err(invalid());
    }
    let stat = rustix::fs::fstat(fd)?;
    Ok((stat.st_dev, stat.st_ino))
}

fn check_peer(role: [u32; 3], relay: [u32; 3], uid: u32, pins: &[OwnedFd; 2]) -> io::Result<()> {
    if role != relay || role[1] != uid || role[0] > i32::MAX as u32 {
        return Err(invalid());
    }
    if role[0] == 0 && identity(&pins[0])? != identity(&pins[1])? {
        return Err(invalid());
    }
    Ok(())
}

impl ExclusivePanel {
    /// Check that `role` and `relay` reach the same live Session, running as
    /// `uid`, before sending anything on either. Both sockets stay the
    /// caller's; nothing is sent, read or closed.
    ///
    /// The result is one process descriptor per socket. Each polls readable
    /// once that process exits. Keep both until disconnect; dropping them
    /// closes them. An error leaves nothing open.
    ///
    /// # Errors
    /// Fails for anything but two distinct connected Unix streams to one live
    /// process of that user, or on a kernel without `SO_PEERPIDFD`.
    pub fn session_pins(
        role: BorrowedFd<'_>,
        relay: BorrowedFd<'_>,
        uid: u32,
    ) -> io::Result<[OwnedFd; 2]> {
        PullSource::session_pins(role, relay.as_raw_fd(), uid)
    }
}

impl PullSource {
    /// Private fixture only. Keep the inherited relay stable through exit.
    /// Check both pins and both connected channels together before traffic.
    #[doc(hidden)]
    pub fn session_pins(role: BorrowedFd<'_>, relay: i32, uid: u32) -> io::Result<[OwnedFd; 2]> {
        let role = role.as_raw_fd();
        if role < 3 || relay < 3 || relay == role {
            return Err(invalid());
        }
        let a = credentials(role)?;
        let b = credentials(relay)?;
        let pins = [pin(role)?, pin(relay)?];
        check_peer(a, b, uid, &pins)?;
        const POLLIN: i16 = 1;
        const POLLRDHUP: i16 = 0x2000;
        let watch = |fd, events| PollFd {
            fd,
            events,
            revents: 0,
        };
        let mut fds = [
            watch(pins[0].as_raw_fd(), POLLIN),
            watch(pins[1].as_raw_fd(), POLLIN),
            watch(role, POLLRDHUP),
            watch(relay, POLLRDHUP),
        ];
        // SAFETY: fds is writable for the entire poll. HUP, ERR and NVAL
        // also produce a nonzero result. Never read or write the relay.
        if unsafe { poll(fds.as_mut_ptr(), fds.len(), 0) } != 0 {
            return Err(invalid());
        }
        Ok(pins)
    }
}

#[cfg(test)]
#[path = "../tests/support/pull_peer.rs"]
mod tests;
