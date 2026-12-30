//! Supplied control verdicts and real Unix stream pairs. No display.
use sophia_pixel_transfer::{Area, Error, Key, Outcome, Producer, Progress, Scope, Target};
use std::{
    io::{ErrorKind, Read},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const SCOPE: Scope = Scope {
    connection: 7,
    grant: 8,
    channel: 9,
};
const ONE: Target = Target {
    id: 1,
    generation: 10,
    width: 64,
    height: 32,
};
const TWO: Target = Target {
    id: 2,
    generation: 11,
    width: 77,
    height: 43,
};
fn full(t: Target) -> Area {
    Area {
        x: 0,
        y: 0,
        width: t.width,
        height: t.height,
    }
}
fn key(t: Target, n: u64) -> Key {
    Key {
        scope: SCOPE,
        target: t,
        number: n,
        resource: t.id + 3,
        generation: n,
    }
}
fn pair(t: &[Target]) -> (Producer<Vec<u8>>, UnixStream) {
    let (a, b) = UnixStream::pair().unwrap();
    b.set_nonblocking(true).unwrap();
    (Producer::new(SCOPE, t, a).unwrap(), b)
}
fn pixels(t: Target) -> Vec<u8> {
    (0..(t.width * t.height * 4))
        .map(|n| (n % 251) as u8)
        .collect()
}
fn drain(peer: &mut UnixStream, v: &mut Vec<u8>) {
    let mut data = [0; 2053];
    loop {
        match peer.read(&mut data) {
            Ok(0) => break,
            Ok(n) => v.extend_from_slice(&data[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            e => panic!("{e:?}"),
        }
    }
}
fn send(p: &mut Producer<Vec<u8>>, peer: &mut UnixStream, k: Key, r: Area) -> Vec<u8> {
    let mut got = Vec::new();
    let end = Instant::now() + Duration::from_secs(5);
    while p.writable().is_some() {
        assert!(Instant::now() < end);
        let before = got.len();
        match p.turn().unwrap() {
            Progress::Waiting | Progress::More => {}
            Progress::Sent(sent) => assert_eq!(sent, k),
            Progress::Idle => panic!(),
        }
        drain(peer, &mut got);
        assert!(got.len() - before <= 65536);
    }
    let bytes = pixels(k.target);
    let mut expected = k.number.to_le_bytes().to_vec();
    expected.extend((u64::from(r.width) * u64::from(r.height) * 4).to_le_bytes());
    for y in r.y..r.y + r.height {
        let first = ((k.target.width * y + r.x) * 4) as usize;
        expected.extend(&bytes[first..first + r.width as usize * 4]);
    }
    assert_eq!(got.len(), expected.len());
    assert!(got == expected);
    assert_eq!(p.turn(), Ok(Progress::Idle));
    p.status(k, Outcome::Accepted, bytes.len() as u64).unwrap();
    p.release(k, Outcome::Accepted).unwrap()
}

#[test]
fn targets_can_dispatch_out_of_order_and_only_release_returns_the_original() {
    let (mut p, mut peer) = pair(&[ONE, TWO]);
    let a = key(ONE, 1);
    let b = key(TWO, 2);
    let source = pixels(ONE);
    let addr = source.as_ptr();
    p.offer(a, full(ONE), source).unwrap();
    p.offer(b, full(TWO), pixels(TWO)).unwrap();
    assert!(p.writable().is_none());
    assert_eq!(p.turn(), Ok(Progress::Idle));
    let mut v = Vec::new();
    drain(&mut peer, &mut v);
    assert!(v.is_empty());
    for k in [b, a] {
        let r = full(k.target);
        p.request(k, r, u64::from(r.width * r.height * 4)).unwrap();
        let source = send(&mut p, &mut peer, k, r);
        if k == a {
            assert_eq!(source.as_ptr(), addr);
        }
    }
}
#[test]
fn cancellation_before_dispatch_does_not_touch_another_active_send() {
    let (mut p, mut peer) = pair(&[ONE, TWO]);
    let a = key(ONE, 1);
    let b = key(TWO, 2);
    p.offer(a, full(ONE), pixels(ONE)).unwrap();
    p.offer(b, full(TWO), pixels(TWO)).unwrap();
    p.request(b, full(TWO), pixels(TWO).len() as u64).unwrap();
    p.status(a, Outcome::Cancelled, 0).unwrap();
    let k = key(ONE, 3);
    let (err, img) = p.offer(k, full(ONE), pixels(ONE)).unwrap_err();
    assert_eq!(err, Error::Busy);
    p.release(a, Outcome::Cancelled).unwrap();
    p.offer(k, full(ONE), img).unwrap();
    send(&mut p, &mut peer, b, full(TWO));
    p.request(k, full(ONE), pixels(ONE).len() as u64).unwrap();
    send(&mut p, &mut peer, k, full(ONE));
}
#[test]
fn non_contiguous_rows_and_an_empty_repair_are_both_framed() {
    let (mut p, mut peer) = pair(&[ONE]);
    let patch = Area {
        x: 5,
        y: 10,
        width: 1,
        height: 1,
    };
    let r = Area {
        x: 4,
        y: 2,
        width: 5,
        height: 30,
    };
    let empty = Area {
        x: 64,
        y: 32,
        width: 0,
        height: 0,
    };
    for (k, damage, request, n) in [(key(ONE, 1), patch, r, 600), (key(ONE, 2), empty, empty, 0)] {
        p.offer(k, damage, pixels(ONE)).unwrap();
        p.request(k, request, n).unwrap();
        send(&mut p, &mut peer, k, request);
    }
}
#[test]
fn no_bytes_for_wrong_identity_extent_or_incomplete_repair() {
    let a = key(ONE, 1);
    for field in 0..13 {
        let (mut p, mut peer) = pair(&[ONE]);
        p.offer(a, full(ONE), pixels(ONE)).unwrap();
        let mut k = a;
        let mut r = full(ONE);
        let mut n = 8192;
        match field {
            0 => k.number += 1,
            1 => k.scope.connection += 1,
            2 => k.scope.grant += 1,
            3 => k.scope.channel += 1,
            4 => k.resource += 1,
            5 => k.generation += 1,
            6 => k.target.id += 1,
            7 => k.target.generation += 1,
            8 => k.target.width += 1,
            9 => k.target.height += 1,
            10 => r.x = u32::MAX,
            11 => {
                r.width -= 1;
                n -= 128;
            }
            _ => n += 1,
        }
        assert_eq!(p.request(k, r, n), Err(Error::Protocol));
        assert_eq!(p.turn(), Err(Error::Closed));
        let mut v = Vec::new();
        drain(&mut peer, &mut v);
        assert!(v.is_empty());
    }
}
#[test]
fn a_full_socket_yields_and_only_the_remaining_bytes_follow() {
    let target = Target {
        width: 2048,
        height: 1024,
        ..ONE
    };
    let k = key(target, 1);
    let (mut p, mut peer) = pair(&[target]);
    let image = pixels(target);
    let len = image.len();
    p.offer(k, full(target), image).unwrap();
    p.request(k, full(target), len as u64).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < end);
        match p.turn().unwrap() {
            Progress::More => {}
            Progress::Waiting => break,
            other => panic!("{other:?}"),
        }
    }
    assert!(p.writable().is_some());
    assert_eq!(p.turn(), Ok(Progress::Waiting));
    let mut got = Vec::new();
    while p.writable().is_some() {
        assert!(Instant::now() < end);
        drain(&mut peer, &mut got);
        p.turn().unwrap();
    }
    drain(&mut peer, &mut got);
    assert_eq!(got.len(), 16 + len);
    assert_eq!(got[..8], 1u64.to_le_bytes());
    assert_eq!(got[8..16], (len as u64).to_le_bytes());
    p.status(k, Outcome::Accepted, len as u64).unwrap();
    assert!(p.release(k, Outcome::Accepted).unwrap() == got[16..]);
}
#[test]
fn early_or_mismatched_receipts_never_recycle_a_source() {
    let a = key(ONE, 1);
    for fault in 0..6 {
        let (mut p, mut peer) = pair(&[ONE]);
        p.offer(a, full(ONE), pixels(ONE)).unwrap();
        let e = match fault {
            0 => p.release(a, Outcome::Accepted).unwrap_err(),
            1 => p.status(a, Outcome::Accepted, 8192).unwrap_err(),
            2 => {
                p.request(a, full(ONE), 8192).unwrap();
                p.status(a, Outcome::Cancelled, 0).unwrap_err()
            }
            3 => {
                p.status(a, Outcome::Cancelled, 0).unwrap();
                p.release(a, Outcome::Accepted).unwrap_err()
            }
            4 => {
                p.request(a, full(ONE), 8192).unwrap();
                p.request(a, full(ONE), 8192).unwrap_err()
            }
            _ => {
                p.request(a, full(ONE), 8192).unwrap();
                let mut received = Vec::new();
                let end = Instant::now() + Duration::from_secs(3);
                while p.writable().is_some() {
                    assert!(Instant::now() < end);
                    p.turn().unwrap();
                    drain(&mut peer, &mut received);
                }
                assert_eq!(received.len(), 8192 + 16);
                p.status(a, Outcome::Accepted, 8188).unwrap_err()
            }
        };
        assert_eq!(e, Error::Protocol);
        assert_eq!(p.turn(), Err(Error::Closed));
    }
}
#[test]
fn a_failed_stream_can_settle_but_cannot_restart() {
    let (mut p, _peer) = pair(&[ONE, TWO]);
    let a = key(ONE, 1);
    let b = key(TWO, 2);
    p.offer(a, full(ONE), pixels(ONE)).unwrap();
    p.offer(b, full(TWO), pixels(TWO)).unwrap();
    p.request(a, full(ONE), 8192).unwrap();
    p.status(a, Outcome::Failed(3), 0).unwrap();
    assert!(p.writable().is_none());
    p.release(a, Outcome::Failed(3)).unwrap();
    p.status(b, Outcome::Cancelled, 0).unwrap();
    p.release(b, Outcome::Cancelled).unwrap();
    assert_eq!(
        p.offer(key(TWO, 3), full(TWO), pixels(TWO)).unwrap_err().0,
        Error::Closed
    );
    p.close();
    assert_eq!(p.turn(), Err(Error::Closed));
}

#[test]
fn loss_during_a_partial_write_closes_both_lanes_without_a_release() {
    let target = Target {
        width: 512,
        height: 100,
        ..ONE
    };
    let (mut p, peer) = pair(&[target, TWO]);
    let a = key(target, 1);
    let b = key(TWO, 2);
    p.offer(a, full(target), pixels(target)).unwrap();
    p.offer(b, full(TWO), pixels(TWO)).unwrap();
    p.request(a, full(target), 512 * 100 * 4).unwrap();
    assert_eq!(p.turn(), Ok(Progress::More));
    drop(peer);
    let result = p.turn();
    assert!(matches!(result, Err(Error::Io(_))), "{result:?}");
    assert!(p.writable().is_none());
    for k in [a, b] {
        assert_eq!(p.release(k, Outcome::Accepted), Err(Error::Closed));
    }
}

#[test]
fn a_receipt_from_an_old_target_cannot_complete_its_replacement() {
    let a = key(ONE, 1);
    let mut stale = a;
    stale.target.generation -= 1;
    let (mut p, _peer) = pair(&[ONE]);
    p.offer(a, full(ONE), pixels(ONE)).unwrap();
    p.status(a, Outcome::Cancelled, 0).unwrap();
    assert_eq!(p.release(stale, Outcome::Cancelled), Err(Error::Protocol));
    assert_eq!(p.release(a, Outcome::Cancelled), Err(Error::Closed));
}

#[test]
fn local_rejections_leave_the_channel_and_next_number_alone() {
    let (mut p, mut peer) = pair(&[ONE]);
    let a = key(ONE, 1);
    let b = key(TWO, 1);
    assert_eq!(
        p.offer(b, full(TWO), pixels(TWO)).unwrap_err().0,
        Error::Invalid
    );
    assert_eq!(
        p.offer(a, full(ONE), vec![0; 10]).unwrap_err().0,
        Error::Invalid
    );
    assert_eq!(
        p.offer(
            a,
            Area {
                y: 33,
                height: 0,
                ..full(ONE)
            },
            pixels(ONE)
        )
        .unwrap_err()
        .0,
        Error::Invalid
    );
    p.offer(a, full(ONE), pixels(ONE)).unwrap();
    p.request(a, full(ONE), 8192).unwrap();
    send(&mut p, &mut peer, a, full(ONE));
    assert_eq!(
        p.offer(a, full(ONE), pixels(ONE)).unwrap_err().0,
        Error::Invalid
    );
    assert!(p.writable().is_none());
}
