#![cfg(target_os = "macos")]

#[path = "../src/darwin_timeout.rs"]
mod timeout;

use std::io::{ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[test]
fn drain_final_bytes_then_observe_eof() {
    let (stream, mut peer) = UnixStream::pair().unwrap();
    peer.write_all(b"reply").unwrap();
    drop(peer);
    let mut bytes = [0; 5];
    let limit = Duration::from_secs(1);
    assert_eq!(timeout::read(&stream, &mut bytes, limit).unwrap(), 5);
    assert_eq!(&bytes, b"reply");
    assert_eq!(timeout::read(&stream, &mut bytes, limit).unwrap(), 0);
    timeout::clear(&stream).unwrap();
}

#[test]
fn live_peer_keeps_deadlines_and_rejects_zero() {
    let (stream, peer) = UnixStream::pair().unwrap();
    let limit = Duration::from_millis(50);
    timeout::set_write(&stream, limit).unwrap();
    assert!(stream.write_timeout().unwrap().is_some());
    assert_eq!(
        timeout::read(&stream, &mut [0], Duration::ZERO)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    // A missed deadline becomes EOF instead of hanging the test runner.
    let (done, wait) = std::sync::mpsc::channel();
    let watchdog = std::thread::spawn(move || {
        let _ = wait.recv_timeout(Duration::from_secs(2));
        drop(peer);
    });
    let error = timeout::read(&stream, &mut [0], limit).unwrap_err();
    assert!(matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut
    ));
    assert!(stream.read_timeout().unwrap().is_some());
    timeout::clear(&stream).unwrap();
    assert_eq!(stream.read_timeout().unwrap(), None);
    assert_eq!(stream.write_timeout().unwrap(), None);
    done.send(()).unwrap();
    watchdog.join().unwrap();
}
