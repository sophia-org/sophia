use super::image_charge;

#[test]
fn destination_charge_covers_both_the_contract_and_the_mapping() {
    let a = 1920 * 24 * 4;
    let b = 2560 * 24 * 4;
    assert_eq!(image_charge(a, 0), 188_416);
    assert_eq!(image_charge(a, 184_320), 188_416);
    assert_eq!(image_charge(a, 196_608), 196_608);
    assert_eq!(image_charge(b, 245_760), 249_856);
    assert_eq!(image_charge(b, 262_144), 262_144);
}

#[test]
#[cfg(target_os = "linux")]
fn live_geometry_drives_the_plan_and_one_queue_survives_any_output_count() {
    use super::{Failure, PanelPlan};
    use sophia_linux_peer::ResidentPixels;
    const Q: u64 = 212992;
    for dims in [
        vec![(1u32, 1u32)],
        vec![(3840, 24)],
        vec![(7680, 24)],
        vec![(7680, 48), (3840, 36), (1920, 24)],
        vec![(8192, 32), (2160, 48)],
    ] {
        let got = PanelPlan::new(dims.iter().copied(), Q).unwrap();
        assert_eq!(got.images, 2 * dims.len());
        assert_eq!(got.queue, Q);
        let mut native = 0;
        let mut charge = Q;
        for (w, h) in dims {
            let n = (w * h * 4) as usize;
            let extent = ResidentPixels::extent(n).unwrap() as u64;
            native += extent * 2;
            charge += 2 * extent.max((n as u64).next_multiple_of(4096) + 4096);
        }
        assert_eq!(got.locked, native);
        assert_eq!(got.charge, charge);
    }
    for bad in [(0, 1), (1, 0), (u32::MAX, 2), (8192, 129), (7680, 4320)] {
        assert_eq!(PanelPlan::new([(1920, 24), bad], Q), Err(Failure::Invalid));
    }
    assert_eq!(PanelPlan::new([], Q), Err(Failure::Invalid));
}

#[cfg(target_os = "linux")]
fn grants() -> [super::Grant; 2] {
    use super::{Grant, Scope, SurfaceId, Target};
    [1920, 2560].map(|width| Grant {
        scope: Scope {
            connection: 1,
            grant: 2,
            channel: 3,
            target: Target::Component(SurfaceId::new(width as u32, 1)),
        },
        max_width: width,
        max_height: 24,
        capacity: width as usize * 24 * 4,
        queue_bytes: 131072,
    })
}

#[test]
#[cfg(target_os = "linux")]
fn one_stream_is_paid_once_and_images_return_their_own_shares() {
    use super::{Funding, ImageBudget, PanelPlan};
    let grants = grants();
    let plan = PanelPlan::new([(1920, 24), (2560, 24)], grants[0].queue_bytes).unwrap();
    let root = ImageBudget::new(plan.charge);
    let owner = root.within(plan.charge);
    let [left, right] = Funding::resident(grants, &owner, None).unwrap();
    assert_eq!((root.used(), owner.used()), (plan.charge, plan.charge));
    assert!(root.within(plan.charge).reserve(1).is_err());
    let held = right.allowance as u64;
    drop(left);
    assert_eq!(root.used(), plan.queue + 2 * held);
    let [reader, spare] = right.destinations;
    drop(spare);
    assert_eq!(owner.used(), plan.queue + held);
    drop(right.queue);
    assert_eq!((root.used(), owner.used()), (held, held));
    drop(reader);
    assert_eq!((root.used(), owner.used()), (0, 0));
}

#[test]
#[cfg(target_os = "linux")]
fn missing_last_return_place_gives_back_the_first_three_and_all_bytes() {
    use super::{Failure, Funding, ImageBudget};
    let root = ImageBudget::new(2 << 20);
    let owner = root.within(2 << 20);
    let mut held: Vec<_> = std::iter::from_fn(|| root.release_place())
        .take(65)
        .collect();
    assert_eq!(held.len(), 64);
    held.truncate(61);
    assert!(matches!(
        Funding::resident(grants(), &owner, None),
        Err(Failure::Budget)
    ));
    assert_eq!((root.used(), owner.used()), (0, 0));
    drop(held.pop());
    let exact = Funding::resident(grants(), &owner, None).unwrap();
    assert!(root.release_place().is_none());
    drop(exact);
    assert_eq!((root.used(), owner.used()), (0, 0));
    assert_eq!(root.take_disposal_fault(), None);
}

#[test]
#[cfg(target_os = "linux")]
fn invalid_second_lane_and_queue_overflow_never_start_the_worker() {
    use super::{Failure, Funding, ImageBudget};
    let root = ImageBudget::new(u64::MAX);
    let [first, last] = grants();
    let mut different = last;
    different.scope.channel += 1;
    let mut excess = last;
    excess.capacity = (4 << 20) + 1;
    let mut mismatch = last;
    mismatch.queue_bytes += 1;
    for pair in [
        [first, different],
        [first, excess],
        [first, mismatch],
        grants().map(|mut g| {
            g.queue_bytes = u64::MAX;
            g
        }),
    ] {
        assert!(matches!(
            Funding::resident(pair, &root, None),
            Err(Failure::Invalid)
        ));
        assert_eq!(root.used(), 0);
        assert!(!root.disposal_started());
    }
}

/// Storage only. No shell negotiation, panel discovery or actual display.
#[test]
#[cfg(target_os = "linux")]
#[ignore = "isolated Linux process with /proc and sufficient existing locked-memory allowance"]
fn mixed_output_storage_is_independent_of_the_two_site_rehearsal() {
    use super::{Failure, Funding, ImageBudget, Input, PanelPlan, Receiver, SurfaceId, Target};
    use std::io;

    struct Idle;
    impl Input for Idle {
        fn try_receive(&mut self, _: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
            panic!("preparing the outputs must not read the producer")
        }
    }
    fn locked() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status
            .lines()
            .find_map(|s| s.strip_prefix("VmLck:"))
            .unwrap();
        line.split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            * 1024
    }
    fn prepare<const N: usize>(sizes: [(u32, u32); N]) {
        let prior = locked();
        let grant = grants()[0];
        let plan = PanelPlan::new(sizes, grant.queue_bytes).unwrap();
        let lanes: [_; N] = std::array::from_fn(|i| {
            let mut g = grant;
            let (width, height) = sizes[i];
            g.capacity = (width * height * 4) as usize;
            g.max_width = width as i32;
            g.max_height = height as i32;
            g.scope.target = Target::Component(SurfaceId::new(i as u32, 1));
            g
        });
        let budget = ImageBudget::new(plan.charge);
        let short = budget.within(plan.charge - 1);
        assert!(matches!(
            Funding::resident(lanes, &short, None),
            Err(Failure::Budget)
        ));
        assert_eq!((locked(), budget.used(), short.used()), (prior, 0, 0));
        assert!(!budget.disposal_started());

        let paid = Funding::resident(lanes, &budget, None).unwrap();
        let receivers = paid.map(|lane| Receiver::resident_on(Idle, lane, || {}).unwrap());
        assert_eq!(
            (locked() - prior, budget.used()),
            (plan.locked, plan.charge)
        );
        eprintln!(
            "storage only outputs={N} locked={} queue={} charge={}",
            plan.locked, plan.queue, plan.charge
        );
        drop(receivers);
        assert_eq!((locked(), budget.used()), (prior, 0));
    }
    prepare([(3840, 24)]);
    prepare([(1920, 24), (3840, 24), (7680, 48)]);
}

#[test]
#[cfg(target_os = "linux")]
fn prepaid_stream_must_match_the_amount_and_owning_branch() {
    use super::{Failure, Funding, ImageBudget, PanelPlan};
    use std::sync::Arc;
    let grants = grants();
    let plan = PanelPlan::new([(1920, 24), (2560, 24)], grants[0].queue_bytes).unwrap();
    let root = ImageBudget::new(plan.charge);
    let owner = root.within(plan.charge);
    let sibling = root.within(plan.charge);
    let images = owner.within(plan.charge - plan.queue);
    for (account, size) in [
        (&sibling, plan.queue),
        (&owner, plan.queue - 1),
        (&owner, plan.queue + 1),
    ] {
        let wrong = super::QueueCharge::local(account.reserve(size).unwrap());
        assert!(matches!(
            Funding::resident(grants, &images, Some(&wrong)),
            Err(Failure::Invalid)
        ));
        assert_eq!(root.used(), size);
    }
    let debit = super::QueueCharge::local(owner.reserve(plan.queue).unwrap());
    let both = Funding::resident(grants, &images, Some(&debit)).unwrap();
    assert_eq!(root.used(), plan.charge);
    assert!(both.iter().all(|lane| Arc::ptr_eq(&debit, &lane.queue)));
    drop(both);
    assert_eq!(root.used(), plan.queue);
    drop(debit);
    assert_eq!(root.used(), 0);
}
