//! Independent wire checks.
use super::*;
use sophia_9p::Errno;
use sophia_9p_authority::driver::{
    Decision, DriverService, Grant, Outcome, Presented, Target, Window,
};
use sophia_protocol::{DeviceId, InputEventKind, Point, SeatId, SurfaceId};

const KEY: [u8; 16] = [16, 0, 1, 1, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn target() -> Target {
    Target {
        application: admission(1),
        surface: SurfaceId::new(1, 1),
    }
}
struct Scene;
impl Presented for Scene {
    fn keyboard(&self, _: SeatId) -> Option<Target> {
        Some(target())
    }
    fn protected(&self, t: Target, _: InputEventKind) -> bool {
        t != target()
    }
    fn pointer(
        &self,
        t: Target,
        r: &sophia_protocol::RoutedInputRequest,
        captured: bool,
    ) -> Option<Point> {
        let local = r.local_position;
        (t == target()
            && (captured || ((0.0..100.0).contains(&local.x) && (0.0..100.0).contains(&local.y))))
        .then_some(local)
    }
}

fn setup() -> (DriverService, Grant, Window, Window, UnixStream) {
    let mut s = DriverService::new(
        SeatId::from_raw(1),
        DeviceId::from_raw(99),
        1,
        2,
        Duration::from_secs(2),
    )
    .unwrap();
    s.set_active(true);
    let w = s.register(target()).unwrap();
    let mut other = Target {
        application: admission(2),
        surface: SurfaceId::new(2, 1),
    };
    other.application.namespace.id = NamespaceId::from_raw(4);
    let hidden = s.register(other).unwrap();
    let mut driver = admission(3);
    driver.namespace.id = NamespaceId::from_raw(5);
    let ns = target().application.namespace.id;
    let end = Instant::now() + Duration::from_secs(10);
    assert!(
        s.admit(driver, ns, end, UnixStream::pair().unwrap().1)
            .is_err()
    );
    s.allow(ns, true).unwrap();
    let (c, server) = UnixStream::pair().unwrap();
    let g = s.admit(driver, ns, end, server).unwrap();
    (s, g, w, hidden, c)
}

fn walk(fid: u32, new: u32, names: &[&str]) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(new.to_le_bytes());
    body.extend((names.len() as u16).to_le_bytes());
    for name in names {
        string(&mut body, name.as_bytes());
    }
    frame(110, &body)
}

fn io_request(kind: u8, fid: u32, count: u32, data: &[u8]) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend(count.to_le_bytes());
    body.extend(data);
    frame(kind, &body)
}

struct Peer {
    s: DriverService,
    c: UnixStream,
}
impl Peer {
    fn send(&mut self, request: &[u8]) {
        self.c.write_all(request).unwrap();
        self.s.turn().unwrap();
    }
    fn reply(&mut self) -> (u8, Vec<u8>) {
        self.s.turn().unwrap();
        let mut header = [0; 7];
        self.c.read_exact(&mut header).unwrap();
        let mut data = vec![0; u32::from_le_bytes(header[..4].try_into().unwrap()) as usize - 7];
        self.c.read_exact(&mut data).unwrap();
        (header[4], data)
    }
    fn ok(&mut self, request: &[u8]) -> Vec<u8> {
        self.send(request);
        let (kind, body) = self.reply();
        assert_eq!(kind, request[4] + 1, "reply {body:?}");
        body
    }
    fn err(&mut self, request: &[u8], e: Errno) {
        self.send(request);
        assert_eq!(self.reply(), (RLERROR, e.0.to_le_bytes().to_vec()));
    }
    fn open(&mut self, fid: u32, w: Window) {
        let paths = self.ok(&walk(0, fid, &["inject", &w.name(), "input"]));
        assert_eq!(&paths[..2], &3u16.to_le_bytes());
        self.ok(&tlopen(fid, 2));
    }
}

fn peer() -> (Peer, Window, Window) {
    let (s, _, w, hidden, c) = setup();
    c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut p = Peer { s, c };
    p.ok(&tversion());
    p.err(&tattach(0, b"", b"4", NOFID), Errno::EACCES);
    p.ok(&tattach(0, b"", b"", NOFID));
    p.err(&tattach(1, b"", b"", NOFID), Errno(16));
    p.open(2, w);
    (p, w, hidden)
}

#[test]
fn discovery_and_fids_never_reach_other_namespaces_or_replacements() {
    let (mut p, w, hidden) = peer();
    p.ok(&walk(0, 1, &["inject"]));
    for name in [
        hidden.name(),
        "0000000000000000".into(),
        "ffffffffffffffff".into(),
    ] {
        p.err(&walk(1, 3, &[&name]), Errno::ENOENT);
    }
    p.ok(&walk(1, 3, &[&w.name(), "input"]));
    p.err(&tlopen(3, 0), Errno::EACCES);
    p.ok(&tlopen(1, 0));
    let list = p.ok(&treaddir(1));
    assert_eq!(&list[28..], w.name().as_bytes());
    p.ok(&io_request(118, 2, 16, &KEY));
    p.s.retire(w);
    assert_ne!(w, p.s.register(target()).unwrap());
    p.err(&tgetattr(2), Errno::ESTALE);
    assert_eq!(p.s.commit_next(&Scene), None);
    assert_eq!(
        p.s.journal().1.next().unwrap().decision,
        Decision::Finished {
            sequence: 1,
            outcome: Outcome::TargetRetired
        }
    );
    p.ok(&tversion());
    p.err(&tattach(0, b"", b"", NOFID), Errno::ESTALE);
}

#[test]
fn one_cell_per_grant_clunk_does_not_cancel_or_transfer_it() {
    let (mut p, w, _) = peer();
    p.open(3, w);
    let write = io_request(118, 2, 16, &KEY);
    let read = io_request(116, 2, 16, &[]);
    for invalid in [&KEY[..15], &[0; 16], &[0; 17]] {
        p.err(
            &io_request(118, 2, invalid.len() as u32, invalid),
            Errno::EINVAL,
        );
    }
    p.ok(&write);
    p.err(&write, Errno::EAGAIN);
    p.err(&io_request(118, 3, 16, &KEY), Errno::EAGAIN);
    p.ok(&frame(120, &2u32.to_le_bytes()));
    p.open(2, w);
    p.err(&write, Errno::EAGAIN);
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::Applied));
    assert_eq!(p.ok(&read), [0; 4]);
    assert_eq!(p.ok(&io_request(116, 3, 16, &[])), [0; 4]);
    assert!(p.s.next_event(w).is_some());
    assert!(p.s.next_event(w).is_none());
    let mut up = KEY;
    up[3] = 0;
    p.ok(&io_request(118, 2, 16, &up));
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::Applied));
    p.err(&io_request(116, 2, 15, &[]), Errno::EINVAL);
    assert_eq!(p.ok(&io_request(116, 3, 16, &[])), [0; 4]);
    assert_eq!(
        p.ok(&read),
        [16, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(p.ok(&read), [0; 4]);
}

#[test]
fn competing_reads_flush_and_revoke() {
    let (mut p, w, _) = peer();
    let write = io_request(118, 2, 16, &KEY);
    let read = io_request(116, 2, 16, &[]);
    p.ok(&write);
    p.send(&read);
    let mut second = read.clone();
    second[5] = 2;
    p.send(&second);
    let mut flush = frame(108, &1u16.to_le_bytes());
    flush[5] = 3;
    p.ok(&flush);
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::Applied));
    assert_eq!(
        p.reply(),
        (
            117,
            vec![16, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
        )
    );
    assert_eq!(p.ok(&read), [0; 4]);
    p.ok(&frame(120, &2u32.to_le_bytes()));
    p.open(2, w);
    assert_eq!(p.ok(&read), [0; 4]);
    p.ok(&write);
    p.send(&read);
    p.s.allow(target().application.namespace.id, false).unwrap();
    assert_eq!(p.reply(), (RLERROR, ESTALE.to_le_bytes().to_vec()));
    assert_eq!(p.s.commit_next(&Scene), None);
    assert_eq!(
        p.s.journal().1.last().unwrap().decision,
        Decision::Finished {
            sequence: 2,
            outcome: Outcome::GrantEnded
        }
    );
}

#[test]
fn disconnect_between_submission_and_commit_cancels_and_releases() {
    let (mut p, w, _) = peer();
    let write = io_request(118, 2, 16, &KEY);
    p.ok(&write);
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::Applied));
    p.ok(&io_request(116, 2, 16, &[]));
    p.ok(&write);
    drop(p.c);
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::GrantEnded));
    assert!(matches!(
        p.s.next_event(w).unwrap().kind,
        InputEventKind::Key { pressed: true, .. }
    ));
    assert!(matches!(
        p.s.next_event(w).unwrap().kind,
        InputEventKind::Key { pressed: false, .. }
    ));
    assert!(p.s.next_event(w).is_none());
    p.s.turn().unwrap();
    assert_eq!(p.s.journal().1.count(), 2);
}

#[test]
fn inactivity_refuses_without_a_sequence_and_focus_return_cannot_restore_a_write() {
    let (mut p, w, _) = peer();
    let write = io_request(118, 2, 16, &KEY);
    p.s.set_active(false);
    p.err(&write, Errno::EACCES);
    p.s.set_active(true);
    p.ok(&write);
    p.s.focus_lost(w);
    assert_eq!(p.s.commit_next(&Scene), None);
    assert_eq!(
        p.ok(&io_request(116, 2, 16, &[])),
        [16, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0]
    );
    p.ok(&write);
    p.s.set_active(false);
    p.s.set_active(true);
    assert_eq!(p.s.commit_next(&Scene), None);
    assert!(p.s.next_event(w).is_none());
    let decisions: Vec<_> = p.s.journal().1.map(|j| j.decision).collect();
    assert_eq!(
        decisions,
        [
            Decision::Refused(Errno::EACCES),
            Decision::Finished {
                sequence: 1,
                outcome: Outcome::NotTargetable
            },
            Decision::Finished {
                sequence: 2,
                outcome: Outcome::EpochChanged
            },
        ]
    );
}
