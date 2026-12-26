use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{RecvFlags, recv};
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::time::Duration;

// Darwin rejects SO_RCVTIMEO and SO_SNDTIMEO after disconnect, even
// while the peer's final reply is still in the socket receive queue.
fn disconnected(stream: &UnixStream, error: &io::Error) -> bool {
    if error.raw_os_error() != Some(rustix::io::Errno::INVAL.raw_os_error()) {
        return false;
    }
    let mut fds = [PollFd::new(stream, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(1))
        && fds[0].revents().contains(PollFlags::HUP)
}

pub(crate) fn read(
    mut stream: &UnixStream,
    buffer: &mut [u8],
    left: Duration,
) -> io::Result<usize> {
    match stream.set_read_timeout(Some(left)) {
        Ok(()) => stream.read(buffer),
        Err(e) if disconnected(stream, &e) => {
            // Never issue a blocking read if the deadline could not be set.
            Ok(recv(stream, buffer, RecvFlags::DONTWAIT)?.0)
        }
        Err(e) => Err(e),
    }
}

// Never attempt a blocking write without its timeout. A failed setup
// on a hung-up socket is a disconnect, even before the first write.
pub(crate) fn set_write(stream: &UnixStream, left: Duration) -> io::Result<()> {
    match stream.set_write_timeout(Some(left)) {
        Err(e) if disconnected(stream, &e) => Err(io::ErrorKind::BrokenPipe.into()),
        other => other,
    }
}

// Only used when switching a pipeline to nonblocking operation.
pub(crate) fn clear(stream: &UnixStream) -> io::Result<()> {
    for set in [UnixStream::set_read_timeout, UnixStream::set_write_timeout] {
        if let Err(e) = set(stream, None)
            && !disconnected(stream, &e)
        {
            return Err(e);
        }
    }
    Ok(())
}
