//! Private, bounded test agent rendezvous. Descriptors never cross 9P.
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
const WAIT: Duration = Duration::from_secs(10);

pub(super) fn bounded(stream: UnixStream) -> UnixStream {
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_write_timeout(Some(WAIT)).unwrap();
    stream
}

pub(super) fn read<const N: usize>(wire: &mut UnixStream) -> [u8; N] {
    let mut bytes = [0; N];
    wire.read_exact(&mut bytes).unwrap();
    bytes
}

pub(super) fn receive_stream(wire: &UnixStream, expected: u8) -> UnixStream {
    let deadline = Instant::now() + WAIT;
    let mut tag = [0];
    let mut reply = loop {
        match sophia_linux_peer::receive_rights(wire.as_fd(), &mut tag) {
            Ok(r) => break r,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("fixture handoff: {e}"),
        }
    };
    assert_eq!((tag, reply.bytes, reply.count), ([expected], 1, 1));
    UnixStream::from(reply.descriptors[0].take().unwrap())
}
