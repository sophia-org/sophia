//! Single-descriptor packets for control rings and dedicated role channels.
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::{
    fs::File,
    io,
    io::IoSlice,
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd},
};

pub const BYTES: usize = 48;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Offer,
    Ready,
}

impl Direction {
    pub fn packet(self, identity: [u64; 5]) -> io::Result<[u8; BYTES]> {
        if identity.contains(&0) {
            return Err(super::invalid());
        }
        let mut bytes = [0; BYTES];
        bytes[..4].copy_from_slice(&(BYTES as u32).to_le_bytes());
        bytes[4..8].copy_from_slice(match self {
            Self::Offer => b"Q1OF",
            Self::Ready => b"Q1RD",
        });
        for (dst, value) in bytes[8..].chunks_exact_mut(8).zip(identity) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        Ok(bytes)
    }
    pub fn send(self, socket: BorrowedFd<'_>, identity: [u64; 5], file: &File) -> io::Result<()> {
        send_file(socket, &self.packet(identity)?, file)
    }
}

/// The caller must authenticate the dedicated channel and validate the file.
pub fn send_file(socket: BorrowedFd<'_>, data: &[u8], file: &File) -> io::Result<()> {
    let rights = [file.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmRights(&rights)) {
        return Err(super::invalid());
    }
    match sendmsg(
        socket,
        &[IoSlice::new(data)],
        &mut control,
        SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
    )? {
        n if n == data.len() => Ok(()),
        _ => Err(io::ErrorKind::WriteZero.into()),
    }
}

impl Direction {
    pub fn receive(self, socket: BorrowedFd<'_>, identity: [u64; 5]) -> io::Result<File> {
        receive_file(socket, &self.packet(identity)?)
    }
}

/// Require the exact packet and one descriptor. The caller checks its seals and size.
pub fn receive_file<const N: usize>(
    socket: BorrowedFd<'_>,
    expected: &[u8; N],
) -> io::Result<File> {
    let mut bytes = [0; N];
    let mut received = crate::rights::receive_rights(socket, &mut bytes)?;
    if received.bytes != N || &bytes != expected || received.count != 1 {
        return Err(super::invalid());
    }
    Ok(File::from(
        received.descriptors[0].take().ok_or_else(super::invalid)?,
    ))
}
