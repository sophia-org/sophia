//! Independent byte literals. The caller can still own an outstanding
//! TWrite when both terminal records have already arrived.
use super::*;
use sophia_shell_protocol::ContentGrant;
use std::io::Read;

fn words(magic: &[u8; 4], words: &[u64]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend((8 + 8 * words.len() as u32).to_le_bytes());
    for w in words {
        bytes.extend(w.to_le_bytes());
    }
    bytes
}
fn descriptor() -> Vec<u8> {
    words(
        b"PT3D",
        &[10, 11, 12, 13, 20, 21, 30, 31, 2, 1, 22, 23, 32, 33, 1, 2],
    )
}
fn channel() -> (Channel, UnixStream) {
    let (stream, read) = UnixStream::pair().unwrap();
    let grant = ContentGrant {
        connection_epoch: 10,
        content_grant_epoch: 11,
    };
    (
        Channel {
            limits: ContentLimits::prototype(grant),
            topology: 13,
            outputs: vec![
                ContentOutputId {
                    id: 30,
                    generation: 31,
                },
                ContentOutputId {
                    id: 32,
                    generation: 33,
                },
            ],
            file: Fid(5),
            open: None,
            socket: Some(stream),
            ready: None,
        },
        read,
    )
}
fn offer() -> (Channel, UnixStream) {
    let (mut c, read) = channel();
    c.discover(&descriptor()).unwrap();
    let r = c.ready.as_mut().unwrap();
    let key = Key {
        scope: r.scope,
        number: 100,
        target: r.sites[0].target,
        resource: 71,
        generation: 25,
    };
    r.producer
        .offer(
            key,
            Area {
                x: 0,
                y: 0,
                width: 2,
                height: 1,
            },
            vec![1, 2, 3, 255, 4, 5, 6, 255],
        )
        .unwrap();
    r.lanes[0] = Some(Held {
        key,
        write: Some(Tag(4)),
        status: None,
        receipt: None,
    });
    (c, read)
}
fn request() -> Vec<u8> {
    words(
        b"PT3Q",
        &[10, 11, 12, 3, 100, 71, 25, 0, 2 + (1 << 32), 8, 0],
    )
}
fn release(reason: u64) -> Vec<u8> {
    words(b"PT3R", &[10, 11, 12, 5, 100, 71, 25, 0, 0, 0, reason])
}
fn status() -> ContentResourceStatus {
    ContentResourceStatus {
        grant: ContentGrant {
            connection_epoch: 10,
            content_grant_epoch: 11,
        },
        resource: ContentResourceId {
            id: 71,
            generation: 25,
        },
        status: 2,
        reason: 0,
        next_ordinal: 0,
        admitted_bytes: 8,
    }
}
#[test]
fn discovery_requires_live_scope_distinct_sites_and_checked_lengths() {
    let b = descriptor();
    for n in 0..b.len() {
        assert!(channel().0.discover(&b[..n]).is_err());
    }
    for (at, v) in [
        (8, 9),
        (16, 12),
        (24, 0),
        (32, 19),
        (40, 0),
        (48, 0),
        (56, 0),
        (64, 0),
        (72, 1 << 32),
        (80, 0),
        (88, 20),
        (104, 30),
        (120, 0),
        (128, 1 << 32),
    ] {
        let mut wrong = b.clone();
        wrong[at..at + 8].copy_from_slice(&u64::to_le_bytes(v));
        assert!(channel().0.discover(&wrong).is_err(), "{at}");
    }
    let (mut c, _read) = channel();
    c.limits.max_resource_bytes = 7;
    assert!(c.discover(&b).is_err());
}
#[test]
fn changed_request_or_release_identity_cannot_start_a_write_or_return_storage() {
    let (channel, _read) = offer();
    for b in [request(), release(0)] {
        for n in 0..b.len() {
            assert!(channel.event(&b[..n]).is_err());
        }
        for at in [0, 4, 8, 16, 24, 40, 48, 56] {
            let mut wrong = b.clone();
            wrong[at] ^= 1;
            assert!(channel.event(&wrong).is_err(), "{at}");
        }
    }
    for at in [64, 72, 80] {
        let mut b = release(0);
        b[at] = 1;
        assert!(channel.event(&b).is_err());
    }
    let mut b = request();
    b[88] = 1;
    assert!(channel.event(&b).is_err());
    assert!(channel.ready.unwrap().producer.writable().is_none());
}
#[test]
fn release_and_status_can_precede_write_reply_but_neither_alone_returns_bytes() {
    let (mut c, mut read) = offer();
    let (_, e) = c.event(&release(0)).unwrap();
    assert!(c.apply(e).is_err());
    let (seq, e) = c.event(&request()).unwrap();
    assert_eq!(seq, 3);
    c.apply(e).unwrap();
    let r = c.ready.as_mut().unwrap();
    assert!(matches!(r.producer.turn(), Ok(Progress::Sent(_))));
    let mut buf = [0; 24];
    read.read_exact(&mut buf).unwrap();
    assert_eq!(&buf[..8], &100u64.to_le_bytes());
    assert_eq!(&buf[8..16], &8u64.to_le_bytes());
    assert_eq!(&buf[16..], &[1, 2, 3, 255, 4, 5, 6, 255]);
    assert!(c.status(99, &status()).is_err());
    let mut stale = status();
    stale.resource.generation += 1;
    assert!(c.status(100, &stale).is_err());
    c.status(100, &status()).unwrap();
    assert!(c.status(100, &status()).is_err());
    let (_, bad) = c.event(&release(11)).unwrap();
    assert!(c.apply(bad).is_err());
    let (_, ok) = c.event(&release(0)).unwrap();
    c.apply(ok).unwrap();
    let (_, dup) = c.event(&release(0)).unwrap();
    assert!(c.apply(dup).is_err());
    let r = c.ready.as_mut().unwrap();
    assert!(r.take_release(None).is_none());
    r.lanes[0].as_mut().unwrap().write = None;
    assert!(r.take_release(Some(999)).is_none());
    assert_eq!(r.take_release(Some(100)).unwrap().bytes, &buf[16..]);
    assert!(r.take_release(None).is_none());
}
#[test]
fn cancellation_before_request_preserves_order_and_never_writes() {
    let (mut c, mut read) = offer();
    let mut s = status();
    s.status = 4;
    s.reason = 11;
    s.admitted_bytes = 0;
    c.status(100, &s).unwrap();
    let (_, event) = c.event(&release(11)).unwrap();
    c.apply(event).unwrap();
    let r = c.ready.as_mut().unwrap();
    assert!(r.producer.writable().is_none());
    r.lanes[0].as_mut().unwrap().write = None;
    assert!(r.take_release(Some(999)).is_none());
    assert_eq!(r.take_release(None).unwrap().outcome, Outcome::Cancelled);
    read.set_nonblocking(true).unwrap();
    assert_eq!(
        read.read(&mut [0]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn discovery_requires_every_live_output_and_no_more() {
    let one = words(b"PT3D", &[10, 11, 12, 13, 20, 21, 30, 31, 2, 1]);
    assert_eq!(one.len(), 88);
    let (mut c, _peer) = channel();
    assert!(c.discover(&one).is_err());
    c.outputs.pop();
    assert!(c.discover(&descriptor()).is_err());
    let mut stale = one.clone();
    stale[64] ^= 1;
    assert!(c.discover(&stale).is_err());
    c.discover(&one).unwrap();
    let ready = c.ready.unwrap();
    assert_eq!((ready.lanes.len(), ready.sites.len()), (1, 1));
}
