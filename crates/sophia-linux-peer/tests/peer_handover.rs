//! The process that writes a byte need not be the one that connected.
//! Keep both processes alive and the server endpoint unchanged throughout.
#![cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]

use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::time::Duration;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn check_connector(server: &UnixStream, writer: u32) -> (i32, u32, u32) {
    let connector = std::process::id();
    // SAFETY: these calls only return the connector's effective IDs.
    let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
    let fd = server.as_fd();
    let credentials = sophia_linux_peer::socket_peer_credentials(fd).unwrap();
    assert_eq!(credentials, (connector as i32, uid, gid));
    if writer != connector {
        assert!(sophia_linux_peer::socket_peer_uid(fd, writer).is_err());
    }
    credentials
}

// The raw PID and opaque audit token follow the last user on Darwin.
// Neither can supply the connector that 9P asks for.
#[cfg(target_os = "macos")]
fn check_connector(server: &UnixStream, writer: u32) -> [u32; 8] {
    use std::io::ErrorKind::Unsupported;
    use std::os::fd::AsRawFd;

    fn option<const N: usize>(socket: &UnixStream, name: libc::c_int) -> [u32; N] {
        let mut words = [0; N];
        let mut len = size_of_val(&words) as libc::socklen_t;
        // SAFETY: words holds exactly len writable bytes for this query.
        let result = unsafe {
            libc::getsockopt(
                socket.as_raw_fd(),
                libc::SOL_LOCAL,
                name,
                words.as_mut_ptr().cast(),
                &mut len,
            )
        };
        assert_eq!(result, 0, "{}", std::io::Error::last_os_error());
        assert_eq!(len as usize, size_of_val(&words));
        words
    }

    let fd = server.as_fd();
    assert_eq!(
        sophia_linux_peer::socket_peer_credentials(fd)
            .unwrap_err()
            .kind(),
        Unsupported
    );
    assert_eq!(
        sophia_linux_peer::socket_peer_uid(fd, writer)
            .unwrap_err()
            .kind(),
        Unsupported
    );
    assert_eq!(option(server, libc::LOCAL_PEERPID), [writer]);
    option(server, libc::LOCAL_PEERTOKEN)
}

#[test]
fn handing_over_a_connected_socket_does_not_change_its_connector() {
    let parent = std::process::id();
    let path = std::env::temp_dir().join(format!("sophia-handover-{parent}"));
    let listener = UnixListener::bind(&path).unwrap();
    let mut client = UnixStream::connect(&path).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    std::fs::remove_file(path).unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let original = check_connector(&server, parent);

    // The parent keeps its copy. The child writes to the socket through stdout.
    let mut child = Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(OwnedFd::from(client.try_clone().unwrap()))
        .spawn()
        .unwrap();
    let mut byte = [0];
    child.stdin.as_mut().unwrap().write_all(b"c").unwrap();
    server.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"c");
    let inherited = check_connector(&server, child.id());

    client.write_all(b"p").unwrap();
    server.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"p");
    let restored = check_connector(&server, parent);
    assert!(child.wait().unwrap().success());
    assert_eq!(restored, original);
    #[cfg(target_os = "macos")]
    assert_ne!(inherited, original);
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    assert_eq!(inherited, original);
}
