//! Real Unix streams with an explicit inventory of test-owned copies.
//! The fixture controls every descriptor and supplies the backing.
use super::*;
use sophia_protocol::pixel_ring::RingRefusedReason::{LimitPermanent, LimitReached};
use std::net::Shutdown;

const IMAGE: u64 = CAPACITY as u64 + 4096;
const COST: u64 = QUEUE + 2 * IMAGE;

#[test]
fn a_second_writer_outlives_the_first_and_the_receiver() {
    for target in [PANEL, WINDOW] {
        let budget = ImageBudget::new(COST);
        let (src, mut writer) = pair();
        let g = grant(target);
        let mut rx = Receiver::supplied(src, g, &budget, backing, || {}).unwrap();
        let first = rx.before_writer_handoff(2).unwrap();
        assert!(rx.before_writer_handoff(3).is_none());
        let second = first.before_copy().unwrap();
        let mut copy = writer.try_clone().unwrap();
        assert!(second.before_copy().is_none());
        assert_eq!(budget.used(), COST);

        let now = Instant::now();
        let r = rx.begin(g.scope, offer(1, now, 9, 5), now).unwrap();
        let whole = pixels(9, 5, 42);
        writer.write_all(&frame_bytes(r, &whole, 36)).unwrap();
        while rx.turn(g.scope, now).unwrap() == Step::Progress {}
        rx.publish(g.scope).unwrap();
        let reader = rx
            .reference(g.scope, EngineInstance::next().unwrap())
            .unwrap();
        drop(writer);
        first.retired();

        // Only the copy supplies the prefix and a partial pixel.
        let pending = offer(2, now, 9, 5);
        let r = rx.begin(g.scope, pending, now).unwrap();
        copy.write_all(&frame_bytes(r, &pixels(9, 5, 99), 36)[..19])
            .unwrap();
        assert_eq!(rx.turn(g.scope, now), Ok(Step::Progress));
        assert_eq!(rx.turn(g.scope, now), Ok(Step::Waiting));
        assert_eq!(rx.turn(g.scope, pending.deadline), Err(Failure::Deadline));
        assert_eq!(rx.publish(g.scope), Err(Failure::Closed));
        drop(rx);
        assert_eq!(budget.used(), IMAGE + QUEUE);
        assert_eq!(reader.bytes(), whole);
        assert_eq!(budget.reserve(IMAGE + 1).err(), Some(LimitReached));
        drop(copy);
        second.retired();
        assert_eq!(budget.used(), IMAGE);
        drop(budget.reserve(IMAGE + 1).unwrap());
        assert_eq!(reader.bytes(), whole);
        drop(reader);
        assert_eq!(budget.used(), 0);
    }
}

#[test]
fn end_of_stream_with_live_descriptors_is_not_a_retirement_receipt() {
    let budget = ImageBudget::new(COST);
    let (src, writer) = pair();
    let g = grant(WINDOW);
    let mut rx = Receiver::supplied(src, g, &budget, backing, || {}).unwrap();
    let first = rx.before_writer_handoff(2).unwrap();
    let second = first.before_copy().unwrap();
    let copy = writer.try_clone().unwrap();
    let now = Instant::now();
    rx.begin(g.scope, offer(1, now, 1, 1), now).unwrap();
    copy.shutdown(Shutdown::Write).unwrap();
    assert_eq!(rx.turn(g.scope, now), Err(Failure::Interrupted));
    drop(rx);
    assert_eq!(budget.used(), QUEUE);
    drop(writer);
    first.retired();
    assert_eq!(budget.reserve(COST).err(), Some(LimitReached));
    // Deliberately lose the last receipt. Even independent cleanup cannot
    // give a replacement the unconfirmed allowance.
    drop(second);
    drop(copy);
    assert_eq!(budget.reserve(COST).err(), Some(LimitPermanent));
}

#[test]
fn the_writer_inventory_must_start_before_the_first_request() {
    let budget = ImageBudget::new(COST);
    let g = grant(PANEL);
    for issue in [false, true] {
        let (src, _writer) = pair();
        let mut rx = Receiver::supplied(src, g, &budget, backing, || {}).unwrap();
        if issue {
            let now = Instant::now();
            rx.begin(g.scope, offer(1, now, 1, 1), now).unwrap();
        } else {
            rx.close();
        }
        assert!(rx.before_writer_handoff(1).is_none());
    }
    assert_eq!(budget.used(), 0);
}
