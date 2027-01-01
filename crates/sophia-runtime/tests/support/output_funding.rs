//! The account, return places and two independent receivers can be tested
//! without a host helper. Actual helper ownership is checked in output_pull.
#![cfg(test)]

use super::*;
use crate::private_transfer::{Input, Offer, Receiver, Scope, Step};
use crate::{EngineInstance, WindowImageLayout, image_budget::ImageBudget};
use sophia_protocol::{Rect, Size, pixel_ring::RingRefusedReason};
use std::collections::VecDeque;
use std::io::{self, IoSliceMut, Read};
use std::time::{Duration, Instant};

const EXTENT: u64 = 4_198_400;
const BOTH: u64 = 41_984_000;

fn grant() -> Grant {
    Grant {
        scope: Scope {
            connection: 13,
            grant: 21,
            channel: 34,
            target: Target::Component(SurfaceId::new(0, 1)),
        },
        max_width: 3840,
        max_height: 2160,
        capacity: CAPACITY,
        queue_bytes: EXTENT,
    }
}

fn accounts(bytes: u64, slots: u64) -> PanelBudget {
    PanelBudget {
        bytes: ImageBudget::new(bytes),
        sources: ImageBudget::new(slots),
    }
}

fn fund(budget: &PanelBudget) -> [Pair<()>; 2] {
    reserve(grant(), budget, CAPACITY, || Ok(())).unwrap()
}

#[test]
fn both_sets_fit_with_the_launcher_and_no_other_source_is_charged() {
    let budget = accounts(64 << 20, 3);
    let launcher = budget.bytes.reserve(3 * EXTENT).unwrap();
    let slot = budget.sources.reserve(1).unwrap();
    let [one, two] = fund(&budget);
    assert_eq!(
        (budget.bytes.used(), budget.sources.used()),
        (54_579_200, 3)
    );
    assert!(budget.bytes.reserve(12_529_665).is_err());
    drop(budget.bytes.reserve(12_529_664).unwrap());
    drop(two);
    assert_eq!(
        (budget.bytes.used(), budget.sources.used()),
        (8 * EXTENT, 2)
    );
    drop(one);
    assert_eq!(
        (budget.bytes.used(), budget.sources.used()),
        (3 * EXTENT, 1)
    );
    drop((launcher, slot));
    assert_eq!((budget.bytes.used(), budget.sources.used()), (0, 0));
}

#[test]
fn short_accounts_and_wrong_source_shapes_stop_before_any_return_place() {
    for budget in [accounts(BOTH - 1, 2), accounts(BOTH, 1)] {
        let failed = reserve::<()>(grant(), &budget, CAPACITY, || panic!("early claim"));
        assert_eq!(failed.err(), Some(Failure::Budget));
        assert_eq!((budget.bytes.used(), budget.sources.used()), (0, 0));
    }
    let budget = accounts(BOTH, 2);
    let original = grant();
    for bad in [
        Grant {
            capacity: CAPACITY - 1,
            ..original
        },
        Grant {
            queue_bytes: EXTENT - 1,
            ..original
        },
        Grant {
            scope: Scope {
                grant: 0,
                ..original.scope
            },
            ..original
        },
    ] {
        let failed = reserve::<()>(bad, &budget, CAPACITY, || panic!("invalid grant"));
        assert_eq!(failed.err(), Some(Failure::Invalid));
        assert_eq!((budget.bytes.used(), budget.sources.used()), (0, 0));
    }
}

#[test]
fn failing_each_of_eight_return_places_restores_the_whole_launch() {
    let root = ImageBudget::new(BOTH);
    let budget = PanelBudget {
        bytes: root.within(BOTH),
        sources: ImageBudget::new(2),
    };
    let places = ImageBudget::new(8);
    for fail_at in 0..8 {
        let failed = reserve(grant(), &budget, CAPACITY, || {
            assert_eq!((root.used(), budget.sources.used()), (BOTH, 2));
            if places.used() == fail_at {
                return Err(Failure::Budget);
            }
            Ok(places.reserve(1).unwrap())
        });
        assert_eq!(failed.err(), Some(Failure::Budget));
        assert_eq!(
            (
                root.used(),
                budget.bytes.used(),
                budget.sources.used(),
                places.used()
            ),
            (0, 0, 0, 0)
        );
    }
    drop(fund(&budget));
    assert_eq!(root.used(), 0);
}

#[test]
fn second_writer_already_taken_leaves_first_unexposed() {
    let budget = accounts(BOTH, 2);
    let [one, two] = fund(&budget);
    let writer = QueueCharge::before_handoff(&two.bar.queue, 1).unwrap();
    assert!(!QueueCharge::expose_pair([&one.bar.queue, &two.bar.queue]));
    assert!(one.bar.queue.covers_queue(&budget.bytes, EXTENT));
    writer.retired();
    drop((one, two));
    assert_eq!((budget.bytes.used(), budget.sources.used()), (0, 0));
}

#[test]
fn lost_writer_proof_keeps_both_sources_charged_after_readers_and_helpers() {
    let budget = accounts(64 << 20, 16);
    let _launcher = budget.bytes.reserve(3 * EXTENT).unwrap();
    for lost in [2, 4] {
        let [one, two] = fund(&budget);
        assert!(QueueCharge::expose_pair([&one.bar.queue, &two.bar.queue]));
        assert!(!QueueCharge::expose_pair([
            &one.popout.queue,
            &two.popout.queue
        ]));
        let helper = two.bar.queue.clone();
        let reader = (one.slot.clone(), one.popout.destinations);
        drop((one.bar, one.popout.queue, one.slot, two));
        drop(helper);
        assert_eq!(budget.bytes.used(), (3 + lost + 2) * EXTENT);
        drop(reader);
        assert_eq!(
            (budget.bytes.used(), budget.sources.used()),
            ((3 + lost) * EXTENT, lost)
        );
    }
    assert_eq!(
        budget.bytes.reserve(BOTH).err(),
        Some(RingRefusedReason::LimitReached)
    );
    assert_eq!(
        reserve(grant(), &budget, CAPACITY, || Ok(())).err(),
        Some(Failure::Budget)
    );
    assert_eq!(budget.sources.used(), 4);
}

#[derive(Default)]
struct Supplied(VecDeque<u8>);

impl Input for Supplied {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        if self.0.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.0.read_vectored(to)
    }
}

fn offer(frame: u64, now: Instant) -> Offer {
    Offer {
        layout: WindowImageLayout {
            frame,
            size: Size {
                width: 1,
                height: 1,
            },
            stride: 4,
            format: 1,
        },
        damage: Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        },
        deadline: now + Duration::from_secs(2),
    }
}

fn finish(rx: &mut Receiver<Supplied>, frame: u64, now: Instant, colour: u8) {
    let scope = rx.grant.scope;
    let data = &mut rx.input.as_mut().unwrap().0;
    data.extend(frame.to_le_bytes());
    data.extend(4_u64.to_le_bytes());
    let pixel = [colour, 1, 2, 255];
    data.extend(pixel);
    // A circular buffer can return just the first contiguous part.
    for _ in 0..20 {
        if rx.turn(scope, now) != Ok(Step::Progress) {
            break;
        }
    }
    assert_eq!(rx.turn(scope, now), Ok(Step::Complete));
    rx.publish(scope).unwrap();
    let shown = rx
        .reference(scope, EngineInstance::next().unwrap())
        .unwrap();
    assert_eq!(shown.bytes(), pixel);
}

#[test]
fn a_blocked_copy_and_then_a_retiring_reader_do_not_hold_the_other_bar() {
    let budget = accounts(BOTH, 2);
    let [one, two] = fund(&budget);
    let [mut a, mut b] = [one.bar, two.bar].map(|funds| {
        Receiver::from_supplied(Supplied::default(), funds, |pixels| pixels.len(), || {}).unwrap()
    });
    let now = Instant::now();
    let left = a.grant.scope;
    let right = b.grant.scope;
    assert_ne!(left.target, right.target);
    assert_ne!(one.popout.grant.scope.target, two.popout.grant.scope.target);
    assert_eq!(a.begin(right, offer(1, now), now), Err(Failure::Stale));
    a.begin(left, offer(1, now), now).unwrap();
    assert_eq!(a.turn(left, now), Ok(Step::Waiting));
    b.begin(right, offer(1, now), now).unwrap();
    finish(&mut b, 1, now, 101);
    finish(&mut a, 1, now, 51);
    let held = a.reference(left, EngineInstance::next().unwrap()).unwrap();
    a.begin(left, offer(2, now), now).unwrap();
    finish(&mut a, 2, now, 52);
    assert_eq!(a.begin(left, offer(3, now), now), Err(Failure::Busy));
    for n in 2..=4 {
        b.begin(right, offer(n, now), now).unwrap();
        finish(&mut b, n, now, 100 + n as u8);
    }
    assert_eq!(held.bytes(), [51, 1, 2, 255]);
    drop(held);
    a.begin(left, offer(3, now), now).unwrap();
    finish(&mut a, 3, now, 53);
}
