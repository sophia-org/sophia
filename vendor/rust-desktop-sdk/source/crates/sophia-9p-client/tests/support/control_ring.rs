use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_ring_transport::{Local, Notification, RingStream, packet::Direction};
use std::os::fd::AsFd;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Peer {
    Active,
    Missing,
    WrongIdentity,
    Budget,
    CloseBeforeBarrier,
    CloseAfterBarrier,
}

fn check(mode: Peer) {
    let (side, other) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let identity = [1, 2, 3, 7, 1];
    let (done, stop) = std::sync::mpsc::channel::<()>();
    let (client, server) = scripted(
        move |s| {
            versioned(s);
            let (_, t, _) = request(s);
            s.write_all(&reply(105, t, &QID_DIR)).unwrap();
            let (kind, pending_read, _) = request(s);
            assert_eq!(kind, 116);
            let (kind, t, walk) = request(s);
            assert_eq!(kind, 110);
            assert_eq!(&walk[12..], b"control-ring-v1");
            if mode == Peer::Missing {
                s.write_all(&rlerror(t, 2)).unwrap();
                s.write_all(&rread(pending_read, b"ok")).unwrap();
                hold(s);
                return;
            }
            let fid = &walk[4..8];
            s.write_all(&rwalk(t, &[QID_FILE])).unwrap();
            let (kind, t, _) = request(s);
            assert_eq!(kind, 12);
            s.write_all(&rlopen(t, QID_FILE, 0)).unwrap();
            let (kind, t, body) = request(s);
            assert_eq!((kind, &body[..4]), (116, fid));
            if mode == Peer::Budget {
                s.write_all(&rlerror(t, 11)).unwrap();
                let (kind, t, body) = request(s);
                assert_eq!((kind, body.as_slice()), (120, fid));
                s.write_all(&reply(121, t, &[])).unwrap();
                s.write_all(&rread(pending_read, b"ok")).unwrap();
                hold(s);
                return;
            }
            s.write_all(&rread(t, b"P")).unwrap();
            let end = deadline();
            let peer = loop {
                match Direction::Offer.receive(other.as_fd(), identity) {
                    Ok(file) => break file,
                    Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < end => {
                        std::thread::yield_now()
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            let (local, file) = Local::create().unwrap();
            let ep = local.connect(&peer).unwrap();
            let mut ready = identity;
            if mode == Peer::WrongIdentity {
                ready[1] += 1;
            }
            Direction::Ready.send(other.as_fd(), ready, &file).unwrap();
            if mode == Peer::WrongIdentity {
                hold(s);
                return;
            }
            let (kind, t, body) = request(s);
            assert_eq!((kind, &body[..4]), (116, fid));
            assert_eq!(&body[4..12], &1u64.to_le_bytes());
            if mode == Peer::CloseBeforeBarrier {
                return;
            }
            s.write_all(&rread(t, b"R")).unwrap();
            if mode == Peer::CloseAfterBarrier {
                return;
            }
            let mut ring =
                RingStream::new(ep, s.try_clone().unwrap(), Notification::WaitingPeer).unwrap();
            let mut clunk = [0; 11];
            let end = deadline();
            let mut at = 0;
            while at < 11 {
                assert!(Instant::now() < end, "confirm not received");
                match ring.read(&mut clunk[at..]) {
                    Ok(n) => at += n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::yield_now(),
                    Err(e) => panic!("{e}"),
                }
            }
            assert_eq!(clunk[4], 120);
            assert_eq!(&clunk[7..], fid);
            ring.write_all(&reply(121, u16::from_le_bytes([clunk[5], clunk[6]]), &[]))
                .unwrap();
            ring.write_all(&rread(pending_read, b"ok")).unwrap();
            let _ = stop.recv_timeout(Duration::from_secs(3));
        },
        PipelineLimits::default(),
    );
    let mut client = client.unwrap();
    let (t, root) = client.attach(b"", b"").unwrap();
    assert_eq!(client.wait(t, deadline()).unwrap(), Reply::Attach(DIR));
    let t = client.read(root, 0, 2).unwrap();
    client
        .discover_control_ring(root, side.as_fd(), identity, Instant::now())
        .unwrap();
    let end = deadline();
    loop {
        assert!(Instant::now() < end, "client did not finish");
        match client.poll() {
            Ok(()) => {
                if let Some((tag, r)) = client.take_reply() {
                    assert_eq!(tag, t);
                    assert_eq!(r, Reply::Read(b"ok".to_vec()));
                    assert!(matches!(mode, Peer::Active | Peer::Missing | Peer::Budget));
                    assert_eq!(client.uses_control_ring(), mode == Peer::Active);
                    break;
                }
            }
            Err(_) => {
                assert!(!matches!(mode, Peer::Active | Peer::Missing | Peer::Budget));
                assert!(!client.uses_control_ring());
                break;
            }
        }
        std::thread::yield_now();
    }
    drop(client);
    drop(done);
    server.join().unwrap();
}
#[test]
fn discovery_and_barrier_preserve_the_waiting_tag() {
    check(Peer::Active);
    check(Peer::Missing);
    check(Peer::Budget);
}
#[test]
fn failed_handoffs_never_report_an_active_ring() {
    for mode in [
        Peer::WrongIdentity,
        Peer::CloseBeforeBarrier,
        Peer::CloseAfterBarrier,
    ] {
        check(mode);
    }
}
