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
            socket,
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

#[test]
fn one_charged_handle_first_debit_then_one_marker() {
    let (source, _) = UnixStream::pair().unwrap();
    let (endpoint, mut guard) = pair(LAYOUT.bytes);
    assert!(attempt(&mut guard, endpoint, source.as_fd()));
    assert_eq!(guard.held, LAYOUT.bytes);
    let mut token = [0; 2];
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = RecvAncillaryBuffer::new(&mut storage);
    let msg = recvmsg(
        &guard.observe,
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
    assert_eq!(object(source.as_fd()), object(received.as_fd()));
    assert!(
        rustix::io::fcntl_getfd(&received)
            .unwrap()
            .contains(rustix::io::FdFlags::CLOEXEC)
    );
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
