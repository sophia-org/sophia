//! No host primitives or supplied claims about an OS. Exercise just
//! ownership and credit at the common transfer boundary.
#![cfg(test)]
use super::*;
use sophia_protocol::pixel_ring::RingRefusedReason::{LimitPermanent, LimitReached};

impl QueueCharge {
    // Only the private lab has an adapter for an external writer so far.
    // Arm before the first operation that might expose it, even on error.
    pub(crate) fn before_handoff(queue: &Arc<Self>) -> Option<Writer> {
        queue
            .state
            .compare_exchange(LOCAL, EXPOSED, Ordering::Relaxed, Ordering::Relaxed)
            .ok()?;
        Some(Writer(queue.clone()))
    }
}

/// One non-cloneable obligation bound to this allocation. The adapter
/// keeps it while checks are pending. Loss leaves the debit in place.
#[must_use]
pub(crate) struct Writer(Arc<QueueCharge>);

impl Writer {
    pub(crate) fn retired(self) {
        const RETIRED: u8 = 2;
        self.0.state.store(RETIRED, Ordering::Relaxed);
    }
}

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
    let pending = QueueCharge::before_handoff(&first).unwrap();
    assert!(!first.covers_queue(&a, COST));
    let other = QueueCharge::before_handoff(&second).unwrap();
    assert!(QueueCharge::before_handoff(&first).is_none());
    drop(first);
    other.retired();
    assert!(!second.covers_queue(&b, COST));
    assert!(QueueCharge::before_handoff(&second).is_none());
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
        let writer = QueueCharge::before_handoff(&queue).unwrap();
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
        let writer = QueueCharge::before_handoff(&queue).unwrap();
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
    drop(QueueCharge::before_handoff(&queue).unwrap());
    drop(queue);
    assert_eq!(parent.used(), COST * 2);
    drop(batch);
    assert_eq!(parent.used(), COST);
    drop(parent.reserve(COST).unwrap());
    assert_eq!(parent.reserve(COST + 1).err(), Some(LimitPermanent));
}
