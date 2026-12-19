#[path = "support/reply.rs"]
mod reply;
use reply::exchange;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_records::Errno;
use sophia_portal_client::notification::*;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const BOUND: Duration = Duration::from_secs(4);
const ID: Identity = Identity {
    grant: 18,
    number: 77,
    generation: 1,
};

fn item(id: Identity) -> Publication {
    Publication {
        id,
        notice: Notice {
            urgency: 2,
            summary: "First".into(),
            body: String::new(),
            actions: vec!["Later".into(), "Show".into()],
        },
    }
}

fn header(magic: &[u8], code: u16, index: u16, n: u64, g: u64) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend(code.to_le_bytes());
    bytes.extend(index.to_le_bytes());
    for word in [18, n, g] {
        bytes.extend(word.to_le_bytes());
    }
    bytes
}

fn strings(bytes: &mut Vec<u8>) {
    for label in ["First", "", "Later", "Show"] {
        bytes.extend((label.len() as u16).to_le_bytes());
        bytes.extend(label.as_bytes());
    }
}

fn display(ticket: u64, ms: u32) -> Vec<u8> {
    let mut bytes = header(b"SND1", 2, 2, ticket, 1);
    bytes.extend(42u64.to_le_bytes());
    bytes.extend(ms.to_le_bytes());
    bytes.extend([0; 4]);
    strings(&mut bytes);
    bytes
}

#[test]
fn headers_strings_and_outcomes_have_one_exact_encoding() {
    let mut publication = header(b"SNN1", 2, 2, 77, 1);
    strings(&mut publication);
    assert_eq!(item(ID).encode().unwrap(), publication);
    assert_eq!(Publication::decode(&publication), Ok(item(ID)));
    for i in 0..publication.len() {
        assert!(Publication::decode(&publication[..i]).is_err());
    }
    for (pos, value) in [
        (0, 0),
        (4, 0),
        (4, 4),
        (6, 5),
        (8, 0),
        (16, 0),
        (24, 0),
        (32, 129),
        (34, 0xff),
        (34, 0),
    ] {
        let mut bytes = publication.clone();
        bytes[pos] = value;
        assert!(Publication::decode(&bytes).is_err());
    }
    publication.push(0);
    assert!(Publication::decode(&publication).is_err());
    let mut bytes = display(71, 10000);
    let d = Display::decode(&bytes).unwrap();
    assert_eq!(d.notice, item(ID).notice);
    assert_eq!(d.encode().unwrap(), bytes);
    assert_eq!(d.target(2), Ok((570, 18, 2)));
    assert_eq!(d.target(DISMISS), Ok((573, 18, 5)));
    for i in [0, 3, 4, 6, u16::MAX] {
        assert!(d.target(i).is_err());
    }
    for i in 0..bytes.len() {
        assert!(Display::decode(&bytes[..i]).is_err());
    }
    for (pos, value) in [
        (0, 0),
        (4, 4),
        (6, 5),
        (8, 0),
        (16, 0),
        (23, 32),
        (24, 0),
        (32, 0),
        (40, 17),
        (44, 1),
        (50, 0x80),
    ] {
        let mut changed = bytes.clone();
        changed[pos] = value;
        assert!(Display::decode(&changed).is_err(), "{pos}");
    }
    assert!(Display::decode(&display(1, 0)).is_err());
    bytes.push(0);
    assert!(Display::decode(&bytes).is_err());
    for (code, index, outcome) in [
        (1, 2, Outcome::Activated(2)),
        (2, 0, Outcome::Dismissed),
        (3, 0, Outcome::Expired),
        (4, 0, Outcome::Refused),
    ] {
        let mut result = header(b"SNR1", code, index, 77, 1);
        assert_eq!(outcome.encode(ID).unwrap().as_slice(), result);
        assert_eq!(Outcome::decode(&result, ID, 2), Ok(outcome));
        assert!(Outcome::decode(&result, Identity { number: 78, ..ID }, 2).is_err());
        assert!(
            Outcome::decode(
                &result,
                Identity {
                    generation: 2,
                    ..ID
                },
                2
            )
            .is_err()
        );
        assert!(Outcome::decode(&result, Identity { grant: 17, ..ID }, 2).is_err());
        result.push(0);
        assert!(Outcome::decode(&result, ID, 2).is_err());
    }
    for (code, index) in [(0, 0), (1, 0), (1, 3), (2, 1), (3, 2), (4, 1), (5, 0)] {
        assert!(Outcome::decode(&header(b"SNR1", code, index, 77, 1), ID, 2).is_err());
    }
}

#[test]
fn text_limits_are_byte_counts_and_controls_never_reach_a_presenter() {
    let mut p = item(ID);
    p.notice.summary = "é".repeat(64);
    p.notice.body = "é".repeat(512);
    p.notice.actions = vec!["é".repeat(32); 4];
    assert_eq!(Publication::decode(&p.encode().unwrap()).unwrap(), p);
    for i in 0..6 {
        let mut over = p.clone();
        match i {
            0 => over.notice.summary.push('!'),
            1 => over.notice.body.push('!'),
            2 => over.notice.actions[0].push('!'),
            3 => over.notice.actions.push("fifth".into()),
            4 => over.notice.actions[0].clear(),
            _ => over.notice.summary.clear(),
        }
        assert!(over.encode().is_err())
    }
    for c in [
        '\0',
        '\n',
        '\u{7f}',
        '\u{85}',
        '\u{ad}',
        '\u{600}',
        '\u{61c}',
        '\u{6dd}',
        '\u{70f}',
        '\u{890}',
        '\u{8e2}',
        '\u{180e}',
        '\u{200b}',
        '\u{2028}',
        '\u{2029}',
        '\u{202e}',
        '\u{2066}',
        '\u{2069}',
        '\u{feff}',
        '\u{fffb}',
        '\u{110bd}',
        '\u{110cd}',
        '\u{1343f}',
        '\u{1bca3}',
        '\u{1d17a}',
        '\u{e0001}',
        '\u{e007f}',
    ] {
        for field in 0..3 {
            let mut hostile = item(ID);
            match field {
                0 => hostile.notice.summary.push(c),
                1 => hostile.notice.body.push(c),
                _ => hostile.notice.actions[1].push(c),
            }
            assert!(hostile.encode().is_err(), "{c:?}");
        }
    }
}

fn peer(
    role: Role,
    iounit: u32,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
    test: impl FnOnce(&mut Client, Instant),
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
        exchange(&mut s, 110, 111, |b| {
            assert_eq!(
                &b[12..],
                if role == Role::Sender {
                    b"notify-v1".as_slice()
                } else {
                    b"notices-v1"
                }
            );
            let mut q = vec![0; 15];
            q[0] = 1;
            q[7] = 8;
            q
        });
        exchange(&mut s, 12, 13, |b| {
            let flags: u32 = if role == Role::Sender { 2 } else { 0 };
            assert_eq!(&b[4..], &flags.to_le_bytes());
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
            msize: 4096,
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
    let now = Instant::now();
    let mut client = Client::start(wire, root, role, 18, now, now + BOUND).unwrap();
    test(&mut client, now);
    drop(client);
    host.join().unwrap();
}
fn next(c: &mut Client, now: Instant) -> Result<Status, Error> {
    let until = Instant::now() + BOUND;
    loop {
        let result = c.poll(now);
        if result != Ok(Status::Waiting) {
            return result;
        }
        assert!(Instant::now() < until);
        std::thread::yield_now()
    }
}
fn send(s: &mut UnixStream, bytes: Vec<u8>) {
    exchange(s, 116, 117, |b| {
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[12..], &1536u32.to_le_bytes());
        let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
        out.extend(bytes);
        out
    });
}
fn write(s: &mut UnixStream, generation: u64, short: bool) {
    exchange(s, 118, 119, |b| {
        let mut bytes = header(b"SNN1", 2, 2, 77, generation);
        strings(&mut bytes);
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(&b[16..], bytes);
        ((bytes.len() as u32) - u32::from(short))
            .to_le_bytes()
            .to_vec()
    });
}
fn idle(s: &mut UnixStream) {
    exchange(s, 116, 7, |_| 11_u32.to_le_bytes().to_vec());
}

#[test]
fn only_the_senders_current_generation_can_settle() {
    for generation in [1, 2] {
        peer(
            Role::Sender,
            1536,
            move |s| {
                write(s, 1, false);
                idle(s);
                write(s, 2, false);
                send(s, header(b"SNR1", 1, 2, 77, generation));
            },
            |c, t| {
                assert_eq!(next(c, t), Ok(Status::Ready));
                assert_eq!(c.request(t), Err(Error::Invalid));
                assert_eq!(
                    c.publish(
                        &item(Identity {
                            generation: 2,
                            ..ID
                        }),
                        t
                    ),
                    Err(Error::Invalid)
                );
                c.publish(&item(ID), t).unwrap();
                assert_eq!(c.request(t), Err(Error::Invalid));
                assert_eq!(next(c, t), Ok(Status::Published));
                c.request(t).unwrap();
                assert_eq!(next(c, t), Ok(Status::Idle));
                for id in [
                    ID,
                    Identity {
                        number: 76,
                        generation: 2,
                        ..ID
                    },
                    Identity {
                        generation: 3,
                        ..ID
                    },
                    Identity {
                        grant: 19,
                        generation: 2,
                        ..ID
                    },
                ] {
                    assert_eq!(c.publish(&item(id), t), Err(Error::Invalid));
                }
                c.publish(
                    &item(Identity {
                        generation: 2,
                        ..ID
                    }),
                    t,
                )
                .unwrap();
                assert_eq!(next(c, t), Ok(Status::Published));
                c.request(t).unwrap();
                assert_eq!(
                    next(c, t),
                    if generation == 1 {
                        Err(Error::Protocol)
                    } else {
                        Ok(Status::Result(Outcome::Activated(2)))
                    }
                );
                assert_eq!(c.request(t), Err(Error::Closed));
            },
        );
    }
}

#[test]
fn sender_failure_is_terminal_and_a_late_queued_write_never_leaves() {
    for fault in ["iounit", "short", "late", "clock", "stale"] {
        peer(
            Role::Sender,
            if fault == "iounit" { 1535 } else { 0 },
            move |s| match fault {
                "short" => write(s, 1, true),
                "stale" => exchange(s, 118, 7, |_| 116_u32.to_le_bytes().to_vec()),
                _ => (),
            },
            |c, t| {
                if fault == "iounit" {
                    assert_eq!(next(c, t), Err(Error::Protocol));
                    return;
                }
                assert_eq!(next(c, t), Ok(Status::Ready));
                c.publish(&item(ID), t).unwrap();
                match fault {
                    "late" => assert_eq!(c.poll(t + BOUND), Err(Error::Deadline)),
                    "clock" => assert_eq!(c.poll(t - Duration::from_millis(1)), Err(Error::Clock)),
                    "stale" => assert_eq!(next(c, t), Err(Error::Remote(Errno(116)))),
                    _ => assert_eq!(next(c, t), Err(Error::Protocol)),
                }
                assert_eq!(c.poll(t), Err(Error::Closed));
            },
        );
    }
}

#[test]
fn tickets_cannot_change_or_return_after_withdrawal() {
    for cut in [
        "source",
        "generation",
        "body",
        "grant",
        "older",
        "withdrawn",
        "new",
    ] {
        peer(
            Role::Presenter,
            1536,
            move |s| {
                send(s, display(71, 500));
                if cut == "withdrawn" {
                    idle(s);
                }
                let mut b = display(71, 1000);
                match cut {
                    "source" => b[32] = 43,
                    "generation" => b[24] = 2,
                    "body" => b[50] = b'D',
                    "grant" => b[8] = 12,
                    "older" => b[16] = 70,
                    "new" => b[16] = 72,
                    _ => (),
                }
                send(s, b);
            },
            |c, t| {
                assert_eq!(next(c, t), Ok(Status::Ready));
                assert_eq!(c.publish(&item(ID), t), Err(Error::Invalid));
                c.request(t).unwrap();
                assert_eq!(next(c, t), Ok(Status::Display));
                assert_eq!(c.display(t).unwrap().ticket, 71);
                if cut == "withdrawn" {
                    c.request(t).unwrap();
                    assert_eq!(next(c, t), Ok(Status::Idle));
                    assert!(c.display(t).is_none());
                }
                c.request(t).unwrap();
                if cut == "new" {
                    assert_eq!(next(c, t), Ok(Status::Display));
                    assert_eq!(c.display(t).unwrap().ticket, 72);
                } else if cut == "withdrawn" {
                    assert_eq!(next(c, t), Ok(Status::Idle));
                    assert!(c.display(t).is_none());
                } else {
                    assert_eq!(next(c, t), Err(Error::Protocol));
                    assert!(c.display(t).is_none());
                }
            },
        );
    }
}

#[test]
fn display_lifetime_starts_at_read_and_never_restarts() {
    let ms = Duration::from_millis;
    for late in [false, true] {
        peer(
            Role::Presenter,
            0,
            move |s| {
                send(s, display(1, 100));
                if !late {
                    send(s, display(1, 9999));
                }
            },
            |c, t| {
                assert_eq!(next(c, t), Ok(Status::Ready));
                c.request(t).unwrap();
                if late {
                    assert_eq!(next(c, t + ms(100)), Ok(Status::Idle));
                    assert!(c.display(t + ms(100)).is_none());
                    return;
                }
                assert_eq!(next(c, t + ms(30)), Ok(Status::Display));
                assert_eq!(c.deadline(), t + ms(100));
                c.request(t + ms(50)).unwrap();
                assert_eq!(next(c, t + ms(90)), Ok(Status::Display));
                assert!(c.display(t + ms(99)).is_some());
                assert!(c.display(t + ms(100)).is_none());
                assert_eq!(c.deadline(), t + BOUND);
                assert!(c.display(t + ms(99)).is_none());
                assert_eq!(c.request(t + ms(101)), Err(Error::Closed));
            },
        );
    }
}

#[test]
fn reading_the_display_advances_the_clock_and_cannot_reverse_expiry() {
    for expire in [false, true] {
        peer(
            Role::Presenter,
            0,
            move |s| {
                send(s, display(1, 100));
                if expire {
                    send(s, display(1, 9999));
                    send(s, display(2, 500));
                }
            },
            |c, t| {
                assert_eq!(next(c, t), Ok(Status::Ready));
                c.request(t).unwrap();
                assert_eq!(next(c, t), Ok(Status::Display));
                let later = t + Duration::from_millis(99);
                assert!(c.display(later).is_some());
                if expire {
                    c.request(later).unwrap();
                    let end = t + Duration::from_millis(100);
                    assert!(c.display(end).is_none());
                    assert_eq!(next(c, end), Ok(Status::Idle));
                    assert!(c.display(end).is_none());
                    c.request(end).unwrap();
                    assert_eq!(next(c, end), Ok(Status::Display));
                    assert_eq!(c.display(end).unwrap().ticket, 2);
                } else {
                    assert!(c.display(t).is_none());
                    assert_eq!(c.poll(later), Err(Error::Closed));
                }
            },
        );
    }
}
