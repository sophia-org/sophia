//! The arm of every host without an implementation: each operation refuses and
//! touches nothing. A host leaves this arm only with a test that ran on it.
//! `tests/unsupported.rs` compiles this same file, so it runs on every host.
use std::io;
use std::os::fd::{BorrowedFd, OwnedFd};

use crate::ReceivedRights;

// On Darwin both LOCAL_PEERPID and LOCAL_PEERTOKEN can change after
// handover. Neither identifies the original connector required by 9P.
pub fn socket_peer_credentials(_socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(not(target_os = "macos"))]
pub fn wake_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Nothing is written: no caller may take what the buffer held for random.
#[cfg(not(target_os = "macos"))]
pub fn random(_bytes: &mut [u8]) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Without it nobody could say that a launched program still lives.
#[cfg(not(target_os = "macos"))]
pub fn child_exit_handle(_child: u32) -> io::Result<OwnedFd> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A caller treats this refusal as a peer that is gone.
#[cfg(not(target_os = "macos"))]
pub fn peer_gone(_socket: BorrowedFd<'_>) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Nothing is read: the descriptors in a message could not be owned safely.
pub fn recv_plain(_socket: BorrowedFd<'_>, _buffer: &mut [u8], _peek: bool) -> io::Result<usize> {
    Err(io::ErrorKind::Unsupported.into())
}

/// As for `recv_plain`.
pub fn receive_rights(_socket: BorrowedFd<'_>, _bytes: &mut [u8]) -> io::Result<ReceivedRights> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Without seals a backing could change or shrink under its reader, so no
/// value of this type exists here.
pub struct SealedMapping(std::convert::Infallible);

impl SealedMapping {
    pub fn map(_file: OwnedFd, _expected_bytes: usize) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn bytes(&self) -> &[u8] {
        match self.0 {}
    }
}

/// The body of a pre-exec hook this host cannot honour: `spawn` fails and the
/// program never runs. Only an errno crosses from the forked child, and ENOSYS
/// is the one that reads as `ErrorKind::Unsupported` on every host.
pub(crate) fn refuse_exec() -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOSYS))
}
