//! No host primitives or supplied claims about an OS. Exercise just
//! ownership and credit at the common transfer boundary.
#![cfg(test)]
use super::*;
use sophia_protocol::pixel_ring::RingRefusedReason::{LimitPermanent, LimitReached};

const COST: u64 = 65_536;

fn reserve(budget: &ImageBudget) -> Arc<QueueCharge> {
    QueueCharge::local(budget.reserve(COST).unwrap())
}

#[test]
fn local_rollback_and_unrelated_receipts() {
    let parent = ImageBudget::new(COST * 2);
    let a = parent.within(COST);
    let b = parent.within(COST);
    drop(reserve(&a));
    assert_eq!(parent.used(), 0);
    let first = reserve(&a);
    let second = reserve(&b);
    assert!(first.covers_queue(&a, COST));
    assert!(!first.covers_queue(&b, COST));
    assert!(!first.covers_queue(&a, COST - 1));
    let pending = QueueCharge::before_handoff(&first, 1).unwrap();
    assert!(!first.covers_queue(&a, COST));
    let other = QueueCharge::before_handoff(&second, 1).unwrap();
    assert!(QueueCharge::before_handoff(&first, 1).is_none());
    drop(first);
    other.retired();
    assert!(!second.covers_queue(&b, COST));
    assert!(QueueCharge::before_handoff(&second, 1).is_none());
    assert_eq!(parent.used(), 2 * COST);
    drop(second);
    assert_eq!((parent.used(), a.used(), b.used()), (COST, COST, 0));
    assert_eq!(a.reserve(1).err(), Some(LimitReached));
    pending.retired();
    assert_eq!(parent.used(), 0);
    drop(reserve(&a));
}

#[test]
fn last_local_reference_and_writer_can_finish_in_either_order() {
    for local_first in [false, true] {
        let parent = ImageBudget::new(COST);
        let queue = reserve(&parent);
        let extra = queue.clone();
        let writer = QueueCharge::before_handoff(&queue, 1).unwrap();
        drop(queue);
        if local_first {
            drop(extra);
            assert_eq!(parent.reserve(1).err(), Some(LimitReached));
            writer.retired();
        } else {
            writer.retired();
            assert_eq!(parent.reserve(1).err(), Some(LimitReached));
            drop(extra);
        }
        assert_eq!(parent.used(), 0);
        drop(reserve(&parent));
    }
}

#[test]
fn losing_the_receipt_never_funds_a_replacement() {
    for local_first in [false, true] {
        let parent = ImageBudget::new(2 * COST);
        let entry = parent.within(COST);
        let grant = entry.within(COST);
        let queue = reserve(&grant);
        let writer = QueueCharge::before_handoff(&queue, 1).unwrap();
        if local_first {
            drop(queue);
            drop(writer);
        } else {
            drop(writer);
            assert_eq!(parent.used(), COST);
            drop(queue);
        }
        assert_eq!(
            (grant.used(), entry.used(), parent.used()),
            (COST, COST, COST)
        );
        assert_eq!(entry.within(COST).reserve(1).err(), Some(LimitPermanent));
        assert_eq!(parent.reserve(COST + 1).err(), Some(LimitPermanent));
        drop(reserve(&parent.within(COST)));
        assert_eq!(parent.used(), COST);
    }
}

#[test]
fn abandoning_the_writer_does_not_keep_unrelated_storage() {
    let parent = ImageBudget::new(COST * 2);
    let mut batch = parent.reserve(COST * 2).unwrap();
    let queue = QueueCharge::local(batch.split(COST).unwrap());
    drop(QueueCharge::before_handoff(&queue, 1).unwrap());
    drop(queue);
    assert_eq!(parent.used(), COST * 2);
    drop(batch);
    assert_eq!(parent.used(), COST);
    drop(parent.reserve(COST).unwrap());
    assert_eq!(parent.reserve(COST + 1).err(), Some(LimitPermanent));
}

#[test]
fn one_abandoned_copy_keeps_its_place_and_the_whole_queue_charge() {
    for lose_first in [false, true] {
        let root = ImageBudget::new(COST);
        let queue = reserve(&root);
        assert!(QueueCharge::before_handoff(&queue, 0).is_none());
        assert!(QueueCharge::before_handoff(&queue, usize::MAX).is_none());
        let original = QueueCharge::before_handoff(&queue, 2).unwrap();
        let copy = original.before_copy().unwrap();
        let (lost, remaining) = if lose_first {
            (original, copy)
        } else {
            (copy, original)
        };
        drop(lost);
        assert!(remaining.before_copy().is_none());
        drop(queue);
        assert_eq!(root.reserve(1).err(), Some(LimitReached));
        remaining.retired();
        assert_eq!(root.reserve(1).err(), Some(LimitPermanent));
    }
}

#[test]
fn two_owners_cannot_claim_the_same_last_writer_place() {
    let root = ImageBudget::new(COST);
    let queue = reserve(&root);
    let first = QueueCharge::before_handoff(&queue, 3).unwrap();
    let second = first.before_copy().unwrap();
    let start = std::sync::Barrier::new(2);
    let take = |writer: &Writer| {
        start.wait();
        writer.before_copy()
    };
    let (a, b) = std::thread::scope(|threads| {
        let other = threads.spawn(|| take(&second));
        (take(&first), other.join().unwrap())
    });
    assert_ne!(a.is_some(), b.is_some());
    let third = a.or(b).unwrap();
    second.retired();
    let replacement = third.before_copy().unwrap();
    assert!(first.before_copy().is_none());
    drop(queue);
    std::thread::scope(|threads| {
        threads.spawn(|| first.retired());
        third.retired();
    });
    assert_eq!(root.reserve(1).err(), Some(LimitReached));
    replacement.retired();
    assert_eq!(root.used(), 0);
}

#[test]
fn a_fixed_source_needs_both_the_last_reader_and_writer_retirement() {
    for reader_first in [false, true] {
        for lost in [false, true] {
            let bytes = ImageBudget::new(COST);
            let sources = ImageBudget::new(1);
            let mut queue = reserve(&bytes);
            let mut reader = QueueCharge::bind_source(&mut queue, sources.reserve(1).unwrap());
            assert!(reader.is_some());
            let writer = QueueCharge::before_handoff(&queue, 1).unwrap();
            drop(queue);
            if reader_first {
                drop(reader.take());
                assert_eq!(sources.reserve(1).err(), Some(LimitReached));
                assert_eq!(bytes.used(), COST);
            }
            if lost {
                drop(writer);
            } else {
                writer.retired();
            }
            if !reader_first {
                assert_eq!(sources.reserve(1).err(), Some(LimitReached));
                drop(reader);
            }
            if lost {
                assert_eq!(sources.reserve(1).err(), Some(LimitPermanent));
                assert_eq!(bytes.reserve(1).err(), Some(LimitPermanent));
            } else {
                assert_eq!((bytes.used(), sources.used()), (0, 0));
                drop(sources.reserve(1).unwrap());
            }
        }
    }
}
