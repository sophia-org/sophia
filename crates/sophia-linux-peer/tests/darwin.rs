#![cfg(target_os = "macos")]

use sophia_linux_peer::{self as peer, wait_socket};
use std::io::{ErrorKind::Unsupported, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

#[test]
fn a_path_connector_has_credentials_but_no_pidfd() {
    let path = std::env::temp_dir().join(format!("sophia-peer-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let _client = UnixStream::connect(&path).unwrap();
    let (stream, _) = listener.accept().unwrap();
    std::fs::remove_file(path).unwrap();
    let fd = stream.as_fd();
    let (pid, uid, gid) = peer::socket_peer_credentials(fd).unwrap();
    assert_eq!(pid as u32, std::process::id());
    // SAFETY: these queries only read our effective credentials.
    assert_eq!((uid, gid), unsafe { (libc::geteuid(), libc::getegid()) });
    assert_eq!(peer::socket_peer_uid(fd, pid as u32).unwrap(), uid);
    assert!(peer::socket_peer_uid(fd, 0).is_err());
    assert_eq!(peer::socket_peer_pidfd(fd).unwrap_err().kind(), Unsupported);
}

#[test]
fn unsupported_custody_fails_before_receiving_or_mapping() {
    let (mut receiver, mut sender) = UnixStream::pair().unwrap();
    sender.write_all(b"x").unwrap();
    let mut byte = [0];
    let fd = receiver.as_fd();
    assert_eq!(
        peer::receive_rights(fd, &mut byte).err().unwrap().kind(),
        Unsupported
    );
    assert_eq!(
        peer::recv_plain(fd, &mut byte, false).unwrap_err().kind(),
        Unsupported
    );
    receiver.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"x");
    assert_eq!(
        peer::SealedMapping::map(receiver.into(), 1)
            .err()
            .unwrap()
            .kind(),
        Unsupported
    );
    for bind in [
        peer::bind_login_on_exec,
        peer::bind_service_on_exec,
        peer::cloexec_inherited_fds_on_exec,
    ] {
        let mut command = std::process::Command::new("/usr/bin/true");
        bind(&mut command);
        assert_eq!(
            command.spawn().unwrap_err().raw_os_error(),
            Some(libc::ENOTSUP)
        );
    }
}

#[test]
fn paused_input_survives_half_close_and_notices_wake_and_departure() {
    let (mut stream, mut client) = UnixStream::pair().unwrap();
    let (wake, mut notifier) = UnixStream::pair().unwrap();
    let wait = || {
        wait_socket(
            stream.as_fd(),
            wake.as_fd(),
            Some(Instant::now() + Duration::from_millis(50)),
        )
        .unwrap()
    };
    client.write_all(b"x").unwrap();
    let quiet = wait();
    assert!(!quiet.read_closed && !quiet.write_closed && !quiet.notified);
    assert_eq!(quiet.rounds, 1);
    client.shutdown(Shutdown::Write).unwrap();
    let half = wait();
    assert!(half.read_closed && !half.write_closed && !half.notified);
    assert!(half.rounds <= 2);
    notifier.write_all(b"n").unwrap();
    assert!(wait().notified);
    drop(client);
    assert!(wait().write_closed);
    let mut byte = [0];
    stream.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"x");
}
