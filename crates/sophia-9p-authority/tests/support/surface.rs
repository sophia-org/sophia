//! The witness side, framed here from the 9P2000.L specification.
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use sophia_9p_authority::{driver::Transition, surface::SurfaceService};
use sophia_protocol::InputEventKind;

const CREATE: u8 = 1;
const FOCUSED: u8 = 2;
const ACK: u8 = 3;
const INPUT: u8 = 4;
const END: u8 = 5;
const KEY: [u8; 16] = [16, 0, 1, 1, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const COLOR: [u8; 4] = [0x33, 0x22, 0x11, 0xff];
const RLERROR: u8 = 7;
const EINVAL: u32 = 22;

fn frame(kind: u8, tag: u16, body: &[u8]) -> Vec<u8> {
    let mut frame = ((body.len() + 7) as u32).to_le_bytes().to_vec();
    frame.push(kind);
    frame.extend(tag.to_le_bytes());
    frame.extend(body);
    frame
}

fn walk(new: u32, name: &str) -> Vec<u8> {
    let mut body = [0u32.to_le_bytes(), new.to_le_bytes()].concat();
    body.extend(1u16.to_le_bytes());
    body.extend((name.len() as u16).to_le_bytes());
    body.extend(name.as_bytes());
    frame(110, 1, &body)
}

fn attach(fid: u32, aname: &[u8]) -> Vec<u8> {
    let mut body = [fid.to_le_bytes(), u32::MAX.to_le_bytes()].concat();
    body.extend([0, 0]);
    body.extend((aname.len() as u16).to_le_bytes());
    body.extend(aname);
    body.extend(0u32.to_le_bytes());
    frame(104, 1, &body)
}

fn io_request(kind: u8, offset: u64, count: u32, data: &[u8]) -> Vec<u8> {
    let mut body = 1u32.to_le_bytes().to_vec();
    body.extend(offset.to_le_bytes());
    body.extend(count.to_le_bytes());
    body.extend(data);
    frame(kind, 1, &body)
}

fn read() -> Vec<u8> {
    io_request(116, 0, 24, &[])
}

fn write(record: &[u8]) -> Vec<u8> {
    io_request(118, 0, record.len() as u32, record)
}

fn record(kind: u8, slot: u8, serial: u32, payload: &[u8]) -> Vec<u8> {
    let mut record = vec![kind, slot, 0, 0];
    record.extend(serial.to_le_bytes());
    record.extend(payload);
    record.resize(24, 0);
    record
}

fn key() -> Transition {
    Transition::decode(&KEY).unwrap()
}

struct Witness {
    s: SurfaceService,
    c: UnixStream,
}

impl Witness {
    fn send(&mut self, request: &[u8]) {
        self.c.write_all(request).unwrap();
        self.s.turn().unwrap();
    }

    fn reply(&mut self) -> (u8, Vec<u8>) {
        self.s.turn().unwrap();
        let mut header = [0; 7];
        self.c.read_exact(&mut header).unwrap();
        let mut body = vec![0; u32::from_le_bytes(header[..4].try_into().unwrap()) as usize - 7];
        self.c.read_exact(&mut body).unwrap();
        (header[4], body)
    }

    fn ok(&mut self, request: &[u8]) -> Vec<u8> {
        self.send(request);
        let (kind, body) = self.reply();
        assert_eq!(kind, request[4] + 1, "reply {body:?}");
        body
    }

    fn err(&mut self, request: &[u8], errno: u32) {
        self.send(request);
        assert_eq!(self.reply(), (RLERROR, errno.to_le_bytes().to_vec()));
    }

    fn refused(&mut self, record: &[u8]) {
        self.err(&write(record), EINVAL);
    }

    /// The one outstanding record, without the Rread count.
    fn event(&mut self) -> Vec<u8> {
        self.ok(&read())[4..].to_vec()
    }

    fn ack(&mut self, slot: u8, serial: u32) {
        self.ok(&write(&record(ACK, slot, serial, &[])));
    }

    /// Create a slot and acknowledge its focus under the given serial.
    fn present(&mut self, slot: u8, serial: u32) {
        self.ok(&write(&record(CREATE, slot, 0, &COLOR)));
        assert_eq!(self.s.take_create(), Some((slot, 0xff11_2233)));
        assert_eq!(self.s.take_create(), None);
        self.s.focused(slot, 640, 480).unwrap();
        let mut size = 640u32.to_le_bytes().to_vec();
        size.extend(480u32.to_le_bytes());
        assert_eq!(self.event(), record(FOCUSED, slot, serial, &size));
        self.ack(slot, serial);
    }
}

fn witness() -> Witness {
    let (c, server) = UnixStream::pair().unwrap();
    c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut w = Witness {
        s: SurfaceService::new(server, super::admission(7)).unwrap(),
        c,
    };
    let mut version = 8192u32.to_le_bytes().to_vec();
    version.extend(b"\x08\x009P2000.L");
    assert_eq!(
        &w.ok(&frame(100, u16::MAX, &version))[..4],
        &8192u32.to_le_bytes()
    );
    w.err(&attach(0, b"x"), 13);
    w.ok(&attach(0, b""));
    w.err(&attach(2, b""), 16);
    w.err(&walk(1, "surface-v2"), 2);
    w.ok(&walk(1, "surface-v1"));
    w.err(&frame(12, 1, &[1, 0, 0, 0, 0, 0, 0, 0]), 13);
    w.ok(&frame(12, 1, &[1, 0, 0, 0, 2, 0, 0, 0]));
    w
}

#[test]
fn native_frontend_rejects_other_admissions_and_loses_identity_on_reset() {
    use sophia_9p_authority::{driver::Target, surface::SurfaceFrontend};
    use sophia_protocol::{AuthorityClientId, Rect, SurfaceId};
    let (client, server) = UnixStream::pair().unwrap();
    let mut frontend =
        SurfaceFrontend::new(server, AuthorityClientId::from_raw(8), super::admission(7)).unwrap();
    let target = Target {
        application: super::admission(9),
        surface: SurfaceId::new(1, 1),
    };
    assert!(
        frontend
            .presented(
                target,
                Rect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 2
                }
            )
            .is_err()
    );
    drop(client);
    assert!((0..3).any(|_| frontend.turn().is_err()));
    let mut w = witness();
    let mut version = 8192u32.to_le_bytes().to_vec();
    version.extend(b"\x08\x009P2000.L");
    w.c.write_all(&frame(100, u16::MAX, &version)).unwrap();
    assert!((0..3).any(|_| w.s.turn().is_err()));
}

#[test]
fn both_slots_input_and_end_are_each_acknowledged_in_order() {
    let mut w = witness();
    w.present(1, 1);
    assert!(!w.s.ready());
    w.present(2, 2);
    assert!(w.s.ready());

    w.s.input(key()).unwrap();
    assert!(!w.s.ready());
    assert!(w.s.input(key()).is_err());
    assert!(w.s.end().is_err());
    let input = record(INPUT, 2, 3, &KEY);
    assert_eq!(w.event(), input);
    // Unacknowledged, the same record is read again.
    assert_eq!(w.event(), input);
    w.ack(2, 3);
    assert!(w.s.ready());

    w.s.end().unwrap();
    assert!(!w.s.ready());
    assert_eq!(w.event(), record(END, 2, 4, &[]));
    assert!(!w.s.finished());
    w.ack(2, 4);
    assert!(w.s.finished() && !w.s.ready());
    assert!(w.s.input(key()).is_err() && w.s.end().is_err());
    drop(w.c);
    for _ in 0..3 {
        w.s.turn().unwrap();
    }
}

#[test]
fn malformed_and_out_of_order_records_are_refused() {
    let mut w = witness();
    let create = record(CREATE, 1, 0, &COLOR);
    assert!(w.s.focused(1, 1, 1).is_err());
    w.refused(&create[..23]);
    w.refused(&[create.as_slice(), &[0]].concat());
    w.refused(&record(CREATE, 2, 0, &COLOR));
    w.refused(&record(CREATE, 0, 0, &COLOR));
    w.refused(&record(CREATE, 1, 1, &COLOR));
    w.refused(&record(CREATE, 1, 0, &[0x33, 0x22, 0x11, 0]));
    w.refused(&record(CREATE, 1, 0, &[0x33, 0x22, 0x11, 0xff, 1]));
    w.refused(&record(ACK, 1, 0, &[]));
    w.refused(&record(FOCUSED, 1, 0, &[]));
    w.refused(&record(6, 1, 0, &[]));
    let mut reserved = create.clone();
    reserved[3] = 1;
    w.refused(&reserved);
    w.err(&io_request(118, 24, 24, &create), EINVAL);
    w.err(&io_request(116, 0, 16, &[]), EINVAL);
    w.err(&io_request(116, 24, 24, &[]), EINVAL);
    assert_eq!(w.s.take_create(), None);

    w.ok(&write(&create));
    w.refused(&create);
    w.refused(&record(CREATE, 2, 0, &COLOR));
    assert!(w.s.focused(2, 1, 1).is_err());
    assert!(w.s.focused(1, 0, 1).is_err() && w.s.focused(1, 1, 0).is_err());
    w.s.focused(1, 1, 1).unwrap();
    assert!(w.s.focused(1, 1, 1).is_err());
    // Not yet read, so not yet acknowledgeable.
    w.refused(&record(ACK, 1, 1, &[]));
    w.event();
    w.refused(&record(CREATE, 2, 0, &COLOR));
    w.refused(&record(ACK, 1, 2, &[]));
    w.refused(&record(ACK, 2, 1, &[]));
    w.refused(&record(ACK, 1, 1, &[1]));
    assert!(w.s.input(key()).is_err() && w.s.end().is_err());
    w.ack(1, 1);
    w.refused(&record(ACK, 1, 1, &[]));
    assert!(w.s.focused(1, 1, 1).is_err());
    assert!(!w.s.ready() && !w.s.finished());
}

#[test]
fn input_is_exactly_the_driver_request_body_and_never_a_repeat() {
    let mut w = witness();
    w.present(1, 1);
    w.present(2, 2);
    let mut repeat = key();
    repeat.repeat = true;
    assert!(w.s.input(repeat).is_err());
    let mut wheel = key();
    wheel.kind = InputEventKind::PointerButton {
        button: 1,
        pressed: true,
    };
    assert!(w.s.input(wheel).is_err());
    assert!(w.s.ready());
    let motion = [16, 0, 3, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0];
    w.s.input(Transition::decode(&motion).unwrap()).unwrap();
    assert_eq!(w.event(), record(INPUT, 2, 3, &motion));
}

#[test]
fn a_waiting_read_is_flushable_and_the_event_stays_owed() {
    let mut w = witness();
    w.ok(&write(&record(CREATE, 1, 0, &COLOR)));
    w.send(&read());
    w.send(&frame(108, 2, &[1, 0]));
    assert_eq!(w.reply().0, 109);
    w.s.focused(1, 2, 3).unwrap();
    assert_eq!(w.event(), record(FOCUSED, 1, 1, &[2, 0, 0, 0, 3]));
}

#[test]
fn loss_before_the_end_is_acknowledged_fails_the_turn() {
    let mut w = witness();
    w.present(1, 1);
    w.present(2, 2);
    w.s.end().unwrap();
    w.event();
    drop(w.c);
    assert!((0..3).any(|_| w.s.turn().is_err()));
}

#[test]
fn an_event_left_unacknowledged_past_its_deadline_fails_the_turn() {
    let mut w = witness();
    w.ok(&write(&record(CREATE, 1, 0, &COLOR)));
    w.s.focused(1, 1, 1).unwrap();
    w.event();
    w.s.turn().unwrap();
    std::thread::sleep(Duration::from_secs(2));
    w.c.write_all(&write(&record(ACK, 1, 1, &[]))).unwrap();
    assert_eq!(w.s.turn().unwrap_err().kind(), io::ErrorKind::TimedOut);
}
