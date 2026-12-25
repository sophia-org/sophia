//! Observe the two halves of a Unix socket without consuming queued bytes.
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::ptr;
use std::time::Instant;

#[derive(Default)]
pub struct SocketEvents {
    pub read_closed: bool,
    pub write_closed: bool,
    pub notified: bool,
    pub rounds: u32,
}

fn watch(fd: BorrowedFd<'_>, filter: i16) -> libc::kevent {
    libc::kevent {
        ident: fd.as_raw_fd() as usize,
        filter,
        flags: libc::EV_ADD | libc::EV_CLEAR,
        fflags: 0,
        data: 0,
        udata: ptr::null_mut(),
    }
}

/// Read readiness alone may just be queued requests. Wait for an EOF on
/// the write filter, a separate notification, or the absolute deadline.
pub fn wait_socket(
    stream: BorrowedFd<'_>,
    wake: BorrowedFd<'_>,
    deadline: Option<Instant>,
) -> io::Result<SocketEvents> {
    // SAFETY: kqueue returns a fresh descriptor on success.
    let raw = unsafe { libc::kqueue() };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this is the only owner of the new queue.
    let queue = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: fcntl only sets flags on the live queue.
    if unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut changes = [
        watch(stream, libc::EVFILT_READ),
        watch(stream, libc::EVFILT_WRITE),
        watch(wake, libc::EVFILT_READ),
    ];
    // Data is deliberately left unread while ingress is paused.
    changes[0].fflags = libc::NOTE_LOWAT;
    changes[0].data = i32::MAX as isize;
    let mut events = changes;
    let mut pending = changes.len() as i32;
    let mut result = SocketEvents::default();
    loop {
        let timeout = deadline.map(|end| {
            let left = end.saturating_duration_since(Instant::now());
            libc::timespec {
                tv_sec: left.as_secs().try_into().unwrap_or(i64::MAX),
                tv_nsec: left.subsec_nanos().into(),
            }
        });
        if timeout.is_some_and(|t| t.tv_sec == 0 && t.tv_nsec == 0) {
            return Ok(result);
        }
        // SAFETY: all filters reference borrowed descriptors. The queue is
        // local to this wait and cannot outlive either borrow. No user data.
        let count = unsafe {
            libc::kevent(
                queue.as_raw_fd(),
                changes.as_ptr(),
                pending,
                events.as_mut_ptr(),
                events.len() as i32,
                timeout.as_ref().map_or(ptr::null(), ptr::from_ref),
            )
        };
        if count < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        let registering = pending != 0;
        pending = 0;
        for event in &events[..count as usize] {
            if event.flags & libc::EV_ERROR != 0 {
                return Err(io::Error::from_raw_os_error(event.data as i32));
            }
            if event.ident == wake.as_raw_fd() as usize {
                if event.flags & libc::EV_EOF != 0 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                result.notified = true;
            } else if event.flags & libc::EV_EOF != 0 {
                result.read_closed |= event.filter == libc::EVFILT_READ;
                result.write_closed |= event.filter == libc::EVFILT_WRITE;
            }
        }
        // Registration alone can report an already writable socket.
        if !registering
            || count == 0
            || result.notified
            || result.write_closed
            || result.read_closed
        {
            result.rounds = result.rounds.saturating_add(1);
        }
        if count == 0 || result.notified || result.write_closed {
            return Ok(result);
        }
    }
}
