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
