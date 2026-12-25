use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

// A full socket already carries a wake. Server::turn drains it to EAGAIN
// and rechecks the stop flag and blocked reads, just as for the pipe.
pub(super) fn wake_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let (reader, writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    writer.set_nonblocking(true)?;
    Ok((reader.into(), writer.into()))
}
