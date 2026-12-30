//! Private Linux pilot. The guest supplies the grants and display reader.
//! No peer receives a mapping. Only the guest owner can arm or drain a slot.
mod device;
mod launch;
mod peer;

use device::*;
use peer::Peer;
use sophia_protocol::{Rect, Size, SurfaceId, pixel_ring::RingRefusedReason};
use sophia_runtime::{
    EngineInstance, WindowImageLayout, WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{Failure, Grant, MAX_TURN, Offer, Receiver, Scope, Step, Target, Writer},
};
use std::{
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

// 4 KiB pages on the pinned guest. This prices slot occupancy only.
// The fixed pool and the six creation attempts survive to guest shutdown.
const Q: u64 = MAX_TURN as u64 + 4096;
const IMAGE: u64 = 1920 * 512 * 4 + 4096;
const WINDOW: u64 = 2 * IMAGE + Q;
const PANEL: u64 = 2 * (2560 * 24 * 4 + 4096) + Q;
const CAP: u64 = MAX_TURN as u64;
const LIMIT: Duration = Duration::from_secs(2);

fn check(budget: &ImageBudget, expected: u64) {
    budget.check_disposals();
    assert_eq!(budget.take_disposal_fault(), None);
    assert_eq!(budget.used(), expected);
}

fn grant(key: Key) -> Grant {
    let s = SurfaceId::new(3, 1);
    let (target, w, h) = if key.0 == 0 {
        (Target::Window(s), 1920, 512)
    } else {
        (Target::Component(s), 2560, 24)
    };
    Grant {
        scope: Scope {
            connection: key.1,
            grant: key.1,
            channel: key.1,
            target,
        },
        max_width: w,
        max_height: h,
        capacity: (w * h * 4) as usize,
        queue_bytes: Q,
    }
}

fn receiver(key: Key, cursor: Cursor, budget: &ImageBudget) -> Result<Receiver<Slot>, Failure> {
    let input = Slot(key, cursor);
    if key.0 == 0 {
        Receiver::resident_window(input, grant(key), budget, || {})
    } else {
        Receiver::resident(input, grant(key), budget, || {})
    }
}

fn verify(image: &WindowImageRef, epoch: u64, frame: u64) {
    for (i, p) in image.bytes().chunks_exact(4).enumerate() {
        let c = (i as u64 + 4 + frame * 19 + epoch) as u8;
        assert_eq!(p, [c, c, c, 255]);
    }
}

struct Lane {
    key: Key,
    scope: Scope,
    rx: Receiver<Slot>,
    cursor: Cursor,
    writer: Writer,
    peer: Peer,
}

impl Lane {
    fn start(key: Key, budget: &ImageBudget, alias: bool) -> (Self, Option<(Writer, OwnedFd)>) {
        let cursor = Cursor::default();
        let mut rx = receiver(key, cursor.clone(), budget).expect("resident pair");
        check(budget, if key.0 == 0 { WINDOW } else { PANEL });
        let writer = rx.before_writer_handoff(if alias { 2 } else { 1 }).unwrap();
        let fd = key.create();
        cursor.set(0, 0);
        let copy = alias.then(|| (writer.before_copy().unwrap(), fd.try_clone().unwrap()));
        assert!(writer.before_copy().is_none());
        let mut peer = Peer::launch(key, fd);
        peer.bind();
        (
            Self {
                key,
                scope: grant(key).scope,
                rx,
                cursor,
                writer,
                peer,
            },
            copy,
        )
    }
    fn arm(&mut self, frame: u64, hold: bool) -> (Instant, u64) {
        let g = grant(self.key);
        let (width, height) = (g.max_width, g.max_height);
        let repair = self.key.0 == 1 && frame > 1;
        let now = Instant::now();
        let deadline = now + LIMIT;
        let offer = Offer {
            layout: WindowImageLayout {
                frame,
                size: Size { width, height },
                stride: width as u32 * 4,
                format: 1,
            },
            damage: Rect {
                x: if repair {
                    if frame == 3 { 510 } else { 10 }
                } else {
                    0
                },
                y: 0,
                width: if repair { 500 } else { width },
                height,
            },
            deadline,
        };
        let request = self.rx.begin(self.scope, offer, now).unwrap();
        if repair && frame > 2 {
            assert_eq!(
                request.area,
                Rect {
                    x: 10,
                    y: 0,
                    width: 1000,
                    height: 24
                }
            );
            assert_eq!(request.bytes, 96000);
        } else {
            assert_eq!(request.bytes, g.capacity);
        }
        let bytes = request.bytes as u64;
        self.cursor.set(frame, 0);
        assert_eq!(
            self.key.issue(ARM, frame, hold.into(), bytes + 16).unwrap(),
            0
        );
        assert_eq!(self.rx.turn(self.scope, Instant::now()), Ok(Step::Waiting));
        (deadline, bytes)
    }
    fn full(&mut self) -> WindowImageRef {
        let (deadline, bytes) = self.arm(1, false);
        let k = self.key;
        for (key, f, pos, n) in [
            (Key(1 - k.0, k.1), 1, 0, CAP),
            (Key(k.0, if k.1 == 1 { 2 } else { 1 }), 1, 0, CAP),
            (k, 2, 0, CAP),
            (k, 1, 1, CAP),
            (k, 1, 0, CAP - 1),
            (k, 1, 0, CAP + 1),
        ] {
            self.peer.send(key, f, pos, n, bytes);
            self.peer.expect(22);
        }
        let mut turns = 0;
        while self.cursor.offset() < bytes + 16 {
            let pos = self.cursor.offset();
            let size = (bytes + 16 - pos).min(CAP);
            self.peer.send(k, 1, pos, size, bytes);
            self.peer.expect(0);
            if pos == 0 {
                self.peer.send(k, 1, pos, size, bytes);
                self.peer.expect(11);
                k.reject_stale(1, pos);
            }
            let now = Instant::now();
            assert!(now < deadline);
            let step = self.rx.turn(self.scope, now).unwrap();
            assert_eq!(self.cursor.offset(), pos + size);
            assert_eq!(
                step,
                if pos + size == bytes + 16 {
                    Step::Complete
                } else {
                    Step::Progress
                }
            );
            turns += 1;
        }
        assert_eq!(turns, (bytes + 16).div_ceil(CAP));
        self.rx.publish(self.scope).unwrap();
        let image = self
            .rx
            .reference(self.scope, EngineInstance::next().unwrap())
            .unwrap();
        assert_eq!(image.bytes().len(), bytes as usize);
        verify(&image, k.1, 1);
        println!(
            "slot frame epoch={} pixels={bytes} turns={turns} invalid=6 full=11 stale=116 empty=22",
            k.1
        );
        image
    }
}

fn panel_repairs(lane: &mut Lane) {
    let k = lane.key;
    for frame in 2..=4 {
        let (deadline, bytes) = lane.arm(frame, false);
        // Frame 2 populates the other destination. Frame 3 repairs
        // 24 rows in the first. Frame 4 is revoked with an unread tail.
        let mut sent = 0;
        let mut offsets = Vec::new();
        loop {
            if lane.cursor.offset() == sent {
                let size = CAP.min(bytes + 16 - sent);
                lane.peer.send(k, frame, sent, size, bytes);
                lane.peer.expect(0);
                sent += size;
            }
            let now = Instant::now();
            assert!(now < deadline);
            let step = lane.rx.turn(lane.scope, now).unwrap();
            let pos = lane.cursor.offset();
            offsets.push(pos);
            if pos == 60016 {
                k.reject_stale(frame, pos);
                lane.peer.send(k, frame, sent, bytes + 16 - sent, bytes);
                lane.peer.expect(11);
                if frame == 4 {
                    assert_eq!(step, Step::Progress);
                    lane.rx.close();
                    assert_eq!(k.control(STATUS), CLOSED);
                    assert_eq!(lane.rx.publish(lane.scope).err(), Some(Failure::Closed));
                    println!("slot repair positions=60016,65536,96016 cancelled_tail=5520");
                    return;
                }
            }
            if step == Step::Complete {
                break;
            }
            assert_eq!(step, Step::Progress);
        }
        lane.rx.publish(lane.scope).unwrap();
        if frame == 3 {
            assert_eq!(offsets, [60016, 65536, 96016]);
        }
        if frame == 2 || frame == 3 {
            let image = lane
                .rx
                .reference(lane.scope, EngineInstance::next().unwrap())
                .unwrap();
            for (i, p) in image.bytes().chunks_exact(4).enumerate() {
                let f = match i % 2560 {
                    10..510 => 2,
                    510..1010 if frame == 3 => 3,
                    _ => 1,
                };
                let c = (i as u64 + 4 + f * 19 + k.1) as u8;
                assert_eq!(p, [c, c, c, 255]);
            }
        }
    }
    unreachable!()
}

fn cancelled_setup(app: &ImageBudget) {
    let k = Key(0, 4);
    let cursor = Cursor::default();
    let mut rx = receiver(k, cursor.clone(), app).unwrap();
    let ticket = rx.before_writer_handoff(1).unwrap();
    let fd = k.create();
    cursor.set(0, 0);
    let peer = Peer::launch(k, fd);
    rx.close();
    drop(rx);
    check(app, Q);
    assert_eq!(k.control(STATUS), CLOSED);
    k.cannot_retire();
    peer.wait();
    k.retire();
    ticket.retired();
    check(app, 0);
    println!("slot setup cancelled=4 unbound=1 final=0");
}

fn early_exit(app: &ImageBudget, epoch: u64) {
    let k = Key(0, epoch);
    let (mut lane, _) = Lane::start(k, app, false);
    let (_, bytes) = lane.arm(1, false);
    if epoch == 6 {
        lane.peer.send(k, 1, 0, CAP, bytes);
        lane.peer.expect(0);
    }
    lane.peer.wait();
    let state = if epoch == 6 { READY } else { EMPTY };
    k.wait(RELEASED | state);
    k.cannot_retire();
    if state == READY {
        assert_eq!(lane.rx.turn(lane.scope, Instant::now()), Ok(Step::Progress));
        assert_eq!(lane.cursor.offset(), CAP);
    }
    assert_eq!(k.control(STATUS), RELEASED | EMPTY);
    assert_eq!(lane.rx.publish(lane.scope).err(), Some(Failure::Incomplete));
    lane.rx.close();
    // Closing drops the incomplete destination. The spare and the
    // receiver's local reference to the slot still belong to this lane.
    check(app, IMAGE + Q);
    k.retire();
    lane.writer.retired();
    check(app, IMAGE + Q);
    drop(lane.rx);
    check(app, 0);
    println!(
        "slot early_exit epoch={epoch} consumed={} incomplete=1 final=0",
        if state == READY { CAP } else { 0 }
    );
}

fn main() {
    peer::parent_limits();
    assert_eq!(
        std::fs::read_to_string("/proc/self/cgroup").unwrap().trim(),
        "0::/lab/owner"
    );
    let app = ImageBudget::new(1 << 30)
        .within(512 << 20)
        .within(256 << 20)
        .within(WINDOW + IMAGE);
    let shell = ImageBudget::new(64 << 20).within(PANEL);
    let a = Key(0, 1);
    let b = Key(1, 2);
    assert!(matches!(
        receiver(a, Cursor::default(), &app.within(WINDOW - 1)),
        Err(Failure::Budget)
    ));
    check(&app, 0);
    println!("slot admission window={WINDOW} panel={PANEL} queue={Q} short=refused");
    let (mut first, alias) = Lane::start(a, &app.within(WINDOW), true);
    let (ticket, fd) = alias.unwrap();
    a.reject_other_owner(&fd);
    let (mut second, _) = Lane::start(b, &shell, false);
    let held = first.full();
    let (deadline, bytes) = first.arm(2, true);
    // The high bit selects a separate fixture thread for this submit.
    first.peer.send(a, 2, 0, CAP, bytes | (1 << 63));
    first.peer.expect(0);
    a.wait(COPYING);
    first.peer.send(Key(1, 0), 0, 0, 0, 0);
    first.peer.expect(11);
    assert_eq!(
        a.issue(RESUME, 0, 0, 0).unwrap_err().raw_os_error(),
        Some(22)
    );
    assert_eq!(
        first.rx.turn(first.scope, Instant::now()),
        Ok(Step::Waiting)
    );
    drop(second.full());
    assert_eq!(a.control(STATUS), COPYING);
    assert!(Instant::now() < deadline);
    std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
    assert_eq!(
        first.rx.turn(first.scope, Instant::now()),
        Err(Failure::Deadline)
    );
    assert_eq!(first.rx.publish(first.scope).err(), Some(Failure::Closed));
    assert_eq!(a.control(STATUS), CANCELLING);
    a.cannot_retire();
    assert_eq!(a.control(RESUME), 0);
    first.peer.send(Key(2, 0), 0, 0, 0, 0);
    first.peer.expect(125);
    assert_eq!(a.control(STATUS), CLOSED);
    drop(first.rx);
    check(&app, IMAGE + Q);
    println!("slot stalled concurrent=11 sibling=complete deadline=expired cancelling=1 late=125");
    first.peer.wait();
    assert_eq!(a.control(STATUS), CLOSED);
    a.cannot_retire();
    assert_eq!(
        app.reserve(WINDOW).err(),
        Some(RingRefusedReason::LimitReached)
    );
    drop(fd);
    a.retire();
    ticket.retired();
    check(&app, IMAGE + Q);
    first.writer.retired();
    check(&app, IMAGE);
    verify(&held, 1, 1);
    println!("slot alias blocked=1 last_release=1 held={IMAGE}");
    let c = Key(0, 3);
    let (mut next, _) = Lane::start(c, &app.within(WINDOW), false);
    check(&app, WINDOW + IMAGE);
    assert_eq!(
        a.issue(REVOKE, 0, 0, 0).unwrap_err().raw_os_error(),
        Some(22)
    );
    drop(next.full());
    verify(&held, 1, 1);
    drop(held);
    check(&app, WINDOW);
    next.rx.close();
    drop(next.rx);
    check(&app, Q);
    next.peer.wait();
    c.retire();
    next.writer.retired();
    check(&app, 0);
    println!("slot replacement preserved=1 final=0");

    panel_repairs(&mut second);
    drop(second.rx);
    second.peer.wait();
    b.retire();
    drop(second.writer); // Explicitly lose the receipt.
    check(&shell, Q);
    assert_eq!(
        shell.reserve(PANEL).err(),
        Some(RingRefusedReason::LimitPermanent)
    );
    println!("slot lost_receipt permanent={Q}");
    let account = app.within(WINDOW);
    cancelled_setup(&account);
    early_exit(&account, 5);
    early_exit(&account, 6);
    assert_eq!(
        Key(0, 7).issue(CREATE, 0, 0, 0).unwrap_err().raw_os_error(),
        Some(22)
    );
    check(&app, 0);
    println!("slot attempts=6 excess=22");
    peer::totals();
    println!("slot owner complete");
}
