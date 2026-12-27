//! What `peer_gone` answers on each implemented host. Beside each answer stands
//! a plausible detector that gets the same case wrong, so no case passes for a
//! reason other than the one it names.
//!
//! The first three cases are the Mini's (commit 2570505ae, `driver_darwin.rs`),
//! taken here at the socket. Darwin raises POLLHUP for a half-close, so its
//! detector asks for POLLIN and accepts nothing else. That detector is wrong on
//! Linux and FreeBSD, which report a half-close only through POLLRDHUP.
#![cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A fork elsewhere holds a copy of a peer's end until its exec.
static FORKS: Mutex<()> = Mutex::new(());

/// One failed case must not fail the others.
fn no_forks() -> MutexGuard<'static, ()> {
    FORKS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn gone(socket: &impl AsFd) -> bool {
    sophia_linux_peer::peer_gone(socket.as_fd()).unwrap()
}

fn events(socket: &impl AsRawFd, interest: libc::c_short) -> libc::c_short {
    let mut state = libc::pollfd {
        fd: socket.as_raw_fd(),
        events: interest,
        revents: 0,
    };
    // SAFETY: poll receives one live initialized descriptor record.
    assert!(unsafe { libc::poll(&mut state, 1, 0) } >= 0);
    state.revents
}

/// Wrong: takes any readiness for a hangup.
fn readable_means_gone(socket: &impl AsRawFd) -> bool {
    events(socket, libc::POLLIN) != 0
}

/// Wrong: master's check off Linux before `peer_gone`.
fn no_interest(socket: &impl AsRawFd) -> bool {
    events(socket, 0) != 0
}

/// Read interest alone misses a half-close on Linux and FreeBSD.
fn read_hangup(socket: &impl AsRawFd) -> bool {
    !matches!(events(socket, libc::POLLIN), 0 | libc::POLLIN)
}

/// Wrong: a byte still queued hides the end behind it.
fn peek(socket: &impl AsRawFd) -> bool {
    let mut byte = 0_u8;
    // SAFETY: recv fills at most the one live byte named here.
    let count = unsafe {
        libc::recv(
            socket.as_raw_fd(),
            (&raw mut byte).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    count == 0 || count < 0 && std::io::Error::last_os_error().kind() != ErrorKind::WouldBlock
}

#[test]
fn an_unread_request_is_not_a_hangup_and_stays_unread() {
    let _guard = no_forks();
    let (mut socket, mut peer) = UnixStream::pair().unwrap();
    assert!(!gone(&socket));
    peer.write_all(b"x").unwrap();
    assert!(!gone(&socket));
    assert!(readable_means_gone(&socket));
    let mut byte = [0];
    socket.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"x");
}

#[test]
fn end_of_input_behind_unread_bytes_is_gone() {
    let _guard = no_forks();
    let (socket, mut peer) = UnixStream::pair().unwrap();
    peer.write_all(b"x").unwrap();
    assert!(!gone(&socket));
    peer.shutdown(Shutdown::Write).unwrap();
    assert!(gone(&socket));
    assert!(!no_interest(&socket) && !peek(&socket));
    assert_eq!(read_hangup(&socket), cfg!(target_os = "macos"));
}

#[test]
fn close_behind_unread_bytes_is_gone() {
    let _guard = no_forks();
    let (socket, mut peer) = UnixStream::pair().unwrap();
    peer.write_all(b"x").unwrap();
    assert!(!gone(&socket));
    drop(peer);
    assert!(gone(&socket));
    assert!(!peek(&socket));
}

#[test]
fn a_half_closed_peer_is_gone_even_while_it_still_reads() {
    let _guard = no_forks();
    let (mut socket, mut peer) = UnixStream::pair().unwrap();
    assert!(!gone(&socket));
    peer.shutdown(Shutdown::Write).unwrap();
    assert!(gone(&socket));
    assert!(!no_interest(&socket));
    assert_eq!(read_hangup(&socket), cfg!(target_os = "macos"));
    let mut byte = [0];
    socket.write_all(b"r").unwrap();
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"r");
    // Our own half-close says nothing about the peer.
    let (socket, _peer) = UnixStream::pair().unwrap();
    socket.shutdown(Shutdown::Write).unwrap();
    assert!(!gone(&socket));
}

#[test]
fn a_peer_that_stopped_reading_can_still_send() {
    let _guard = no_forks();
    let (mut socket, mut peer) = UnixStream::pair().unwrap();
    peer.shutdown(Shutdown::Read).unwrap();
    assert!(!gone(&socket));
    peer.write_all(b"r").unwrap();
    assert!(!gone(&socket));
    let mut byte = [0];
    socket.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"r");
}

#[test]
fn a_reset_with_unread_bytes_on_both_sides_is_gone() {
    let _guard = no_forks();
    let (mut socket, mut peer) = UnixStream::pair().unwrap();
    socket.write_all(b"unread by the peer").unwrap();
    peer.write_all(b"unread by us").unwrap();
    assert!(!gone(&socket));
    drop(peer);
    assert!(gone(&socket));
    assert!(!peek(&socket));
    // Only Linux reports the discarded bytes as an error.
    assert_eq!(
        events(&socket, 0) & libc::POLLERR != 0,
        cfg!(target_os = "linux")
    );
}

/// `peer_gone` is not a type check. These pin the answers its contract
/// disclaims: Linux calls a file present, FreeBSD rejects the question.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[test]
fn a_descriptor_that_is_not_a_socket_has_no_portable_answer() {
    let _guard = no_forks();
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(gone(&file), cfg!(target_os = "freebsd"));
    assert_eq!(
        events(&file, libc::POLLRDHUP) & libc::POLLNVAL != 0,
        cfg!(target_os = "freebsd")
    );
}

#[test]
fn the_last_writer_closing_on_an_anonymous_pipe_and_a_darwin_fifo() {
    let _guard = no_forks();
    let (reader, writer) = sophia_linux_peer::wake_pair().unwrap();
    assert!(!gone(&reader));
    drop(writer);
    assert!(peek(&reader), "recv accepted a pipe");
    #[cfg(target_os = "macos")]
    // SAFETY: only test availability of the NUL-terminated symbol.
    if unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"pipe2".as_ptr()) }.is_null() {
        assert!(!gone(&reader));
        assert_eq!(std::fs::File::from(reader).read(&mut [0]).unwrap(), 0);
        return;
    }
    assert!(gone(&reader));
}

#[test]
fn a_peer_process_is_gone_when_its_last_descriptor_is() {
    let _guard = no_forks();
    for kept in [false, true] {
        let (socket, peer) = UnixStream::pair().unwrap();
        let copy = kept.then(|| peer.try_clone().unwrap());
        // cat waits for input that never comes; the statement ends our copy.
        let mut child = Command::new("cat")
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .spawn()
            .unwrap();
        assert!(!gone(&socket));
        child.kill().unwrap();
        child.wait().unwrap();
        // The exit alone is the wrong signal when a copy survives.
        assert_eq!(gone(&socket), !kept);
        drop(copy);
        assert!(gone(&socket));
    }
}
