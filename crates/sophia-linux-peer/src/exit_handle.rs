//! A descriptor that turns readable when one child has exited.
use std::io;
#[cfg(not(target_os = "linux"))]
use std::os::fd::AsRawFd;
use std::os::fd::{FromRawFd, OwnedFd};

/// Readable from the exit of the process on, and it stays so. Pass only a child
/// of the caller that it has not waited for: until then the kernel gives its
/// number to no other process, so the handle names exactly that child. An error
/// means that there is nothing to hold; a child that has exited may give one.
pub fn child_exit_handle(child: u32) -> io::Result<OwnedFd> {
    let child = libc::pid_t::try_from(child)
        .ok()
        .filter(|child| *child > 0)
        .ok_or(io::ErrorKind::InvalidInput)?;
    open(child)
}

#[cfg(target_os = "linux")]
fn open(child: libc::pid_t) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open takes two integers and touches no memory of ours.
    let handle = unsafe { libc::syscall(libc::SYS_pidfd_open, child, 0) };
    if handle < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: success returns a fresh close-on-exec descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(handle as i32) })
}

/// A queue with this one event. Nobody takes the event out, so it stays.
#[cfg(any(target_os = "freebsd", target_os = "macos"))]
fn open(child: libc::pid_t) -> io::Result<OwnedFd> {
    // SAFETY: kqueue takes nothing and returns a descriptor or an error.
    let queue = unsafe { libc::kqueue() };
    if queue < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: success returned a fresh descriptor that nothing else owns.
    let queue = unsafe { OwnedFd::from_raw_fd(queue) };
    // SAFETY: the descriptor is live, and the command takes one integer.
    if unsafe { libc::fcntl(queue.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: zero is a valid kevent; the fields that matter follow.
    let mut watch: libc::kevent = unsafe { std::mem::zeroed() };
    watch.ident = child as libc::uintptr_t;
    watch.filter = libc::EVFILT_PROC;
    watch.flags = libc::EV_ADD;
    watch.fflags = libc::NOTE_EXIT;
    // SAFETY: one live change record is read and no event is written.
    let added = unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            &watch,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        )
    };
    if added < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(queue)
}
