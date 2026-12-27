//! The totals of shared pixel memory.
#![cfg(test)]
use super::*;

const MIB: u64 = 1024 * 1024;

impl ImageBudget {
    /// What the innermost total counts now.
    pub(in crate::namespace_launch) fn used(&self) -> u64 {
        self.0
            .last()
            .map_or(0, |total| total.used.load(Ordering::Relaxed))
    }
}

#[test]
fn a_charge_needs_room_in_every_total_and_leaves_nothing_behind() {
    let all = ImageBudget::new(10 * MIB);
    let (one, two) = (all.within(8 * MIB), all.within(8 * MIB));
    let first = one.reserve(6 * MIB).unwrap();
    assert_eq!(
        two.reserve(6 * MIB).err(),
        Some(RingRefusedReason::LimitReached)
    );
    assert_eq!((all.used(), one.used(), two.used()), (6 * MIB, 6 * MIB, 0));
    // The account refuses after the total for all has taken it.
    assert!(one.reserve(3 * MIB).is_err());
    assert_eq!(all.used(), 6 * MIB);
    drop(first);
    assert_eq!((all.used(), one.used()), (0, 0));
    two.reserve(8 * MIB).unwrap();
}

#[test]
fn a_sent_source_counts_for_good_and_in_whole_units() {
    let all = ImageBudget::new(4 * MIB);
    drop(all.reserve_source(1).unwrap());
    assert_eq!(all.used(), 0, "it was never sent");
    all.reserve_source(1).unwrap().sent();
    assert_eq!(all.used(), 2 * MIB);
    let other = all.reserve(2 * MIB).unwrap();
    // Something of it can end, and then the same request fits.
    assert_eq!(
        all.reserve(MIB).err(),
        Some(RingRefusedReason::LimitReached)
    );
    assert_eq!(
        all.reserve(3 * MIB).err(),
        Some(RingRefusedReason::LimitPermanent)
    );
    drop(other);
    assert!(all.reserve(2 * MIB).is_ok());
    assert!(all.reserve_source(u64::MAX).is_err());
}
