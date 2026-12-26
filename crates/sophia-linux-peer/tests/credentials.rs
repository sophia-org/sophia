#![cfg(target_os = "linux")]
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};

#[test]
fn credentials_of_a_pair_and_a_connection_are_this_process() {
    // SAFETY: both calls only return this process's identity.
    let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("sophia-credentials-{pid}"));
    let listener = UnixListener::bind(&path).unwrap();
    let client = UnixStream::connect(&path).unwrap();
    let (accepted, _) = listener.accept().unwrap();
    std::fs::remove_file(&path).unwrap();
    let (left, right) = UnixStream::pair().unwrap();
    for socket in [&client, &accepted, &left, &right] {
        let socket = socket.as_fd();
        assert_eq!(
            sophia_linux_peer::socket_peer_credentials(socket).unwrap(),
            (pid as i32, uid, gid)
        );
        assert_eq!(
            sophia_linux_peer::socket_peer_uid(socket, pid).unwrap(),
            uid
        );
        // Another PID, or the 0 of an invisible connector, is refused.
        for other in [0, pid + 1] {
            assert_eq!(
                sophia_linux_peer::socket_peer_uid(socket, other)
                    .unwrap_err()
                    .to_string(),
                "process identity does not name the socket peer"
            );
        }
    }
}

#[test]
fn a_descriptor_without_a_peer_has_no_credentials() {
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(
        sophia_linux_peer::socket_peer_credentials(file.as_fd())
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ENOTSOCK)
    );
}
