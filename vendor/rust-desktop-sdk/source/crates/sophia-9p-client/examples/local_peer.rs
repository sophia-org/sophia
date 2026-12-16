//! Standalone conformance peer. The harness supplies the authorized stream
//! and dedicated channel as stdin and stdout. It also supplies the event tail.
#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn main() {
    use rustix::event::{PollFd, PollFlags, poll};
    use sophia_9p_client::{
        pipeline::{Pipeline, PipelineLimits, Reply},
        records::Errno,
    };
    use std::{
        io,
        time::{Duration, Instant},
    };
    let mode = std::env::args().nth(1).unwrap();
    let checkpoint = |marker: u8| {
        assert_eq!(rustix::io::write(io::stderr(), &[marker]).unwrap(), 1);
        let mut go = [0];
        assert_eq!(rustix::io::read(io::stderr(), &mut go[..]).unwrap(), 1);
        assert_eq!(go, *b"G");
    };
    let tail = std::env::args().nth(2).unwrap().parse().unwrap();
    if matches!(mode.as_str(), "cancel" | "wait-fail") {
        checkpoint(b'B');
    }
    let mut p = Pipeline::over(
        rustix::io::dup(io::stdin()).unwrap().into(),
        PipelineLimits::default(),
        Duration::from_secs(2),
    )
    .unwrap();
    let stop = Instant::now() + Duration::from_secs(4);
    let (t, root) = p.attach(b"", b"").unwrap();
    assert!(matches!(p.wait(t, stop).unwrap(), Reply::Attach(_)));
    let mut open = |name: &[u8]| {
        let (t, f) = p.walk(root, &[name]).unwrap();
        assert!(matches!(p.wait(t, stop).unwrap(), Reply::Walk(_)));
        let t = p.lopen(f, 0).unwrap();
        assert!(matches!(p.wait(t, stop).unwrap(), Reply::Lopen { .. }));
        f
    };
    let snapshot = open(b"snapshot");
    let events = open(b"events");
    let t = p.read(snapshot, 0, 4096).unwrap();
    let Reply::Read(first) = p.wait(t, stop).unwrap() else {
        panic!()
    };
    assert!(!first.is_empty());
    let pending = p.read(events, tail, 4096).unwrap();
    if mode != "legacy" {
        p.discover_local_transport(root, rustix::io::dup(io::stdout()).unwrap(), Instant::now())
            .unwrap();
        while let Some(deadline) = p.control_deadline() {
            if mode == "cancel" && p.control_interest() == PollFlags::IN {
                checkpoint(b'A');
                drop(p);
                checkpoint(b'D');
                return;
            }
            let i = p.io_interest().unwrap();
            let mut flags = PollFlags::IN;
            if i.writable {
                flags |= PollFlags::OUT;
            }
            let mut fds = vec![PollFd::new(&p, flags)];
            if !p.control_interest().is_empty() {
                fds.push(PollFd::from_borrowed_fd(
                    p.local_transport_source().unwrap(),
                    p.control_interest(),
                ));
            }
            let left = deadline
                .saturating_duration_since(Instant::now())
                .try_into()
                .unwrap();
            if !i.immediate {
                poll(&mut fds, Some(&left)).unwrap();
            }
            if let Err(error) = p.poll() {
                assert_eq!(mode, "bad-ready", "{error:?}");
                assert!(p.poll().is_err());
                assert!(!p.uses_control_ring() && p.take_reply().is_none());
                return;
            }
        }
    }
    assert_ne!(mode, "bad-ready");
    assert_eq!(
        p.uses_control_ring(),
        matches!(mode.as_str(), "ring" | "revoke" | "pressure" | "wait-fail")
    );
    if mode == "wait-fail" {
        assert_eq!(p.outstanding(), 1);
        assert!(!p.io_interest().unwrap().immediate);
        let invalid = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 1_000_000_000,
        };
        assert_eq!(
            poll(&mut [PollFd::new(&p, PollFlags::IN)], Some(&invalid)),
            Err(rustix::io::Errno::INVAL)
        );
        checkpoint(b'A');
        drop(p);
        checkpoint(b'D');
        return;
    }
    let t = p.flush(pending).unwrap();
    if mode == "pressure" {
        p.poll().unwrap();
        assert_eq!(rustix::io::write(io::stderr(), b"F").unwrap(), 1);
        assert!(matches!(p.wait(pending, stop).unwrap(), Reply::Read(bytes) if !bytes.is_empty()));
    }
    assert!(matches!(p.wait(t, stop).unwrap(), Reply::Flush));
    assert!(p.take_reply().is_none());
    for name in [b"image".as_slice(), b"wm", b"transport-ring-v1"] {
        if mode == "legacy" && name == b"transport-ring-v1" {
            continue;
        }
        let (t, _) = p.walk(root, &[name]).unwrap();
        assert!(matches!(
            p.wait(t, stop).unwrap(),
            Reply::Error(Errno::ENOENT)
        ));
    }
    if mode == "revoke" {
        let t = p.read(snapshot, 0, 4096).unwrap();
        assert!(p.wait(t, stop).is_err() && Instant::now() < stop);
        return;
    }
    if mode == "pressure" {
        let write = p.write(snapshot, 0, &vec![0x58; 65536 - 23]).unwrap();
        assert!(matches!(
            p.wait(write, stop).unwrap(),
            Reply::Error(Errno::EBADF)
        ));
        // The test harness uses stderr as a private rendezvous socket.
        // Submit both reads before allowing the host to fill the ring.
        for (left, right) in [(65525, 65525), (4085, 4086)] {
            let a = p.read(snapshot, 41, left).unwrap();
            let b = p.read(snapshot, 42, right).unwrap();
            if left == 65525 {
                p.poll().unwrap();
                assert_eq!(rustix::io::write(io::stderr(), b"P").unwrap(), 1);
                let mut go = [0];
                assert_eq!(rustix::io::read(io::stderr(), &mut go[..]).unwrap(), 1);
                assert_eq!(go, *b"G");
            }
            for (tag, byte, size) in [(a, 41, left), (b, 42, right)] {
                let Reply::Read(data) = p.wait(tag, stop).unwrap() else {
                    panic!()
                };
                assert_eq!(data.len(), size as usize);
                assert!(data.iter().all(|b| *b == byte));
            }
        }
    }
    for _ in 0..64 {
        let t = p.read(snapshot, 0, 4096).unwrap();
        assert!(matches!(p.wait(t,stop).unwrap(),Reply::Read(ref v) if *v==first));
    }
    for f in [events, snapshot, root] {
        let t = p.clunk(f).unwrap();
        assert!(matches!(p.wait(t, stop).unwrap(), Reply::Clunk));
    }
    assert_eq!(p.outstanding(), 0);
}
#[cfg(not(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
)))]
fn main() {
    panic!("requires Linux ring support")
}
