use super::*;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_linux_peer::{byte_stream, panel_sheet::Listener};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::thread;

const ACTUAL: Layout = Layout {
    width: 30,
    height: 32,
    pitch: 128,
    bytes: BYTES,
};

pub(in crate::panel_exchange) fn paired() -> (Endpoint, OwnedFd, UnixStream, UnixStream) {
    let (role, panel) = UnixStream::pair().unwrap();
    byte_stream::restrict(role.as_fd()).unwrap();
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "live-sheet-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let listener = Listener::bind(&path).unwrap();
    let side = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    net::connect(&side, &SocketAddrUnix::new(&path).unwrap()).unwrap();
    let pin = sophia_linux_peer::socket_peer_pidfd(role.as_fd()).unwrap();
    let supervision = sophia_linux_peer::panel_sheet::Supervision::new(pin, || true);
    let paired = listener.join(role.as_fd()).unwrap();
    (
        Endpoint::supervised(supervision.bind(paired).unwrap(), ACTUAL),
        side,
        role,
        panel,
    )
}

#[test]
fn opening_wakes_once_and_stop_revokes_an_outstanding_reply() {
    for stop in [true, false] {
        let (endpoint, _side, _role, _panel) = paired();
        let wake = Wake::new().unwrap();
        let (mut opening, worker) = opening::channel(wake.notifier());
        assert!(matches!(opening.try_take(), Err(mpsc::TryRecvError::Empty)));
        let until = Instant::now() + LIMIT;
        let task = thread::spawn(move || worker.wait(ACTUAL, until));
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
        let request = opening.try_take().unwrap();
        assert_eq!(request.layout(), ACTUAL);
        assert_eq!(request.until(), until);
        assert!(matches!(
            opening.try_take(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        if stop {
            opening.stop();
        }
        assert_eq!(request.reply(endpoint), !stop);
        assert_eq!(task.join().unwrap().is_some(), !stop);
        assert!(Instant::now() < until);
        assert!(!wake.wait(Some(Instant::now())).unwrap());
    }
}

#[test]
fn dropping_either_owner_or_request_releases_the_sleeping_worker() {
    for take in [false, true] {
        let wake = Wake::new().unwrap();
        let (mut opening, worker) = opening::channel(wake.notifier());
        let until = Instant::now() + LIMIT;
        let task = thread::spawn(move || worker.wait(ACTUAL, until));
        assert!(wake.wait(Some(until)).unwrap());
        if take {
            drop(opening.try_take().unwrap());
        } else {
            drop(opening);
        }
        assert!(task.join().unwrap().is_none());
        assert!(Instant::now() < until);
    }
}

#[test]
fn opening_uses_only_the_remaining_deadline() {
    let (endpoint, _side, _role, _panel) = paired();
    let wake = Wake::new().unwrap();
    let (mut opening, worker) = opening::channel(wake.notifier());
    let until = Instant::now() + Duration::from_millis(150);
    let task = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        worker.wait(ACTUAL, until)
    });
    assert!(wake.wait(Some(until)).unwrap());
    let request = opening.try_take().unwrap();
    assert_eq!(request.until(), until);
    assert!(task.join().unwrap().is_none());
    assert!(Instant::now() >= until);
    assert!(!request.reply(endpoint));
}

#[test]
fn expired_opening_never_reaches_the_owner() {
    let wake = Wake::new().unwrap();
    let (mut opening, worker) = opening::channel(wake.notifier());
    assert!(worker.wait(ACTUAL, Instant::now()).is_none());
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    assert!(matches!(
        opening.try_take(),
        Err(mpsc::TryRecvError::Disconnected)
    ));

    let (mut opening, worker) = opening::channel(wake.notifier());
    let until = Instant::now() + Duration::from_millis(50);
    assert!(worker.wait(ACTUAL, until).is_none());
    assert!(wake.wait(Some(Instant::now())).unwrap());
    assert!(matches!(
        opening.try_take(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}
