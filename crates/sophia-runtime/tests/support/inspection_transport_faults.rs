//! Test-only peer interposition. Keep the legitimate server alive but do
//! not drive it while the fixture owns the response to an actual Offer.
use super::super::wire;
use super::*;
use rustix::event::{PollFd, PollFlags, poll};
use sophia_ring_transport::RingStream;
use std::io::{Read, Write};

pub(super) const CASES: &[&str] = &[
    "grant",
    "generation",
    "challenge",
    "direction",
    "alias",
    "unsealed",
    "distance",
    "extent",
    "short",
    "side-close",
    "timeout",
    "confirm-loss",
    "bad-frame",
    "wrong-tag",
    "partial",
];

#[derive(Default)]
pub(super) struct Probe {
    pub(super) pressure: bool,
    pub(super) reads: usize,
    pub(super) intercept: bool,
    pub(super) binding: Option<Binding>,
}

fn readable(fd: std::os::fd::BorrowedFd<'_>) {
    let timeout = Duration::from_secs(1).try_into().unwrap();
    assert_eq!(
        poll(
            &mut [PollFd::from_borrowed_fd(fd, PollFlags::IN)],
            Some(&timeout)
        )
        .unwrap(),
        1
    );
}

pub(super) fn intercept(
    mode: &str,
    side: &OwnedFd,
    binding: Binding,
    mut socket: UnixStream,
    child: &mut Fixture,
) {
    readable(side.as_fd());
    let (local, own) = Local::create().unwrap();
    let remote = binding.receive(side.as_fd(), Packet::Offer, &own).unwrap();
    let start = Instant::now();
    let mut ring = None;
    match mode {
        "grant" | "generation" | "challenge" => {
            let mut bytes = *binding.prepare();
            let i = match mode {
                "grant" => 16,
                "generation" => 8,
                _ => 71,
            };
            bytes[i] ^= 128;
            Binding::parse(&bytes)
                .unwrap()
                .send(side.as_fd(), Packet::Ready, &own)
                .unwrap();
        }
        "direction" => binding.send(side.as_fd(), Packet::Offer, &own).unwrap(),
        "alias" => binding.send(side.as_fd(), Packet::Ready, &remote).unwrap(),
        "unsealed" | "distance" | "extent" => {
            use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
            let mut file = std::fs::File::from(
                memfd_create(
                    "invalid-ready",
                    MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
                )
                .unwrap(),
            );
            let len = sophia_ring_transport::MAPPING_BYTES as u64;
            file.set_len(len - u64::from(mode == "extent")).unwrap();
            if mode == "distance" {
                // Seventeen queued fragments in a sixteen-slot mapping.
                file.write_all(&17_u64.to_ne_bytes()).unwrap();
            }
            if mode != "unsealed" {
                fcntl_add_seals(
                    &file,
                    SealFlags::SEAL | SealFlags::GROW | SealFlags::SHRINK | SealFlags::FUTURE_WRITE,
                )
                .unwrap();
            }
            binding.send(side.as_fd(), Packet::Ready, &file).unwrap();
        }
        "short" => {
            assert_eq!(
                rustix::net::send(side, b"T1RD", rustix::net::SendFlags::empty()).unwrap(),
                4
            );
        }
        "side-close" => rustix::net::shutdown(side, rustix::net::Shutdown::Both).unwrap(),
        "timeout" | "cancel" => {}
        "confirm-loss" | "bad-frame" | "wrong-tag" | "partial" => {
            let endpoint = local.connect(&remote).unwrap();
            binding.send(side.as_fd(), Packet::Ready, &own).unwrap();
            socket.set_nonblocking(false).unwrap();
            let timeout = Some(Duration::from_secs(1));
            socket.set_read_timeout(timeout).unwrap();
            socket.set_write_timeout(timeout).unwrap();
            let req = wire::receive(&mut socket).unwrap();
            let tag = u16::from_le_bytes(req[5..7].try_into().unwrap());
            let fid = u32::from_le_bytes(req[7..11].try_into().unwrap());
            assert_eq!(req, wire::read(tag, fid, 1, 1));
            socket
                .write_all(&wire::frame(117, tag, &[1, 0, 0, 0, b'R']))
                .unwrap();
            let mut mapped = RingStream::local(endpoint, socket.try_clone().unwrap()).unwrap();
            readable(mapped.poll_source(true, false));
            mapped.begin_service();
            let mut clunk = [0; 11];
            mapped.read_exact(&mut clunk).unwrap();
            let tag = u16::from_le_bytes(clunk[5..7].try_into().unwrap());
            assert_eq!(clunk.to_vec(), wire::clunk(tag, fid));
            match mode {
                "bad-frame" => {
                    let mut reply = wire::frame(121, tag, &[]);
                    reply[..4].copy_from_slice(&65537_u32.to_le_bytes());
                    mapped.write_all(&reply).unwrap();
                }
                "wrong-tag" => mapped.write_all(&wire::frame(121, tag ^ 1, &[])).unwrap(),
                _ => {
                    if mode == "partial" {
                        mapped.write_all(&wire::frame(121, tag, &[])[..3]).unwrap();
                    }
                    socket.shutdown(std::net::Shutdown::Write).unwrap();
                }
            }
            ring = Some(mapped);
        }
        _ => unreachable!(),
    }
    // A silent peer must time out. A bad response must fail well before
    // timeout, while the harness still owns all its transport descriptors.
    let silent = mode == "timeout";
    child.wait(start + Duration::from_millis(if silent { 3000 } else { 1500 }));
    if silent {
        assert!(start.elapsed() >= Duration::from_millis(1500));
    }
    let mut rest = Vec::new();
    socket.read_to_end(&mut rest).unwrap();
    if let Some(mut ring) = ring {
        assert!(rest.iter().all(|b| *b == b'w'));
        ring.begin_service();
        assert_eq!(
            ring.read(&mut [0; 1]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    } else {
        assert!(rest.is_empty(), "unexpected retry after Offer");
    }
}

pub(super) struct Blocked {
    gate: UnixStream,
    peer: Option<UnixStream>,
    bell: UnixStream,
}
impl Blocked {
    pub(super) fn new(stream: &UnixStream) -> Self {
        let (gate, peer) = UnixStream::pair().unwrap();
        gate.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(stream, 4096).unwrap();
        Self {
            gate,
            peer: Some(peer),
            bell: stream.try_clone().unwrap(),
        }
    }
    pub(super) fn child_fd(&mut self) -> Stdio {
        Stdio::from(OwnedFd::from(self.peer.take().unwrap()))
    }
    pub(super) fn wait_for_flush(&mut self) {
        let mut sent = [0];
        self.gate.read_exact(&mut sent).unwrap();
        assert_eq!(sent, *b"F");
    }
    pub(super) fn checkpoint(&mut self, child: &Fixture, expected: u8) -> (usize, usize) {
        let mut marker = [0];
        self.gate.read_exact(&mut marker).unwrap();
        assert_eq!(marker[0], expected);
        let counts = resources(child.0.id());
        self.gate.write_all(b"G").unwrap();
        counts
    }
    pub(super) fn check_retirement(
        mut self,
        child: &Fixture,
        baseline: (usize, usize),
        mappings: usize,
    ) {
        assert_eq!(self.checkpoint(child, b'A').1, mappings);
        assert_eq!(self.checkpoint(child, b'D'), baseline);
    }
    pub(super) fn fill(
        mut self,
        server: &mut Server<Trial>,
        id: sophia_9p::ConnectionId,
        var: &str,
        pool: &Pool,
    ) -> Self {
        let mut paused = [0];
        self.gate.read_exact(&mut paused).unwrap();
        assert_eq!(paused, *b"P");
        let ready = |server: &Server<Trial>| {
            poll(&mut server.poll_fds(), Some(&Default::default())).unwrap()
        };
        for _ in 0..16 {
            if ready(server) == 0 {
                break;
            }
            server.turn(Some(Duration::ZERO)).unwrap();
            local_transport::progress(server, id).unwrap();
        }
        assert_eq!(ready(server), 0);
        assert!(!server.barrier_output_drained(id).unwrap());
        let mut sent = 0;
        loop {
            match self.bell.write(&[b'w'; 1024]) {
                Ok(n) if n > 0 => {
                    sent += n;
                    assert!(sent < 65536);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                result => panic!("unexpected bell write {result:?}"),
            }
        }
        assert!(sent > 0);
        assert_eq!(pool.reservations(), 1);
        exercise(var, "ring", pool);
        assert_eq!(ready(server), 0);
        assert!(!server.barrier_output_drained(id).unwrap());
        self
    }
    pub(super) fn resume(mut self) {
        self.gate.write_all(b"G").unwrap();
    }
}
