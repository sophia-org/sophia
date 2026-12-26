#![cfg(target_os = "macos")]

#[path = "../src/darwin_socket.rs"]
mod darwin_socket;

#[test]
fn stream_has_both_flags_before_connect() {
    use rustix::fs::{OFlags, fcntl_getfl};
    use rustix::io::{FdFlags, fcntl_getfd};
    let fd = darwin_socket::unix_socket(rustix::net::SocketType::STREAM).unwrap();
    assert!(fcntl_getfd(&fd).unwrap().contains(FdFlags::CLOEXEC));
    assert!(fcntl_getfl(&fd).unwrap().contains(OFlags::NONBLOCK));
}
