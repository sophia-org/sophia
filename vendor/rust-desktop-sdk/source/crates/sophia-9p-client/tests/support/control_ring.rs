use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_ring_transport::{Local, Notification, RingStream, packet::Direction};
use std::os::fd::AsFd;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Peer {
    Active,
    FinalReply,
    TruncatedReply,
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
    let final_read = matches!(mode, Peer::FinalReply | Peer::TruncatedReply);
    let mapped = mode == Peer::Active || final_read;
    let accepts = mapped || matches!(mode, Peer::Missing | Peer::Budget);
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
            if final_read {
                stop.recv_timeout(Duration::from_secs(3)).unwrap();
                let mut read = [0; 23];
                ring.read_exact(&mut read).unwrap();
                assert_eq!(read[4], 116);
                let mut response = rread(u16::from_le_bytes([read[5], read[6]]), b"ok");
                if mode == Peer::TruncatedReply {
                    response.pop();
                }
                ring.write_all(&response).unwrap();
                ring.prepare_wait(false, true).unwrap();
            } else {
                let _ = stop.recv_timeout(Duration::from_secs(3));
            }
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
                    assert!(accepts);
                    assert_eq!(client.uses_control_ring(), mapped);
                    break;
                }
            }
            Err(_) => {
                assert!(!accepts);
                assert!(!client.uses_control_ring());
                break;
            }
        }
        std::thread::yield_now();
    }
    if final_read {
        assert!(client.uses_control_ring());
        // No mapped work until we queue the request. The peer waits on
        // the channel, so the check after publishing cannot race the reply.
        assert!(!client.io_interest().unwrap().immediate);
        let tag = client.read(root, 0, 2).unwrap();
        assert!(client.io_interest().unwrap().immediate);
        client.poll().unwrap();
        assert!(!client.io_interest().unwrap().immediate);
        done.send(()).unwrap();
        server.join().unwrap(); // The peer has committed its last slot and closed.
        assert!(client.io_interest().unwrap().immediate);
        if mode == Peer::FinalReply {
            assert_eq!(
                client.wait(tag, deadline()).unwrap(),
                Reply::Read(b"ok".to_vec())
            );
        }
        let end = deadline();
        loop {
            assert!(Instant::now() < end);
            match client.poll() {
                Ok(()) => assert!(client.take_reply().is_none()),
                Err(PipelineError::Io(ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset)) => {
                    break;
                }
                Err(e) => panic!("unexpected disconnect: {e:?}"),
            }
        }
        assert!(client.take_reply().is_none());
        return;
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

#[test]
fn peer_close_delivers_only_complete_mapped_replies() {
    check(Peer::FinalReply);
    check(Peer::TruncatedReply);
}
