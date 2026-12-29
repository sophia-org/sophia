#![cfg(test)]
use super::*;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, recvmsg};
use std::io::{IoSliceMut, Read};
use std::os::fd::AsFd;
use std::time::Duration;

const LAYOUT: Layout = Layout {
    width: 31,
    height: 32,
    pitch: 128,
    bytes: 4096,
};

struct Guard {
    limit: u64,
    held: u64,
    observe: UnixStream,
    cancel: Option<std::sync::Arc<AtomicBool>>,
}
impl Reservation for Guard {
    fn register_source(&mut self, source: crate::exchange::Source, until: Instant) -> bool {
        assert_eq!(source.bytes, self.held);
        assert!(Instant::now() < until);
        true
    }
    fn bytes(&self) -> u64 {
        12288
    }
    fn retain_source(&mut self, bytes: u64) -> bool {
        assert_eq!(bytes, LAYOUT.bytes);
        if bytes > self.limit || self.held != 0 {
            return false;
        }
        let empty = self.observe.read(&mut [0]);
        assert!(
            matches!(empty, Err(err) if err.kind()==std::io::ErrorKind::WouldBlock),
            "handle left before debit"
        );
        self.held = bytes;
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::Release);
        }
        true
    }
}
fn pair(limit: u64) -> (Endpoint, Guard) {
    let (socket, observe) = UnixStream::pair().unwrap();
    observe.set_nonblocking(true).unwrap();
    (
        Endpoint {
            socket: Socket::Fixture(socket),
            sent: Arc::default(),
            layout: LAYOUT,
        },
        Guard {
            limit,
            held: 0,
            observe,
            cancel: None,
        },
    )
}
fn attempt(guard: &mut Guard, endpoint: Endpoint, source: BorrowedFd<'_>) -> bool {
    Loan {
        source,
        layout: LAYOUT,
        reservation: guard,
    }
    .deliver(
        endpoint,
        &AtomicBool::new(false),
        Instant::now() + Duration::from_secs(2),
    )
}

#[test]
fn over_the_source_reservation_no_handle_leaves() {
    let (source, _) = UnixStream::pair().unwrap();
    let (endpoint, mut guard) = pair(LAYOUT.bytes - 1);
    assert!(!attempt(&mut guard, endpoint, source.as_fd()));
    assert_eq!(guard.held, 0);
    assert_eq!(
        guard.observe.read(&mut [0]).unwrap(),
        0,
        "source sent despite debit refusal"
    );
}

fn check_received(socket: BorrowedFd<'_>, source: BorrowedFd<'_>) {
    let mut token = [0; 2];
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = RecvAncillaryBuffer::new(&mut storage);
    let msg = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut token)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )
    .unwrap();
    assert!(
        !msg.flags
            .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
    );
    assert_eq!((msg.bytes, token), (1, [b'S', 0]));
    let mut messages = control.drain();
    let Some(RecvAncillaryMessage::ScmRights(mut rights)) = messages.next() else {
        panic!("missing sheet")
    };
    let received = rights.next().unwrap();
    assert!(rights.next().is_none() && messages.next().is_none());
    let object = |fd: BorrowedFd<'_>| {
        let stat = rustix::fs::fstat(fd).unwrap();
        (stat.st_dev, stat.st_ino)
    };
    assert_eq!(object(source), object(received.as_fd()));
    assert!(
        rustix::io::fcntl_getfd(&received)
            .unwrap()
            .contains(rustix::io::FdFlags::CLOEXEC)
    );
}

#[test]
fn one_charged_handle_first_debit_then_one_marker() {
    let (source, other) = UnixStream::pair().unwrap();
    let (endpoint, mut guard) = pair(LAYOUT.bytes);
    let delivery = endpoint.delivery();
    let actual = rustix::fs::fstat(&source).unwrap();
    let different = rustix::fs::fstat(&other).unwrap();
    assert!(!delivery.matches(actual.st_dev, actual.st_ino));
    assert!(attempt(&mut guard, endpoint, source.as_fd()));
    assert_eq!(guard.held, LAYOUT.bytes);
    check_received(guard.observe.as_fd(), source.as_fd());
    assert!(
        delivery.matches(actual.st_dev, actual.st_ino),
        "missing identity for delivered object"
    );
    assert!(!delivery.matches(actual.st_dev ^ 1, actual.st_ino));
    assert!(!delivery.matches(different.st_dev, different.st_ino));
    assert_eq!(guard.observe.read(&mut [0]).unwrap(), 0);
}

#[test]
fn wrong_extent_stop_and_deadline_close_before_the_debit() {
    for variant in ["extent", "stop", "deadline"] {
        let (source, _) = UnixStream::pair().unwrap();
        let (mut endpoint, mut guard) = pair(LAYOUT.bytes);
        if variant == "extent" {
            endpoint.layout.bytes -= 1;
        }
        let stop = AtomicBool::new(variant == "stop");
        let until = if variant == "deadline" {
            Instant::now()
        } else {
            Instant::now() + Duration::from_secs(2)
        };
        let loan = Loan {
            source: source.as_fd(),
            layout: LAYOUT,
            reservation: &mut guard,
        };
        assert!(!loan.deliver(endpoint, &stop, until));
        assert_eq!(guard.held, 0);
        assert_eq!(guard.observe.read(&mut [0]).unwrap(), 0);
    }
}

#[test]
fn disconnected_send_still_costs_the_source() {
    let (source, _) = UnixStream::pair().unwrap();
    let (endpoint, mut guard) = pair(LAYOUT.bytes);
    guard.observe.shutdown(std::net::Shutdown::Read).unwrap();
    // Use an independent empty stream for the pre-send observation.
    let (_open, other) = UnixStream::pair().unwrap();
    other.set_nonblocking(true).unwrap();
    guard.observe = other;
    assert!(!attempt(&mut guard, endpoint, source.as_fd()));
    assert_eq!(guard.held, LAYOUT.bytes);
    let (second, mut other) = pair(LAYOUT.bytes);
    assert!(!attempt(&mut guard, second, source.as_fd()));
    assert_eq!(other.observe.read(&mut [0]).unwrap(), 0);
}

#[test]
fn stop_during_charge_suppresses_send_without_refunding() {
    let (source, _) = UnixStream::pair().unwrap();
    let (endpoint, mut guard) = pair(LAYOUT.bytes);
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    guard.cancel = Some(stop.clone());
    let loan = Loan {
        source: source.as_fd(),
        layout: LAYOUT,
        reservation: &mut guard,
    };
    assert!(!loan.deliver(endpoint, &stop, Instant::now() + Duration::from_secs(2)));
    assert_eq!(guard.held, LAYOUT.bytes);
    assert_eq!(guard.observe.read(&mut [0]).unwrap(), 0);
}

#[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
#[test]
fn paired_socket_rechecked_after_debit_only_one_handle_leaves() {
    use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    use sophia_linux_peer::{byte_stream, panel_sheet::Listener};
    use std::sync::Arc;
    struct Debit {
        revoke: Option<Arc<AtomicBool>>,
        held: u64,
        interrupt: Option<std::os::fd::OwnedFd>,
    }
    impl Reservation for Debit {
        fn register_source(&mut self, source: crate::exchange::Source, _: Instant) -> bool {
            self.held == source.bytes && self.held != 0
        }
        fn bytes(&self) -> u64 {
            LAYOUT.bytes
        }
        fn retain_source(&mut self, bytes: u64) -> bool {
            assert_eq!(self.held, 0);
            self.held = bytes;
            if let Some(active) = self.revoke.take() {
                active.store(false, Ordering::Release);
            }
            if let Some(socket) = self.interrupt.take() {
                net::send(socket, b"x", SendFlags::NOSIGNAL).unwrap();
            }
            true
        }
    }

    for (interrupt, revoke, early) in [
        (false, true, false),
        (true, false, false),
        (false, false, true),
        (false, false, false),
    ] {
        let active = Arc::new(AtomicBool::new(true));
        let (role, _panel) = UnixStream::pair().unwrap();
        byte_stream::restrict(role.as_fd()).unwrap();
        let path = std::env::temp_dir().join(format!("egl-sheet-{}", std::process::id()));
        let listener = Listener::bind(&path).unwrap();
        let socket = net::socket_with(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        net::connect(&socket, &SocketAddrUnix::new(&path).unwrap()).unwrap();
        let pin = sophia_linux_peer::socket_peer_pidfd(role.as_fd()).unwrap();
        let check = active.clone();
        let supervisor = Supervision::new(pin, move || check.load(Ordering::Acquire));
        let paired = listener.join(role.as_fd()).unwrap();
        let endpoint = Endpoint::supervised(supervisor.bind(paired).unwrap(), LAYOUT);
        let delivery = endpoint.delivery();
        if early {
            active.store(false, Ordering::Release);
        }
        let mut debit = Debit {
            held: 0,
            revoke: revoke.then(|| active.clone()),
            interrupt: interrupt.then(|| socket.try_clone().unwrap()),
        };
        let source = std::fs::File::open("/dev/null").unwrap();
        let loan = Loan {
            source: source.as_fd(),
            layout: LAYOUT,
            reservation: &mut debit,
        };
        assert_eq!(
            loan.deliver(
                endpoint,
                &AtomicBool::new(false),
                Instant::now() + Duration::from_secs(2)
            ),
            !interrupt && !revoke && !early,
            "launch or socket withdrawn at debit must prevent delivery"
        );
        let actual = rustix::fs::fstat(&source).unwrap();
        assert_eq!(
            delivery.matches(actual.st_dev, actual.st_ino),
            !interrupt && !revoke && !early,
            "a debit is not a delivery"
        );
        assert_eq!(debit.held, if early { 0 } else { LAYOUT.bytes });
        if !interrupt && !revoke && !early {
            check_received(socket.as_fd(), source.as_fd());
            active.store(false, Ordering::Release);
            assert!(
                !delivery.matches(actual.st_dev, actual.st_ino),
                "revoked delivery still matches"
            );
            continue;
        }
        let mut token = [0; 2];
        let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
        let mut control = RecvAncillaryBuffer::new(&mut storage);
        let msg = recvmsg(
            &socket,
            &mut [IoSliceMut::new(&mut token)],
            &mut control,
            RecvFlags::CMSG_CLOEXEC | RecvFlags::DONTWAIT,
        );
        assert!(
            matches!(msg, Ok(ref m) if m.bytes == 0)
                || matches!(msg, Err(rustix::io::Errno::CONNRESET))
        );
        assert!(control.drain().next().is_none());
    }
}

/// The separate receiver supplies the client's own receive code. A/K
/// synchronize the two sides on a mock role, never on the lending socket.
#[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
#[test]
#[ignore = "requires the disposable panel sheet receiver"]
fn two_process_sheet_marker_delivered_once() {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    use sophia_linux_peer::{byte_stream, panel_sheet::Listener};
    use std::io::{Seek, Write};
    use std::os::unix::net::UnixListener;
    use std::process::Command;
    let command = std::env::var_os("SOPHIA_PANEL_SHEET_PEER").unwrap();
    let directory = std::env::temp_dir().join(format!("paired-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let role = directory.join("role.9p");
    let control = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
    .unwrap();
    byte_stream::restrict(control.as_fd()).unwrap();
    net::bind(&control, &SocketAddrUnix::new(&role).unwrap()).unwrap();
    net::listen(&control, 1).unwrap();
    let listener = UnixListener::from(control);
    let pending = Listener::bind(&directory.join("t533.sheet")).unwrap();
    let mut file = std::fs::File::create_new(directory.join("marker")).unwrap();
    std::fs::remove_file(directory.join("marker")).unwrap();
    file.write_all(b"sheet61").unwrap();
    file.rewind().unwrap();
    let mut child = Command::new(command).arg(&role).spawn().unwrap();
    let timeout = Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    assert_eq!(
        poll(&mut [PollFd::new(&listener, PollFlags::IN)], Some(&timeout)).unwrap(),
        1
    );
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut signal = [0u8];
    stream.read_exact(&mut signal).unwrap();
    assert_eq!(&signal, b"A");
    let pin = sophia_linux_peer::child_exit_handle(child.id()).unwrap();
    let supervisor = Supervision::new(pin, || true);
    let paired = pending.join(stream.as_fd()).unwrap();
    let endpoint = Endpoint::supervised(supervisor.bind(paired).unwrap(), LAYOUT);
    let (_unused, mut guard) = pair(LAYOUT.bytes);
    assert!(attempt(&mut guard, endpoint, file.as_fd()));
    assert_eq!(guard.held, LAYOUT.bytes);
    stream.read_exact(&mut signal).unwrap();
    assert_eq!(&signal, b"K");
    assert!(child.wait().unwrap().success());
    std::fs::remove_file(role).unwrap();
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn the_process_debit_alone_cannot_lend_a_sheet() {
    struct Unregistered(u64);
    impl Reservation for Unregistered {
        fn bytes(&self) -> u64 {
            3 * LAYOUT.bytes
        }
        fn retain_source(&mut self, bytes: u64) -> bool {
            self.0 = bytes;
            true
        }
    }
    let file = std::fs::File::open("/dev/null").unwrap();
    let (endpoint, mut monitor) = pair(LAYOUT.bytes);
    let delivery = endpoint.delivery();
    let mut debit = Unregistered(0);
    let loan = Loan {
        source: file.as_fd(),
        layout: LAYOUT,
        reservation: &mut debit,
    };
    assert!(
        !loan.deliver(
            endpoint,
            &AtomicBool::new(false),
            Instant::now() + Duration::from_secs(2)
        ),
        "a process-only charge cannot outlive Session"
    );
    assert_eq!(debit.0, LAYOUT.bytes);
    let id = rustix::fs::fstat(&file).unwrap();
    assert!(!delivery.matches(id.st_dev, id.st_ino));
    assert_eq!(monitor.observe.read(&mut [0]).unwrap(), 0);
}

#[test]
fn registration_between_charge_and_last_check_may_refuse_or_lose_the_attempt() {
    use crate::exchange::Source;
    use std::sync::Arc;
    struct Registration {
        stop: Arc<AtomicBool>,
        refuse: bool,
        expected: Source,
        held: u64,
        seen: usize,
    }
    impl Reservation for Registration {
        fn bytes(&self) -> u64 {
            3 * LAYOUT.bytes
        }
        fn retain_source(&mut self, bytes: u64) -> bool {
            assert_eq!(self.held, 0);
            self.held = bytes;
            true
        }
        fn register_source(&mut self, source: Source, until: Instant) -> bool {
            assert_eq!(source, self.expected);
            assert_eq!(source.bytes, self.held);
            assert!(Instant::now() < until);
            self.seen += 1;
            if !self.refuse {
                self.stop.store(true, Ordering::Release);
            }
            !self.refuse
        }
    }
    let file = std::fs::File::open("/dev/null").unwrap();
    let meta = rustix::fs::fstat(&file).unwrap();
    let expected = Source {
        dev: meta.st_dev,
        ino: meta.st_ino,
        bytes: LAYOUT.bytes,
    };
    for refuse in [true, false] {
        let (endpoint, mut monitor) = pair(LAYOUT.bytes);
        let delivery = endpoint.delivery();
        let stop = Arc::new(AtomicBool::new(false));
        let mut guard = Registration {
            stop: stop.clone(),
            refuse,
            expected,
            held: 0,
            seen: 0,
        };
        let loan = Loan {
            source: file.as_fd(),
            layout: LAYOUT,
            reservation: &mut guard,
        };
        assert!(!loan.deliver(endpoint, &stop, Instant::now() + Duration::from_secs(2)));
        assert_eq!((guard.seen, guard.held), (1, LAYOUT.bytes));
        assert!(!delivery.matches(expected.dev, expected.ino));
        assert_eq!(monitor.observe.read(&mut [0]).unwrap(), 0);
    }
}
