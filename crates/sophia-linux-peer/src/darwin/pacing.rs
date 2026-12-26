//! A private timer for the fixed, headless frame producer.
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    ptr,
    time::{Duration, Instant},
};

pub struct FrameTimer(OwnedFd);

impl FrameTimer {
    pub fn new() -> io::Result<Self> {
        // SAFETY: a successful call creates one owned queue.
        let fd = unsafe { libc::kqueue() };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: this queue is private to the producer.
        let queue = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: this command takes a scalar flag on a live descriptor.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(queue))
    }

    /// Recompute the remaining delay after interruption. A one-shot timer
    /// cannot accumulate a backlog of wakes while Session holds the reply.
    pub fn wait_until(&mut self, due: Instant) -> io::Result<()> {
        while let Some(delay) = due.checked_duration_since(Instant::now()) {
            if delay.is_zero() {
                return Ok(());
            }
            if delay > Duration::from_secs(1) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let change = libc::kevent {
                ident: 1,
                filter: libc::EVFILT_TIMER,
                flags: libc::EV_ADD | libc::EV_ONESHOT,
                fflags: libc::NOTE_NSECONDS | libc::NOTE_CRITICAL,
                data: delay.as_nanos() as isize,
                udata: ptr::null_mut(),
            };
            let mut event = change;
            let timeout = libc::timespec {
                tv_sec: 2,
                tv_nsec: 0,
            };
            // SAFETY: one change, one separate event and a bounded timeout.
            let n =
                unsafe { libc::kevent(self.0.as_raw_fd(), &change, 1, &mut event, 1, &timeout) };
            if n < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            if n == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if event.flags & libc::EV_ERROR != 0 {
                return Err(io::Error::from_raw_os_error(event.data as i32));
            }
            if event.filter != libc::EVFILT_TIMER || event.ident != 1 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        Ok(())
    }
}
