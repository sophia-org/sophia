#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "support/reply.rs"]
mod reply;
use reply::exchange;
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_portal_client::handoff::{Error, Handoff, Offer, Operation, Status};
use sophia_ring_transport::packet;
use std::fs::File;
use std::io::{Read, Write};
use std::os::{
    fd::{AsFd, OwnedFd},
    unix::{fs::FileExt, net::UnixStream},
};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(4);

fn stamp(magic: &[u8; 4], op: Operation, n: u16) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend((op as u16).to_le_bytes());
    bytes.extend(n.to_le_bytes());
    for id in [18u64, 17, 7] {
        bytes.extend(id.to_le_bytes());
    }
    bytes
}

fn offered(op: Operation) -> Vec<u8> {
    let mut bytes = stamp(b"SHO1", op, if op.file() { 2 } else { 1 });
    if op.file() {
        bytes.extend(b"\x18application/octet-stream\x0atext/plain");
    } else {
        bytes.extend(b"\x0dtext/uri-list");
    }
    bytes
}

fn record(magic: &[u8; 4], op: Operation, n: u16, len: u64) -> [u8; 40] {
    let mut bytes = stamp(magic, op, n);
    bytes.extend(len.to_le_bytes());
    bytes.try_into().unwrap()
}

fn send(s: &mut UnixStream, bytes: &[u8]) {
    exchange(s, 116, 117, |b| {
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[12..], &4128u32.to_le_bytes());
        let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
        out.extend(bytes);
        out
    })
}

fn answer(s: &mut UnixStream, op: Operation, n: u16, size: u64, reply: u32) {
    exchange(s, 118, 119, |b| {
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[12..16], &40u32.to_le_bytes());
        assert_eq!(&b[16..], &record(b"SHS1", op, n, size));
        reply.to_le_bytes().to_vec()
    })
}

fn file(size: usize, sealed: bool) -> File {
    let mut f = File::from(
        memfd_create("handoff", MemfdFlags::ALLOW_SEALING | MemfdFlags::CLOEXEC).unwrap(),
    );
    f.write_all(&vec![0x6a; size]).unwrap();
    let mut seals = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
    if sealed {
        seals |= SealFlags::WRITE;
    }
    fcntl_add_seals(&f, seals).unwrap();
    f
}

fn progress(c: &mut Handoff) -> Result<Status, Error> {
    let end = Instant::now() + LIMIT;
    loop {
        assert!(Instant::now() < end);
        match c.poll(Instant::now())? {
            Status::Waiting => std::thread::yield_now(),
            st => return Ok(st),
        }
    }
}

fn next(c: &mut Handoff) -> Result<Status, Error> {
    c.request(Instant::now())?;
    assert!(c.request(Instant::now()).is_err());
    progress(c)
}

fn script(
    op: Operation,
    server: impl FnOnce(&mut UnixStream, &OwnedFd) + Send + 'static,
    client: impl FnOnce(&mut Handoff),
) {
    let (mut s, stream) = UnixStream::pair().unwrap();
    let (side, peer) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    s.set_read_timeout(Some(LIMIT)).unwrap();
    s.set_write_timeout(Some(LIMIT)).unwrap();
    let host = std::thread::spawn(move || {
        exchange(&mut s, 100, 101, |b| b.to_vec());
        exchange(&mut s, 104, 105, |_| {
            let mut q = vec![0; 13];
            q[0] = 0x80;
            q
        });
        exchange(&mut s, 110, 111, |b| {
            assert_eq!(&b[12..], b"handoff-v1");
            let mut q = vec![0; 15];
            q[0] = 1;
            q[7] = 9;
            q
        });
        exchange(&mut s, 12, 13, |b| {
            assert_eq!(&b[4..], &2u32.to_le_bytes());
            let mut q = vec![0; 17];
            q[5] = 9;
            q[13..].copy_from_slice(&4128u32.to_le_bytes());
            q
        });
        exchange(&mut s, 116, 7, |_| 11u32.to_le_bytes().to_vec());
        send(&mut s, &offered(op));
        server(&mut s, &peer);
        assert_eq!(s.read(&mut [0; 1]).unwrap(), 0, "unexpected retry");
    });
    let mut wire = Pipeline::over(
        stream,
        PipelineLimits {
            msize: 8192,
            ..Default::default()
        },
        LIMIT,
    )
    .unwrap();
    let (tag, root) = wire.attach(b"", b"").unwrap();
    assert!(matches!(
        wire.wait(tag, Instant::now() + LIMIT).unwrap(),
        Reply::Attach(_)
    ));
    let mut c = Handoff::start(
        wire,
        root,
        18,
        op,
        op.file().then_some(side),
        Instant::now(),
        Instant::now() + LIMIT,
    )
    .unwrap();
    assert!(matches!(progress(&mut c), Ok(Status::Idle)));
    assert!(matches!(next(&mut c), Ok(Status::Idle)));
    assert!(matches!(next(&mut c), Ok(Status::Offered)));
    let mut id = c.offer().unwrap().identity();
    assert_eq!(id.operation, op);
    assert_eq!(id.transfer, 17);
    id.grant += 1;
    assert!(c.choose(id, 0, None, Instant::now()).is_err());
    assert!(
        c.choose(c.offer().unwrap().identity(), 3, None, Instant::now())
            .is_err()
    );
    client(&mut c);
    assert!(matches!(progress(&mut c), Err(Error::Closed)));
    drop(c);
    host.join().unwrap();
}

fn choose(c: &mut Handoff, n: u16, f: Option<&File>) {
    let id = c.offer().unwrap().identity();
    c.choose(id, n, f, Instant::now()).unwrap();
    assert!(c.choose(id, n, f, Instant::now()).is_err());
}

#[test]
fn admission_needs_the_expected_channel_and_one_original_deadline() {
    for case in 0..6 {
        let (mut s, stream) = UnixStream::pair().unwrap();
        let host = std::thread::spawn(move || {
            s.set_read_timeout(Some(LIMIT)).unwrap();
            exchange(&mut s, 100, 101, |b| b.to_vec());
            exchange(&mut s, 104, 105, |_| {
                let mut q = vec![0; 13];
                q[0] = 0x80;
                q
            });
            assert_eq!(
                s.read(&mut [0; 1]).unwrap(),
                0,
                "sent a walk on invalid admission"
            );
        });
        let mut w = Pipeline::over(
            stream,
            PipelineLimits {
                msize: 8192,
                ..Default::default()
            },
            LIMIT,
        )
        .unwrap();
        let (t, root) = w.attach(b"", b"").unwrap();
        assert!(matches!(
            w.wait(t, Instant::now() + LIMIT).unwrap(),
            Reply::Attach(_)
        ));
        let (stream, _peer) = UnixStream::pair().unwrap();
        let now = Instant::now();
        let (op, grant, side, deadline) = match case {
            0 => (Operation::Open, 18, None, now + LIMIT),
            1 => (Operation::Save, 18, Some(stream.into()), now + LIMIT),
            2 => (Operation::Http, 18, Some(stream.into()), now + LIMIT),
            3 => (Operation::Https, 0, None, now + LIMIT),
            4 => (Operation::Tel, 18, None, now),
            _ => (Operation::Mailto, 18, None, now + Duration::from_secs(11)),
        };
        assert!(Handoff::start(w, root, grant, op, side, now, deadline).is_err());
        host.join().unwrap();
    }
}

#[test]
fn codecs_check_the_whole_offer_and_every_receipt() {
    let op = Operation::Open;
    let bytes = offered(op);
    let offer = Offer::decode(&bytes, op, 18).unwrap();
    assert_eq!(offer.encode(), bytes);
    assert_eq!(offer.types()[1], "text/plain");
    for i in [0, 4, 6, 8, 16, 24, 32, 33] {
        let mut b = bytes.clone();
        b[i] = 0;
        assert!(Offer::decode(&b, op, 18).is_err());
    }
    for i in 0..bytes.len() {
        assert!(Offer::decode(&bytes[..i], op, 18).is_err());
    }
    let mut b = bytes;
    b.push(0);
    assert!(Offer::decode(&b, op, 18).is_err());
    for t in [
        "a",
        "/b",
        "a/",
        "a/b;c",
        "*/b",
        "a/b/c",
        "text/plain",
        "a/b\n",
    ] {
        assert!(Offer::new(offer.identity(), vec!["text/plain".into(), t.into()]).is_err());
    }
    let many: Vec<_> = (0..17).map(|i| format!("application/{i}")).collect();
    assert!(Offer::new(offer.identity(), many.clone()).is_err());
    assert!(Offer::new(offer.identity(), many[..16].to_vec()).is_ok());
    let sel = offer.select(2, 0).unwrap();
    for i in [0, 4, 6, 8, 16, 24, 32] {
        let mut b = sel.encode();
        b[i] ^= 4;
        assert!(offer.decode_selection(&b).is_err());
        let mut b = record(b"SHR1", op, 2, 65536);
        b[i] ^= 4;
        assert!(sel.decode_receipt(&b).is_err());
    }
    assert!(sel.decode_receipt(&record(b"SHR1", op, 2, 65536)).is_ok());
    assert!(sel.descriptor(65537).is_err());
    for uri in [
        "http:",
        "HTTP://ok",
        "http:///path",
        "http://#",
        "https://test",
        "file:///tmp",
        "http://a b",
        "http://a\\b",
        "http://a\n",
    ] {
        assert!(!Operation::Http.accepts_uri(uri.as_bytes()));
    }
    for n in [2048, 2049] {
        let mut uri = b"tel:".to_vec();
        uri.resize(n, b'0');
        assert_eq!(Operation::Tel.accepts_uri(&uri), n == 2048);
    }
}

#[test]
fn receive_only_the_exact_sealed_open_at_both_bounds() {
    for (len, seal, wrong_packet, wrong_size) in [
        (0, true, false, false),
        (65536, true, false, false),
        (4, false, false, false),
        (4, true, true, false),
        (4, true, false, true),
    ] {
        let op = Operation::Open;
        script(
            op,
            move |s, side| {
                answer(s, op, 2, 0, 40);
                let mut packet = record(b"SHF1", op, 2, len);
                if wrong_packet {
                    packet[16] ^= 1;
                }
                packet::send_file(
                    side.as_fd(),
                    &packet,
                    &file(len as usize + usize::from(wrong_size), seal),
                )
                .unwrap();
                send(s, &record(b"SHR1", op, 2, len));
            },
            |c| {
                choose(c, 2, None);
                assert!(matches!(progress(c), Ok(Status::Idle)));
                let result = next(c);
                if seal && !wrong_packet && !wrong_size {
                    let Status::Opened(f) = result.unwrap() else {
                        panic!()
                    };
                    let mut b = vec![0; len as usize];
                    f.read_exact_at(&mut b, 0).unwrap();
                    assert!(b.iter().all(|b| *b == 0x6a));
                    assert!(f.write_at(b"x", 0).is_err());
                } else {
                    assert!(result.is_err());
                }
            },
        );
    }
}

#[test]
fn save_sends_one_descriptor_before_its_only_selection() {
    let op = Operation::Save;
    for n in [0, 65536] {
        script(
            op,
            move |s, side| {
                answer(s, op, 2, n, 40);
                let f = packet::receive_file(side.as_fd(), &record(b"SHF1", op, 2, n)).unwrap();
                assert_eq!(f.metadata().unwrap().len(), n);
                send(s, &record(b"SHR1", op, 2, n));
            },
            |c| {
                let id = c.offer().unwrap().identity();
                for f in [file(65537, true), file(1, false)] {
                    assert!(c.choose(id, 2, Some(&f), Instant::now()).is_err());
                }
                choose(c, 2, Some(&file(n as usize, true)));
                assert!(matches!(progress(c), Ok(Status::Idle)));
                assert!(matches!(next(c),Ok(Status::Saved(m)) if m==n));
            },
        );
    }
}

#[test]
fn only_exact_uri_receipts_reach_the_selected_handler() {
    for (op, uri, ok) in [
        (Operation::Http, "http://example.test/a", true),
        (Operation::Https, "https://example.test/b", true),
        (Operation::Mailto, "mailto:user@example.test", true),
        (Operation::Tel, "tel:+15550123", true),
        (Operation::Https, "file:///bad", false),
        (Operation::Mailto, "tel:222", false),
    ] {
        script(
            op,
            move |s, _| {
                answer(s, op, 1, 0, 40);
                let mut reply = record(b"SHR1", op, 1, uri.len() as u64).to_vec();
                reply.extend(uri.as_bytes());
                send(s, &reply);
            },
            |c| {
                choose(c, 1, None);
                assert!(matches!(progress(c), Ok(Status::Idle)));
                let result = next(c);
                if ok {
                    assert!(matches!(result,Ok(Status::Uri(text)) if text==uri));
                } else {
                    assert!(result.is_err());
                }
            },
        )
    }
}

#[test]
fn only_one_descriptor_after_selection_even_when_the_receipt_arrives_first() {
    use sophia_portal_client::handoff::seal;
    use std::sync::mpsc::sync_channel;
    assert!(seal(&vec![1; 65537]).is_err());
    for case in ["early", "late", "twice", "deadline"] {
        let (release, wait) = sync_channel(1);
        let (sent, ready) = sync_channel(1);
        let op = Operation::Open;
        script(
            op,
            move |s, side| {
                let stub = record(b"SHF1", op, 2, 0);
                let send_one =
                    || packet::send_file(side.as_fd(), &stub, &seal(b"").unwrap()).unwrap();
                if case == "early" {
                    wait.recv_timeout(LIMIT).unwrap();
                    send_one();
                    sent.send(()).unwrap();
                    return;
                }
                answer(s, op, 2, 0, 40);
                if case == "twice" {
                    send_one();
                    send_one();
                }
                send(s, &record(b"SHR1", op, 2, 0));
                if case == "late" {
                    wait.recv_timeout(LIMIT).unwrap();
                    send_one();
                }
            },
            |c| {
                if case == "early" {
                    release.send(()).unwrap();
                    ready.recv_timeout(LIMIT).unwrap();
                    assert!(c.poll(Instant::now()).is_err());
                    return;
                }
                choose(c, 2, None);
                assert!(matches!(progress(c), Ok(Status::Idle)));
                if case == "twice" {
                    assert!(next(c).is_err());
                    return;
                }
                c.request(Instant::now()).unwrap();
                while c.waiting_descriptor().is_none() {
                    assert!(matches!(c.poll(Instant::now()), Ok(Status::Waiting)));
                }
                if case == "deadline" {
                    assert!(matches!(c.poll(c.deadline()), Err(Error::Deadline)));
                    return;
                }
                release.send(()).unwrap();
                assert!(matches!(progress(c), Ok(Status::Opened(_))));
            },
        );
    }
}

#[test]
fn cancel_failure_and_expiry_never_resubmit() {
    let op = Operation::Save;
    script(
        op,
        |s, _| answer(s, Operation::Save, 0, 0, 40),
        |c| {
            choose(c, 0, None);
            assert!(matches!(progress(c), Ok(Status::Cancelled)));
        },
    );
    script(
        op,
        |s, _| answer(s, Operation::Save, 0, 0, 39),
        |c| {
            choose(c, 0, None);
            assert!(matches!(progress(c), Err(Error::Protocol)));
        },
    );
    script(
        op,
        |s, _| exchange(s, 118, 7, |_| 116u32.to_le_bytes().to_vec()),
        |c| {
            choose(c, 2, Some(&file(4, true)));
            assert!(matches!(progress(c), Err(Error::Remote(_))));
        },
    );
    script(
        op,
        |_, _| {},
        |c| {
            choose(c, 2, Some(&file(4, true)));
            assert!(matches!(c.poll(c.deadline()), Err(Error::Deadline)));
        },
    );
    script(
        op,
        |_, _| {},
        |c| {
            assert!(matches!(
                c.poll(Instant::now() - LIMIT),
                Err(Error::Deadline)
            ));
        },
    );
}
