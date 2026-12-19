//! A scripted peer frames the base 9P replies without the server or its codec.
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_text_client::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const BOUND: Duration = Duration::from_secs(5);

fn exchange(s: &mut UnixStream, kind: u8, response: impl FnOnce(&[u8]) -> Vec<u8>) {
    let mut header = [0; 7];
    s.read_exact(&mut header).unwrap();
    assert_eq!(header[4], kind);
    let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((7..=8192).contains(&size));
    let mut body = vec![0; size - 7];
    s.read_exact(&mut body).unwrap();
    let reply = response(&body);
    header[..4].copy_from_slice(&((reply.len() + 7) as u32).to_le_bytes());
    header[4] += 1;
    s.write_all(&header).unwrap();
    s.write_all(&reply).unwrap();
}
fn write(s: &mut UnixStream, check: impl FnOnce(Record)) {
    exchange(s, 118, |body| {
        assert_eq!(&body[4..12], &[0; 8]);
        check(Record::decode(&body[16..]).unwrap());
        body[12..16].to_vec()
    })
}
fn send(s: &mut UnixStream, rec: Record) {
    exchange(s, 116, |body| {
        assert_eq!(u32::from_le_bytes(body[12..16].try_into().unwrap()), 828);
        let v = rec.encode().unwrap();
        let mut bytes = (v.len() as u32).to_le_bytes().to_vec();
        bytes.extend(v);
        bytes
    })
}
fn session(
    role: Role,
    flags: u16,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
    test: impl FnOnce(&mut Client),
) {
    let (mut server, client) = UnixStream::pair().unwrap();
    server.set_read_timeout(Some(BOUND)).unwrap();
    server.set_write_timeout(Some(BOUND)).unwrap();
    let host = std::thread::spawn(move || {
        exchange(&mut server, 100, |body| body.to_vec());
        exchange(&mut server, 104, |_| {
            let mut q = vec![0; 13];
            q[0] = 0x80;
            q
        });
        exchange(&mut server, 110, |body| {
            assert_eq!(&body[12..], role.file());
            let mut w = vec![0; 15];
            w[0] = 1;
            w[7] = 1;
            w
        });
        exchange(&mut server, 12, |body| {
            assert_eq!(&body[4..], &2u32.to_le_bytes());
            let mut w = vec![0; 17];
            w[5] = 1;
            w
        });
        write(&mut server, |request| {
            assert_eq!(request.kind, Kind::Bind);
            assert_eq!(request.flags, flags)
        });
        script(&mut server);
        assert_eq!(server.read(&mut [0; 1]).unwrap(), 0);
    });
    let mut wire = Pipeline::over(
        client,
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
    let mut c = Client::start(wire, root, role, flags).unwrap();
    test(&mut c);
    drop(c);
    host.join().unwrap();
}
fn next(c: &mut Client) -> Result<Record, Error> {
    let deadline = Instant::now() + BOUND;
    loop {
        if let Some(e) = c.poll()? {
            return Ok(e.clone());
        }
        assert!(Instant::now() < deadline, "no text event");
        c.wait_for_io(Duration::from_millis(50))?;
    }
}
fn record(kind: Kind, r: u64) -> Record {
    Record::new(
        kind,
        Identity {
            lease: 42,
            event: r,
            revision: r,
        },
    )
}
fn focus(flags: u16) -> Record {
    let mut event = record(Kind::Focus, 1);
    event.flags = flags;
    event
}

#[test]
fn editing_requires_the_negotiated_lease_and_exact_ack() {
    session(
        Role::Editor,
        5,
        |s| {
            send(s, focus(5));
            write(s, |v| {
                assert_eq!(v.context, "é");
                assert_eq!(v.selection.cursor, 2);
            });
            let mut edit = record(Kind::Commit, 2);
            edit.text = "été".into();
            edit.selection.cursor = 2;
            edit.flags = REPLACE;
            send(s, edit);
            write(s, |v| assert_eq!(v, record(Kind::Ack, 2)));
            let mut end = record(Kind::End, 3);
            end.code = 2;
            send(s, end);
        },
        |c| {
            assert_eq!(next(c).unwrap(), focus(5));
            assert!(c.io_interest().unwrap().immediate);
            assert_eq!(c.answer(&record(Kind::Ack, 2)), Err(Error::Invalid));
            let mut ack = record(Kind::Ack, 1);
            ack.context = "é".into();
            ack.selection.cursor = 2;
            c.answer(&ack).unwrap();
            let commit = next(c).unwrap();
            assert!(commit.selection.fits(&ack.context));
            ack.context
                .replace_range(0..usize::from(commit.selection.cursor), &commit.text);
            assert_eq!(ack.context, "été");
            c.answer(&record(Kind::Ack, 2)).unwrap();
            assert_eq!(next(c).unwrap().kind, Kind::End);
            assert_eq!(c.answer(&record(Kind::Ack, 3)), Err(Error::Invalid));
            assert_eq!(c.poll(), Err(Error::Closed));
        },
    )
}

#[test]
fn method_gets_one_reply_and_must_respect_the_supplied_context() {
    session(
        Role::Method,
        5,
        |s| {
            let mut e = record(Kind::Compose, 7);
            e.text = "a".into();
            e.context = "中".into();
            send(s, e);
            write(s, |v| assert_eq!(v, record(Kind::Cancel, 7)));
            send(s, focus(5));
        },
        |c| {
            let event = next(c).unwrap();
            assert_eq!(event.kind, Kind::Compose);
            let mut reply = record(Kind::Commit, 7);
            reply.text = "a".into();
            reply.flags = REPLACE;
            reply.selection.cursor = 2;
            assert_eq!(c.answer(&reply), Err(Error::Invalid));
            let cancel = record(Kind::Cancel, 7);
            c.answer(&cancel).unwrap();
            assert_eq!(c.answer(&cancel), Err(Error::Invalid));
            assert_eq!(next(c), Err(Error::Protocol));
        },
    );
}

#[test]
fn editor_refuses_an_ungranted_key_or_a_changed_focus() {
    let mut key = record(Kind::Key, 2);
    key.device = 2;
    key.keycode = 17;
    key.code = 1;
    let mut other = record(Kind::Cancel, 2);
    other.id.lease += 1;
    let mut old_end = record(Kind::End, 1);
    old_end.code = 1;
    let mut preedit = record(Kind::Preedit, 2);
    preedit.text = "x".into();
    for invalid in [
        key,
        other,
        old_end,
        preedit,
        record(Kind::Cancel, 1),
        record(Kind::Cancel, 3),
        focus(5),
    ] {
        session(
            Role::Editor,
            TEXT,
            move |s| {
                send(s, focus(TEXT));
                write(s, |_| {});
                send(s, invalid);
            },
            |c| {
                assert_eq!(next(c).unwrap(), focus(TEXT));
                let mut ack = record(Kind::Ack, 1);
                ack.context = "private".into();
                assert_eq!(c.answer(&ack), Err(Error::Invalid));
                ack.context.clear();
                c.answer(&ack).unwrap();
                assert_eq!(next(c), Err(Error::Protocol));
                assert_eq!(next(c), Err(Error::Closed));
            },
        );
    }
}
