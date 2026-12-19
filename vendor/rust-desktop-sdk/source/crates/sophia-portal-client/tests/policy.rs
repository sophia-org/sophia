use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_records::Errno;
use sophia_portal_client::policy::{Decision, Error, Provider, Question, Status};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const BOUND: Duration = Duration::from_secs(4);

fn question(id: u64) -> Vec<u8> {
    let mut b = b"SPQ1\x01\0\0\0".to_vec();
    for n in [18, id, 41, 42, 7, 5, 30000] {
        b.extend(n.to_le_bytes());
    }
    b
}

#[test]
fn records_are_exact_and_bounded() {
    let bytes = question(37);
    let q = Question::decode(&bytes).unwrap();
    assert_eq!(
        (q.source, q.destination, q.generation, q.declared_bytes),
        (41, 42, 7, 5)
    );
    for n in 0..64 {
        assert!(Question::decode(&bytes[..n]).is_err());
    }
    let mut tail = bytes.clone();
    tail.push(0);
    assert!(Question::decode(&tail).is_err());
    for (offset, n) in [
        (0, 0),
        (4, 0),
        (4, 8),
        (5, 1),
        (6, 1),
        (7, 1),
        (8, 0),
        (16, 0),
        (24, 0),
        (32, 0),
        (32, 41),
        (40, 0),
    ] {
        let mut b = bytes.clone();
        b[offset] = n;
        assert!(Question::decode(&b).is_err(), "{offset} {n}");
    }
    for n in [0_u64, 30001, u64::MAX] {
        let mut b = bytes.clone();
        b[56..].copy_from_slice(&n.to_le_bytes());
        assert!(Question::decode(&b).is_err());
    }
    for code in 1..=7 {
        let mut b = bytes.clone();
        b[4] = code;
        assert_eq!(Question::decode(&b).unwrap().operation as u8, code);
    }
}

fn exchange(s: &mut UnixStream, request: u8, reply: u8, body: impl FnOnce(&[u8]) -> Vec<u8>) {
    let mut h = [0; 7];
    s.read_exact(&mut h).unwrap();
    assert_eq!(h[4], request);
    let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
    assert!((7..=8192).contains(&n));
    let mut b = vec![0; n - 7];
    s.read_exact(&mut b).unwrap();
    let r = body(&b);
    h[..4].copy_from_slice(&((7 + r.len()) as u32).to_le_bytes());
    h[4] = reply;
    s.write_all(&h).unwrap();
    s.write_all(&r).unwrap();
}

fn session(
    iounit: u32,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
    test: impl FnOnce(&mut Provider),
) {
    peer(Ok(iounit), script, test);
}

fn peer(
    open: Result<u32, Errno>,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
    test: impl FnOnce(&mut Provider),
) {
    let (mut s, c) = UnixStream::pair().unwrap();
    s.set_read_timeout(Some(BOUND)).unwrap();
    s.set_write_timeout(Some(BOUND)).unwrap();
    let host = std::thread::spawn(move || {
        exchange(&mut s, 100, 101, |b| b.to_vec());
        exchange(&mut s, 104, 105, |_| {
            let mut q = vec![0; 13];
            q[0] = 0x80;
            q
        });
        if open == Err(Errno::ENOENT) {
            exchange(&mut s, 110, 7, |_| 2u32.to_le_bytes().to_vec());
            assert_eq!(s.read(&mut [0; 1]).unwrap(), 0);
            return;
        }
        exchange(&mut s, 110, 111, |b| {
            assert_eq!(&b[12..], b"policy-v1");
            let mut q = vec![0; 15];
            q[0] = 1;
            q[7] = 8;
            q
        });
        let Ok(iounit) = open else {
            exchange(&mut s, 12, 7, |_| 11u32.to_le_bytes().to_vec());
            assert_eq!(s.read(&mut [0; 1]).unwrap(), 0);
            return;
        };
        exchange(&mut s, 12, 13, |b| {
            assert_eq!(&b[4..], &2u32.to_le_bytes());
            let mut q = vec![0; 17];
            q[5] = 8;
            q[13..].copy_from_slice(&iounit.to_le_bytes());
            q
        });
        script(&mut s);
        assert_eq!(s.read(&mut [0; 1]).unwrap(), 0, "unexpected replay");
    });
    let mut wire = Pipeline::over(
        c,
        PipelineLimits {
            msize: 8192,
            ..Default::default()
        },
        BOUND,
    )
    .unwrap();
    let (tag, root) = wire.attach(b"", b"").unwrap();
    assert!(matches!(
        wire.wait(tag, Instant::now() + BOUND).unwrap(),
        Reply::Attach(_)
    ));
    let mut p = Provider::start(wire, root, 18).unwrap();
    test(&mut p);
    drop(p);
    host.join().unwrap();
}

fn send(s: &mut UnixStream, bytes: Vec<u8>) {
    exchange(s, 116, 117, |b| {
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[12..], &64u32.to_le_bytes());
        let mut r = (bytes.len() as u32).to_le_bytes().to_vec();
        r.extend(bytes);
        r
    });
}

fn answer(s: &mut UnixStream, n: u64, code: u8, count: u32) {
    exchange(s, 118, 119, |b| {
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[12..16], &24u32.to_le_bytes());
        assert_eq!(&b[16..20], b"SPA1");
        assert_eq!(&b[20..24], &[code, 0, 0, 0]);
        assert_eq!(&b[24..32], &18u64.to_le_bytes());
        assert_eq!(&b[32..], &n.to_le_bytes());
        count.to_le_bytes().to_vec()
    });
}

fn progress(p: &mut Provider) -> Result<Status, Error> {
    let deadline = Instant::now() + BOUND;
    loop {
        assert!(Instant::now() < deadline);
        let step = p.poll(Instant::now())?;
        if step != Status::Waiting {
            return Ok(step);
        }
        std::thread::yield_now();
    }
}

fn read(p: &mut Provider) -> Question {
    p.request(Instant::now()).unwrap();
    assert_eq!(p.request(Instant::now()), Err(Error::Invalid));
    let Status::Question(q) = progress(p).unwrap() else {
        panic!()
    };
    assert_eq!(progress(p), Ok(Status::Question(q)));
    q
}

#[test]
fn two_independent_answers_and_a_stale_action() {
    session(
        64,
        |s| {
            exchange(s, 116, 7, |_| 11u32.to_le_bytes().to_vec());
            send(s, question(1));
            answer(s, 1, 2, 24);
            send(s, question(3));
            answer(s, 3, 1, 24);
            send(s, question(3));
        },
        |p| {
            assert_eq!(progress(p), Ok(Status::Idle));
            p.request(Instant::now()).unwrap();
            assert_eq!(progress(p), Ok(Status::Idle));
            let a = read(p);
            p.answer(a, Decision::AllowOnce, Instant::now()).unwrap();
            assert!(p.answer(a, Decision::Deny, Instant::now()).is_err());
            assert_eq!(progress(p), Ok(Status::Answered));
            let b = read(p);
            assert!(p.answer(a, Decision::AllowOnce, Instant::now()).is_err());
            p.answer(b, Decision::Deny, Instant::now()).unwrap();
            assert_eq!(progress(p), Ok(Status::Answered));
            p.request(Instant::now()).unwrap();
            assert_eq!(progress(p), Err(Error::Protocol));
            assert_eq!(progress(p), Err(Error::Closed));
        },
    );
}

#[test]
fn stale_or_uncertain_decisions_are_terminal() {
    for error in [Errno::ENOENT, Errno::EAGAIN] {
        peer(
            Err(error),
            |_| panic!(),
            |p| {
                assert_eq!(progress(p), Err(Error::Remote(error)));
                assert_eq!(progress(p), Err(Error::Closed));
            },
        );
    }
    session(
        63,
        |_| {},
        |p| assert_eq!(progress(p), Err(Error::Protocol)),
    );
    session(
        0,
        |s| {
            let mut b = question(2);
            b[8] = 17;
            send(s, b)
        },
        |p| {
            assert_eq!(progress(p), Ok(Status::Idle));
            p.request(Instant::now()).unwrap();
            assert_eq!(progress(p), Err(Error::Protocol));
        },
    );
    for fault in 0..5 {
        session(
            0,
            move |s| {
                send(s, question(1));
                match fault {
                    0 => answer(s, 1, 2, 23),
                    1 => exchange(s, 118, 7, |_| 116u32.to_le_bytes().to_vec()),
                    _ => {}
                }
            },
            move |p| {
                assert_eq!(progress(p), Ok(Status::Idle));
                let q = read(p);
                let deadline = p.deadline().unwrap();
                if fault == 2 {
                    assert_eq!(
                        p.answer(q, Decision::AllowOnce, deadline),
                        Err(Error::Deadline)
                    );
                } else if fault == 3 {
                    assert_eq!(p.poll(deadline), Err(Error::Deadline));
                } else if fault == 4 {
                    p.answer(q, Decision::AllowOnce, Instant::now()).unwrap();
                    assert_eq!(p.poll(deadline), Err(Error::Deadline));
                } else {
                    p.answer(q, Decision::AllowOnce, Instant::now()).unwrap();
                    let e = if fault == 0 {
                        Error::Protocol
                    } else {
                        Error::Remote(Errno::ESTALE)
                    };
                    assert_eq!(progress(p), Err(e));
                }
                assert_eq!(progress(p), Err(Error::Closed));
            },
        );
    }
}

#[test]
fn the_read_trip_counts_against_the_question_budget() {
    session(
        64,
        |s| send(s, question(1)),
        |p| {
            assert_eq!(progress(p), Ok(Status::Idle));
            let start = Instant::now();
            p.request(start).unwrap();
            assert_eq!(p.poll(start - BOUND), Err(Error::Invalid));
            let now = start + Duration::from_secs(30);
            loop {
                assert!(start.elapsed() < BOUND);
                match p.poll(now) {
                    Ok(Status::Waiting) => std::thread::yield_now(),
                    Err(Error::Deadline) => break,
                    result => panic!("{result:?}"),
                }
            }
        },
    )
}

#[test]
fn no_retry_after_sending_without_an_ack() {
    let (sent, seen) = std::sync::mpsc::channel();
    session(
        64,
        move |s| {
            send(s, question(1));
            let mut write = [0; 47];
            s.read_exact(&mut write).unwrap();
            assert_eq!(&write[23..27], b"SPA1");
            sent.send(()).unwrap();
        },
        |p| {
            assert_eq!(progress(p), Ok(Status::Idle));
            let q = read(p);
            p.answer(q, Decision::AllowOnce, Instant::now()).unwrap();
            assert_eq!(p.poll(Instant::now()), Ok(Status::Waiting));
            seen.recv_timeout(BOUND).unwrap();
            assert_eq!(p.poll(p.deadline().unwrap()), Err(Error::Deadline));
            assert_eq!(p.poll(Instant::now()), Err(Error::Closed));
        },
    );
}
