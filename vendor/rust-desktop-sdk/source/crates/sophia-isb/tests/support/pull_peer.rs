use super::*;
use std::{
    io::Read,
    net::Shutdown,
    os::{
        fd::AsFd,
        unix::net::{UnixDatagram, UnixStream},
    },
};

#[test]
fn credentials_must_match_even_with_live_pins() {
    let (role, relay) = UnixStream::pair().unwrap();
    let pins = [
        pin(role.as_raw_fd()).unwrap(),
        pin(relay.as_raw_fd()).unwrap(),
    ];
    let who = [41, 1000, 1001];
    check_peer(who, who, 1000, &pins).unwrap();
    for i in 0..3 {
        let mut changed = who;
        changed[i] += 1;
        assert!(check_peer(who, changed, 1000, &pins).is_err());
    }
    assert!(check_peer(who, who, 1001, &pins).is_err());
    let bad = [u32::MAX, 1000, 1001];
    assert!(check_peer(bad, bad, 1000, &pins).is_err());
    let hidden = [0, 1000, 1001];
    check_peer(hidden, hidden, 1000, &pins).unwrap();
    let fake = [OwnedFd::from(role), OwnedFd::from(relay)];
    assert!(check_peer(hidden, hidden, 1000, &fake).is_err());
}

#[test]
fn two_live_streams_remain_silent_and_open() {
    let (role, mut a) = UnixStream::pair().unwrap();
    let (relay, mut b) = UnixStream::pair().unwrap();
    let uid = rustix::process::geteuid().as_raw();
    let _pins = ExclusivePanel::session_pins(role.as_fd(), relay.as_fd(), uid).unwrap();
    for other in [&mut a, &mut b] {
        other.set_nonblocking(true).unwrap();
        assert_eq!(
            other.read(&mut [0]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }
}

#[test]
fn invalid_relay_and_either_hangup_are_refused() {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener};
    let uid = rustix::process::geteuid().as_raw();
    let (role, _keep) = UnixStream::pair().unwrap();
    let (dgram, _peer) = UnixDatagram::pair().unwrap();
    let addr =
        SocketAddr::from_abstract_name(format!("sp1-invalid-{}", std::process::id())).unwrap();
    let listener = UnixListener::bind_addr(&addr).unwrap();
    for fd in [
        -1,
        0,
        1,
        2,
        role.as_raw_fd(),
        i32::MAX,
        dgram.as_raw_fd(),
        listener.as_raw_fd(),
    ] {
        assert!(PullSource::session_pins(role.as_fd(), fd, uid).is_err());
    }
    for which in 0..2 {
        for half in [true, false] {
            let (role, a) = UnixStream::pair().unwrap();
            let (relay, b) = UnixStream::pair().unwrap();
            let (end, _open) = if which == 0 { (a, b) } else { (b, a) };
            if half {
                end.shutdown(Shutdown::Write).unwrap();
            } else {
                drop(end);
            }
            assert!(PullSource::session_pins(role.as_fd(), relay.as_raw_fd(), uid).is_err());
        }
    }
}
