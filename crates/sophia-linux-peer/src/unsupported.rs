//! The arm of every host without an implementation: each operation refuses and
//! touches nothing. A host leaves this arm only with a test that ran on it.
//! `tests/unsupported.rs` compiles this same file, so it runs on every host.
use std::io;
use std::os::fd::{BorrowedFd, OwnedFd};

pub fn socket_peer_credentials(_socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn wake_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Err(io::ErrorKind::Unsupported.into())
}
