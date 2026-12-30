//! Executable design for a host copy slot. One owner drives both ends in
//! this test. No native copy facility, writer confinement or host timing
//! follows from the supplied completion and retirement events.
use super::*;
use sophia_protocol::pixel_ring::RingRefusedReason::{LimitPermanent, LimitReached};
use sophia_runtime::private_transfer::Writer;
use std::{cell::RefCell, rc::Rc};

const IMAGE: u64 = CAPACITY as u64 + 4096;
const COST: u64 = QUEUE + 2 * IMAGE;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Idle,
    Empty,
    Copying,
    Ready,
    Cancelling,
    Closed,
}

struct Slot {
    scope: Scope,
    phase: Phase,
    frame: u64,
    offset: usize,
    remaining: usize,
    data: Box<[u8]>,
    unread: std::ops::Range<usize>,
}

impl Slot {
    // Trusted control side, only after the real receiver admits the offer.
    fn arm(&mut self, request: Request) {
        assert_eq!(self.phase, Phase::Idle);
        assert!(request.frame > self.frame);
        self.frame = request.frame;
        self.remaining = header(request).len().checked_add(request.bytes).unwrap();
        self.offset = 0;
        self.phase = Phase::Empty;
    }

    // Claim before touching any producer bytes. A full slot has no wait list.
    fn claim(&mut self, scope: Scope, frame: u64, offset: usize, bytes: usize) -> bool {
        if self.phase != Phase::Empty
            || (scope, frame, offset) != (self.scope, self.frame, self.offset)
            || bytes != self.remaining.min(self.data.len())
        {
            return false;
        }
        self.phase = Phase::Copying;
        true
    }

    // Only the host can complete the single outstanding copy. Revocation
    // wins even when completion arrives after the reader disappears.
    fn finish(&mut self, scope: Scope, frame: u64, offset: usize, bytes: &[u8]) -> bool {
        if (scope, frame, offset) != (self.scope, self.frame, self.offset) {
            return false;
        }
        if self.phase == Phase::Cancelling {
            self.phase = Phase::Closed;
            return false;
        }
        if self.phase != Phase::Copying {
            return false;
        }
        if bytes.len() != self.remaining.min(self.data.len()) {
            self.phase = Phase::Closed;
            return false;
        }
        self.data[..bytes.len()].copy_from_slice(bytes);
        self.unread = 0..bytes.len();
        self.phase = Phase::Ready;
        true
    }
}

struct ReadEnd(Rc<RefCell<Slot>>);

impl Drop for ReadEnd {
    fn drop(&mut self) {
        let mut slot = self.0.borrow_mut();
        slot.phase = match slot.phase {
            Phase::Copying => Phase::Cancelling,
            _ => Phase::Closed,
        };
    }
}

impl Input for ReadEnd {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        let mut slot = self.0.borrow_mut();
        match slot.phase {
            Phase::Ready => {}
            Phase::Closed | Phase::Cancelling => return Ok(0),
            _ => return Err(io::ErrorKind::WouldBlock.into()),
        }
        let n = (&slot.data[slot.unread.clone()]).read_vectored(to)?;
        slot.unread.start += n;
        slot.offset += n;
        slot.remaining -= n;
        if slot.unread.is_empty() {
            slot.phase = if slot.remaining == 0 {
                Phase::Idle
            } else {
                Phase::Empty
            };
        }
        Ok(n)
    }
}

struct Host {
    slot: Rc<RefCell<Slot>>,
    receipt: Writer,
}

impl Host {
    fn retire(self) {
        assert_eq!(self.slot.borrow().phase, Phase::Closed);
        drop(self.slot);
        self.receipt.retired();
    }
}

fn open(g: Grant, budget: &ImageBudget) -> Result<(Receiver<ReadEnd>, Host), Failure> {
    let slot = Rc::new(RefCell::new(Slot {
        scope: g.scope,
        phase: Phase::Idle,
        frame: 0,
        offset: 0,
        remaining: 0,
        data: Box::default(),
        unread: 0..0,
    }));
    let mut rx = Receiver::supplied(ReadEnd(slot.clone()), g, budget, backing, || {})?;
    assert_eq!(g.queue_bytes as usize, MAX_TURN);
    slot.borrow_mut().data = vec![0; MAX_TURN].into_boxed_slice();
    let receipt = rx.before_writer_handoff(1).unwrap();
    assert!(receipt.before_copy().is_none());
    Ok((rx, Host { slot, receipt }))
}

#[test]
fn one_slot_rejects_oversize_stale_and_overlapping_submissions() {
    for target in [PANEL, WINDOW] {
        let budget = ImageBudget::new(COST);
        let g = grant(target);
        assert!(matches!(
            open(g, &budget.within(COST - 1)),
            Err(Failure::Budget)
        ));
        assert_eq!(budget.used(), 0);
        let (mut rx, host) = open(g, &budget).unwrap();
        let now = Instant::now();
        let scope = g.scope;
        let mut stale = scope;
        stale.channel += 1;
        let frame = offer(1, now, 2560, 24);
        let expected = pixels(2560, 24, 12);
        let request = rx.begin(scope, frame, now).unwrap();
        let mut packet = frame_bytes(request, &expected, 10240);
        let slot = &host.slot;
        assert!(!slot.borrow_mut().claim(scope, 1, 0, MAX_TURN));
        slot.borrow_mut().arm(request);
        let storage = slot.borrow().data.as_ptr();
        for (i, chunk) in packet.chunks_mut(MAX_TURN).enumerate() {
            let offset = i * MAX_TURN;
            let n = chunk.len();
            {
                let mut s = slot.borrow_mut();
                assert!(!s.claim(stale, 1, offset, n));
                assert!(!s.claim(scope, 2, offset, n));
                assert!(!s.claim(scope, 1, offset + 1, n));
                assert!(!s.claim(scope, 1, offset, n + 1));
                assert!(s.claim(scope, 1, offset, n));
                assert!(!s.claim(scope, 1, offset, n));
            }
            assert_eq!(rx.turn(scope, now), Ok(Step::Waiting));
            if i == 1 {
                assert!(!slot.borrow_mut().finish(scope, 1, 0, chunk));
            }
            assert!(!slot.borrow_mut().finish(stale, 1, offset, chunk));
            assert!(!slot.borrow_mut().finish(scope, 2, offset, chunk));
            assert!(slot.borrow_mut().finish(scope, 1, offset, chunk));
            chunk.fill(0);
            assert!(!slot.borrow_mut().claim(scope, 1, offset, n));
            assert_eq!(slot.borrow().data.as_ptr(), storage);
            assert_eq!(budget.used(), COST);
            let step = if i == 3 {
                Step::Complete
            } else {
                Step::Progress
            };
            assert_eq!(rx.turn(scope, now), Ok(step));
        }
        assert_eq!(slot.borrow().phase, Phase::Idle);
        rx.publish(scope).unwrap();
        let shown = rx
            .reference(scope, EngineInstance::next().unwrap())
            .unwrap();
        drop(rx);
        assert_eq!(budget.used(), QUEUE + IMAGE);
        host.retire();
        assert_eq!(budget.used(), IMAGE);
        assert_eq!(shown.bytes(), expected);
        drop(shown);
        assert_eq!(budget.used(), 0);
    }
}

#[test]
fn unread_rows_keep_the_slot_until_the_last_span() {
    for expiry in [false, true] {
        strided_repair(expiry);
    }
}

fn strided_repair(expiry: bool) {
    let g = grant(WINDOW);
    let budget = ImageBudget::new(COST);
    let (mut rx, host) = open(g, &budget).unwrap();
    let now = Instant::now();
    let mut picture = pixels(1024, 24, 9);
    let area = rect(3, 0, 1000, 24);
    for frame in 1..=3 {
        let mut f = offer(frame, now, 1024, 24);
        if frame > 1 {
            f.damage = area;
            draw(&mut picture, 4096, area, frame as u8);
        }
        let req = rx.begin(g.scope, f, now).unwrap();
        let packet = frame_bytes(req, &picture, 4096);
        let slot = &host.slot;
        slot.borrow_mut().arm(req);
        let (first, tail) = packet.split_at(MAX_TURN);
        assert!(slot.borrow_mut().claim(g.scope, frame, 0, first.len()));
        assert!(slot.borrow_mut().finish(g.scope, frame, 0, first));
        assert_eq!(rx.turn(g.scope, now), Ok(Step::Progress));
        if frame == 3 {
            assert_eq!(req.area, area);
            // A prefix and fifteen rows leave a partial slot. A due turn
            // cannot renew the deadline to collect a fresh chunk.
            assert_eq!(slot.borrow().unread.len(), MAX_TURN - 16 - 15 * 4000);
            assert_eq!(slot.borrow().phase, Phase::Ready);
            assert!(
                !slot
                    .borrow_mut()
                    .claim(g.scope, frame, MAX_TURN, tail.len())
            );
            if expiry {
                assert_eq!(rx.turn(g.scope, f.deadline), Err(Failure::Deadline));
                assert_eq!(rx.publish(g.scope), Err(Failure::Closed));
                assert!(
                    !slot
                        .borrow_mut()
                        .claim(g.scope, frame, MAX_TURN, tail.len())
                );
                drop(rx);
                host.retire();
                assert_eq!(budget.used(), 0);
                return;
            }
            assert_eq!(rx.turn(g.scope, now), Ok(Step::Progress));
        }
        assert!(
            slot.borrow_mut()
                .claim(g.scope, frame, MAX_TURN, tail.len())
        );
        assert!(slot.borrow_mut().finish(g.scope, frame, MAX_TURN, tail));
        assert_eq!(rx.turn(g.scope, now), Ok(Step::Complete));
        rx.publish(g.scope).unwrap();
    }
    let image = rx
        .reference(g.scope, EngineInstance::next().unwrap())
        .unwrap();
    assert_eq!(image.bytes(), picture);
    drop(rx);
    host.retire();
}

#[test]
fn stalled_copy_expires_without_holding_another_lane_or_reusing_its_credit() {
    let budget = ImageBudget::new(2 * COST);
    let g = grant(PANEL);
    let (mut panel, stalled) = open(g, &budget).unwrap();
    let now = Instant::now();
    let f = offer(1, now, 1, 1);
    let req = panel.begin(g.scope, f, now).unwrap();
    let packet = frame_bytes(req, &pixels(1, 1, 8), 4);
    stalled.slot.borrow_mut().arm(req);
    assert!(stalled.slot.borrow_mut().claim(g.scope, 1, 0, packet.len()));
    assert_eq!(panel.turn(g.scope, now), Ok(Step::Waiting));
    let scope = grant(WINDOW).scope;
    let (mut window, active) = open(grant(WINDOW), &budget).unwrap();
    let req = window.begin(scope, f, now).unwrap();
    active.slot.borrow_mut().arm(req);
    assert!(active.slot.borrow_mut().claim(scope, 1, 0, packet.len()));
    assert!(active.slot.borrow_mut().finish(scope, 1, 0, &packet));
    assert_eq!(window.turn(scope, now), Ok(Step::Complete));
    window.publish(scope).unwrap();
    assert_eq!(panel.turn(g.scope, f.deadline), Err(Failure::Deadline));
    assert_eq!(stalled.slot.borrow().phase, Phase::Cancelling);
    assert_eq!(panel.publish(g.scope), Err(Failure::Closed));
    drop(panel);
    assert_eq!(budget.used(), COST + QUEUE);
    assert!(!stalled.slot.borrow_mut().finish(g.scope, 1, 1, &packet));
    assert_eq!(stalled.slot.borrow().phase, Phase::Cancelling);
    assert!(!stalled.slot.borrow_mut().finish(g.scope, 1, 0, &packet));
    assert_eq!(budget.reserve(COST).err(), Some(LimitReached));
    stalled.retire();
    drop(budget.reserve(COST).unwrap());
    drop(window);
    active.retire();
    assert_eq!(budget.used(), 0);
}

#[test]
fn failed_copy_cannot_publish_or_refund_without_retirement() {
    let budget = ImageBudget::new(COST);
    let g = grant(WINDOW);
    let (mut rx, host) = open(g, &budget).unwrap();
    let now = Instant::now();
    let req = rx.begin(g.scope, offer(1, now, 1, 1), now).unwrap();
    host.slot.borrow_mut().arm(req);
    assert!(host.slot.borrow_mut().claim(g.scope, 1, 0, 20));
    assert!(!host.slot.borrow_mut().finish(g.scope, 1, 0, &[0; 19]));
    assert_eq!(rx.turn(g.scope, now), Err(Failure::Interrupted));
    assert_eq!(rx.publish(g.scope), Err(Failure::Closed));
    drop(rx);
    drop(host);
    assert_eq!(budget.used(), QUEUE);
    assert_eq!(budget.reserve(COST).err(), Some(LimitPermanent));
}
