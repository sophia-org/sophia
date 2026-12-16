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
    let tail = std::env::args().nth(2).unwrap().parse().unwrap();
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
            p.poll().unwrap();
        }
    }
    assert_eq!(
        p.uses_control_ring(),
        matches!(mode.as_str(), "ring" | "revoke")
    );
    let t = p.flush(pending).unwrap();
    assert!(matches!(p.wait(t, stop).unwrap(), Reply::Flush));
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
