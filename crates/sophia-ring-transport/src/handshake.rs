//! Descriptor exchange after the private, authenticated 9P cutover barrier.
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::{
    fs::File,
    io::{self, IoSlice},
    mem::MaybeUninit,
    os::fd::AsFd,
    os::unix::net::UnixStream,
};

pub fn send_mapping(socket: &UnixStream, file: &File) -> io::Result<()> {
    let rights = [file.as_fd()];
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut storage);
    if !control.push(SendAncillaryMessage::ScmRights(&rights)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    match sendmsg(
        socket,
        &[IoSlice::new(b"R")],
        &mut control,
        SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
    )? {
        1 => Ok(()),
        _ => Err(io::ErrorKind::WriteZero.into()),
    }
}

/// Linux may return ordinary stream bytes preceding the single SCM_RIGHTS
/// marker in the same recvmsg. They still belong to the old 9P stream.
pub fn receive_mapping(
    socket: &UnixStream,
    buffer: &mut [u8],
) -> io::Result<(usize, Option<File>)> {
    let mut r = sophia_linux_peer::receive_rights(socket.as_fd(), buffer)?;
    match (r.bytes, r.count) {
        (0, _) => Err(io::ErrorKind::UnexpectedEof.into()),
        (n, 0) => Ok((n, None)),
        (n, 1) if buffer[n - 1] == b'R' => Ok((
            n - 1,
            Some(File::from(
                r.descriptors[0].take().ok_or(io::ErrorKind::InvalidData)?,
            )),
        )),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}
