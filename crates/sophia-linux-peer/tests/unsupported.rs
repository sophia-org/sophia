//! The arm for hosts without an implementation, exercised on this one.
use std::io::ErrorKind::Unsupported;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;

#[path = "../src/unsupported.rs"]
mod unsupported;

#[test]
fn credentials_refuse() {
    let (stream, _peer) = UnixStream::pair().unwrap();
    let error = unsupported::socket_peer_credentials(stream.as_fd()).unwrap_err();
    assert_eq!(error.kind(), Unsupported);
}

#[test]
fn wake_pair_refuses() {
    assert_eq!(unsupported::wake_pair().unwrap_err().kind(), Unsupported);
}
