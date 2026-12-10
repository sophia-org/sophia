#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
use sophia_ring_transport::{Local, Notification, RingStream};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;

#[test]
fn short_io_and_backpressure_preserve_the_stream_in_both_modes() {
    for mode in [Notification::EveryBatch, Notification::WaitingPeer] {
        let (x, xf) = Local::create().unwrap();
        let (y, yf) = Local::create().unwrap();
        let (a, b) = UnixStream::pair().unwrap();
        let mut tx = RingStream::new(x.connect(&yf).unwrap(), a, mode).unwrap();
        let mut rx = RingStream::new(y.connect(&xf).unwrap(), b, mode).unwrap();
        let data: Vec<_> = (0..90001).map(|i| (i % 251) as u8).collect();
        assert!(!rx.prepare_wait(true, false).unwrap());
        let first = tx.write(&data).unwrap();
        assert_eq!(first, 16 * 4096);
        assert_eq!(
            tx.write(&data[first..]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert!(!tx.prepare_wait(false, true).unwrap());
        assert!(rx.prepare_wait(true, false).unwrap());
        rx.begin_service();
        let mut output = vec![0; data.len()];
        rx.read_exact(&mut output[..4]).unwrap();
        // Reuse the first slot while its unread suffix is still private.
        assert_eq!(tx.write(&data[first..]).unwrap(), 4096);
        assert!(rx.prepare_wait(true, false).unwrap());
        rx.read_exact(&mut output[4..first]).unwrap();
        assert!(tx.prepare_wait(false, true).unwrap());
        tx.begin_service();
        tx.write_all(&data[first + 4096..]).unwrap();
        rx.read_exact(&mut output[first..]).unwrap();
        assert_eq!(output, data);
        drop(tx);
        // Drain the final commit hint before observing the socket hangup.
        let _ = rx.consume_notification();
        assert!(matches!(
            rx.consume_notification().unwrap_err().kind(),
            ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset
        ));
    }
}

fn after_unrelated_wake(mode: Notification, final_bytes: bool, arm_credit: bool) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let (x, xf) = Local::create().unwrap();
    let (y, yf) = Local::create().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let mut tx = RingStream::new(x.connect(&yf).unwrap(), a, mode).unwrap();
    let mut rx = RingStream::new(y.connect(&xf).unwrap(), b, mode).unwrap();
    let (mut worker, completion) = UnixStream::pair().unwrap();
    worker.write_all(b"w").unwrap();
    let mut fds = [
        PollFd::from_borrowed_fd(rx.poll_source(true, false), PollFlags::IN),
        PollFd::new(&completion, PollFlags::IN),
    ];
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 1);
    assert!(fds[0].revents().is_empty());
    assert_eq!(fds[1].revents(), PollFlags::IN);

    // The peer acts after poll returned and before the owner services the wake.
    if final_bytes {
        tx.write_all(b"last").unwrap();
    }
    if arm_credit {
        // Fill the remaining slots, then arm for space before the peer closes.
        let tail = vec![42u8; 15 * 4096];
        tx.write_all(&tail).unwrap();
        assert!(!tx.prepare_wait(false, true).unwrap());
    }
    drop(tx);
    if final_bytes {
        let mut out = [0; 4];
        let count = rx.read(&mut out);
        assert_eq!(&out, b"last", "the final committed slot was copied");
        assert_eq!(count.unwrap(), 4, "the copy must reach the caller");
        if arm_credit {
            let mut rest = vec![0; 15 * 4096];
            rx.read_exact(&mut rest).unwrap();
            assert!(rest.iter().all(|v| *v == 42));
        }
        assert_eq!(&out, b"last");
        assert!(rx.consume_hints(256).unwrap() >= 1);
    }
    assert_eq!(
        rx.consume_hints(256).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[test]
fn unrelated_wake_then_close() {
    after_unrelated_wake(Notification::WaitingPeer, false, false);
}

#[test]
fn unrelated_wake_then_final_bytes_and_close() {
    after_unrelated_wake(Notification::WaitingPeer, true, false);
}

#[test]
fn final_bytes_precede_failed_credit_notification() {
    after_unrelated_wake(Notification::WaitingPeer, true, true);
}

#[test]
fn final_bytes_precede_failed_unconditional_notification() {
    after_unrelated_wake(Notification::EveryBatch, true, false);
}

#[test]
fn credit_failure_without_a_peer_hangup_is_reported() {
    let (x, xf) = Local::create().unwrap();
    let (y, yf) = Local::create().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let mut tx = RingStream::new(
        x.connect(&yf).unwrap(),
        a.try_clone().unwrap(),
        Notification::EveryBatch,
    )
    .unwrap();
    let mut rx = RingStream::new(y.connect(&xf).unwrap(), b, Notification::EveryBatch).unwrap();
    tx.write_all(b"x").unwrap();
    a.shutdown(std::net::Shutdown::Read).unwrap();
    assert_eq!(rx.read(&mut [0]).unwrap_err().kind(), ErrorKind::BrokenPipe);
}

#[test]
fn peer_close_with_an_unread_hint_still_drains_its_last_slot() {
    let (x, xf) = Local::create().unwrap();
    let (y, yf) = Local::create().unwrap();
    let (a, mut b) = UnixStream::pair().unwrap();
    b.write_all(b"w").unwrap(); // The unread hint makes the peer close report ECONNRESET.
    let mut tx = RingStream::new(x.connect(&yf).unwrap(), a, Notification::WaitingPeer).unwrap();
    let mut rx = RingStream::new(y.connect(&xf).unwrap(), b, Notification::WaitingPeer).unwrap();
    tx.write_all(b"x").unwrap();
    tx.prepare_wait(false, true).unwrap();
    drop(tx);
    rx.consume_notification().unwrap();
    let mut byte = [0];
    rx.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"x");
    assert_eq!(
        rx.consume_notification().unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}
