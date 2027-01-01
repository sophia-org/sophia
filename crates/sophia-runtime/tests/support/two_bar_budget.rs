use super::*;

fn minimum() -> ContentLimits {
    let mut limits = ContentLimits::prototype(G);
    limits.max_resource_ids = 4;
    limits.max_live_resources = 4;
    limits.max_open_transfers = 2;
    limits.max_resource_bytes = 8;
    limits.max_staging_bytes = 16;
    limits.max_resident_bytes = 32;
    limits.max_retiring_bytes = 32;
    limits.max_control_records = 6;
    limits
}

fn release(store: &mut Store, id: Key) {
    retire(store, id);
    drain(store, id);
    store.confirm_isb_release(id).unwrap();
}

#[test]
fn a_third_name_cannot_displace_the_siblings_second_name() {
    for protected in [false, true] {
        let mut s = if protected {
            Store::new_two_bars(minimum()).unwrap()
        } else {
            Store::new(minimum()).unwrap()
        };
        let (mut a, mut b, _) = setup();
        let (mut t, ka, kb) = bindings();
        a.complete(&mut s, &mut t, ka, 1, k(1, 1));
        b.complete(&mut s, &mut t, kb, 2, k(2, 1));
        a.complete(&mut s, &mut t, ka, 3, k(3, 1));
        release(&mut s, k(1, 1));
        if protected {
            let before = s.usage();
            assert_eq!(
                a.admit(&mut s, &mut t, ka, 4, k(4, 1)).err(),
                Some(Failure::Budget)
            );
            assert_eq!(s.usage(), before);
            assert!(s.take_event().is_none());
            b.complete(&mut s, &mut t, kb, 4, k(4, 1));
            a.complete(&mut s, &mut t, ka, 5, k(1, 2));
        } else {
            // Shared store control: two live places are free, but B is stuck.
            a.complete(&mut s, &mut t, ka, 4, k(4, 1));
            release(&mut s, k(3, 1));
            assert_eq!(s.usage().backing, 16);
            assert_eq!(
                b.admit(&mut s, &mut t, kb, 5, k(5, 1)).err(),
                Some(Failure::Budget)
            );
        }
    }
}

#[test]
fn live_places_survive_retirement_until_confirmed_even_with_spare_names() {
    let mut limits = minimum();
    limits.max_resource_ids = 5;
    let mut s = Store::new_two_bars(limits).unwrap();
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    a.complete(&mut s, &mut t, ka, 3, k(3, 1));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 4, k(4, 1)).err(),
        Some(Failure::Budget)
    );
    let held = s.lease(G, k(1, 1)).unwrap();
    retire(&mut s, k(1, 1));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 4, k(4, 1)).err(),
        Some(Failure::Budget)
    );
    drop(held);
    drain(&mut s, k(1, 1));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 4, k(4, 1)).err(),
        Some(Failure::Budget)
    );
    b.complete(&mut s, &mut t, kb, 4, k(4, 1));
    s.confirm_isb_release(k(1, 1)).unwrap();
    a.complete(&mut s, &mut t, ka, 5, k(5, 1));
}

#[test]
fn preflight_refuses_short_budgets_before_any_source_is_needed() {
    for (name, limits) in [
        (
            "live",
            ContentLimits {
                max_live_resources: 3,
                ..minimum()
            },
        ),
        (
            "live and names",
            ContentLimits {
                max_live_resources: 3,
                max_resource_ids: 3,
                ..minimum()
            },
        ),
        (
            "transfers",
            ContentLimits {
                max_open_transfers: 1,
                ..minimum()
            },
        ),
        (
            "staging",
            ContentLimits {
                max_staging_bytes: 15,
                ..minimum()
            },
        ),
        (
            "resident",
            ContentLimits {
                max_resident_bytes: 31,
                ..minimum()
            },
        ),
        (
            "retiring",
            ContentLimits {
                max_retiring_bytes: 31,
                ..minimum()
            },
        ),
        (
            "responses",
            ContentLimits {
                max_control_records: 5,
                ..minimum()
            },
        ),
    ] {
        assert!(Store::new(limits.clone()).is_ok(), "{name}");
        assert_eq!(
            Store::new_two_bars(limits).err(),
            Some(ContentStoreError::Budget),
            "{name}"
        );
    }
    // Three names with four live places also violates the base profile.
    assert_eq!(
        Store::new_two_bars(ContentLimits {
            max_resource_ids: 3,
            ..minimum()
        })
        .err(),
        Some(ContentStoreError::Malformed)
    );
    let s = Store::new_two_bars(minimum()).unwrap();
    assert!(s.quiescent());
    assert_eq!(s.usage(), ContentMemoryUsage::default());
}

#[test]
fn both_sources_reach_the_exact_copy_and_retirement_bounds() {
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new_two_bars(minimum()).unwrap();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    let left = a.admit(&mut s, &mut t, ka, 3, k(3, 1)).unwrap();
    let right = b.admit(&mut s, &mut t, kb, 4, k(4, 1)).unwrap();
    assert_eq!(s.usage().backing, 16);
    let (ra, la) = a.issue(&mut s, &t, ka, &left).unwrap();
    let (rb, lb) = b.issue(&mut s, &t, kb, &right).unwrap();
    assert_eq!(
        (
            s.usage().staging,
            s.usage().reserved_resident,
            s.usage().backing
        ),
        (16, 16, 32)
    );
    b.finish(&mut s, 4, k(4, 1), rb);
    t.settle_loan(lb).unwrap();
    a.finish(&mut s, 3, k(3, 1), ra);
    t.settle_loan(la).unwrap();
    assert_eq!((s.usage().staging, s.usage().resident), (0, 32));
    let held = [1, 2, 3, 4].map(|id| s.lease(G, k(id, 1)).unwrap());
    for id in 1..=4 {
        retire(&mut s, k(id, 1));
    }
    assert!(s.take_event().is_none());
    assert_eq!((s.usage().retiring, s.usage().backing), (32, 32));
    for (id, lease) in (1..=4).zip(held) {
        drop(lease);
        drain(&mut s, k(id, 1));
        s.confirm_isb_release(k(id, 1)).unwrap();
    }
    assert!(s.quiescent());
    assert_eq!(s.usage(), ContentMemoryUsage::default());
}

#[test]
fn either_sibling_can_cycle_while_the_other_waits_copies_and_holds_a_reader() {
    for reverse in [false, true] {
        let (mut a, mut b, _) = setup();
        let (mut t, mut ka, mut kb) = bindings();
        if reverse {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut ka, &mut kb);
        }
        let mut s = Store::new_two_bars(minimum()).unwrap();
        a.complete(&mut s, &mut t, ka, 1, k(1, 1));
        b.complete(&mut s, &mut t, kb, 2, k(2, 1));
        let held = s.lease(G, k(1, 1)).unwrap().into_cpu().ok().unwrap();
        let ticket = a.admit(&mut s, &mut t, ka, 3, k(3, 1)).unwrap();
        let mut previous = k(2, 1);
        let mut copy = None;
        for i in 0..64 {
            if i == 16 {
                copy = Some(a.issue(&mut s, &t, ka, &ticket).unwrap());
            }
            if i == 32 {
                let (request, loan) = copy.take().unwrap();
                a.finish(&mut s, 3, k(3, 1), request);
                t.settle_loan(loan).unwrap();
                retire(&mut s, k(1, 1));
            }
            let next = if i % 2 == 0 {
                k(4, 1 + i / 2)
            } else {
                k(2, 2 + i / 2)
            };
            b.complete(&mut s, &mut t, kb, 4 + i, next);
            release(&mut s, previous);
            previous = next;
            assert_eq!(held.bytes(), [1; 8]);
        }
        drop(held);
        drain(&mut s, k(1, 1));
        assert_eq!(
            a.admit(&mut s, &mut t, ka, 68, k(1, 2)).err(),
            Some(Failure::Busy)
        );
        // No release confirmation passes the outstanding one.
        b.complete(&mut s, &mut t, kb, 68, k(4, 33));
        s.confirm_isb_release(k(1, 1)).unwrap();
        release(&mut s, previous);
        a.complete(&mut s, &mut t, ka, 69, k(1, 2));
    }
}

#[test]
fn refusal_before_custody_preserves_both_shares_and_cancellation_keeps_the_name() {
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new_two_bars(minimum()).unwrap();
    for role in [OutputPanelRole::Popout, OutputPanelRole::Overlay] {
        let child = OutputPanelTarget { role, ..ka };
        assert_eq!(
            a.admit(&mut s, &mut t, child, 1, k(1, 1)).err(),
            Some(Failure::Invalid)
        );
    }
    assert_eq!(
        s.begin_isb(tx(1), Lane::upload(1, k(1, 1)).description, 99),
        Err(ContentStoreError::Stale)
    );
    let held = t.begin_loan(ka.binding).unwrap();
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 1, k(1, 1)).err(),
        Some(Failure::Busy)
    );
    assert_eq!(s.usage(), ContentMemoryUsage::default());
    assert!(s.quiescent());
    t.settle_loan(held).unwrap();

    let ticket = a.admit(&mut s, &mut t, ka, 1, k(1, 1)).unwrap();
    t.settle_loan(a.rx.cancel_output(&mut s, &ticket).unwrap())
        .unwrap();
    assert!(s.quiescent());
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    b.complete(&mut s, &mut t, kb, 3, k(3, 1));
    release(&mut s, k(2, 1));
    assert_eq!(
        b.admit(&mut s, &mut t, kb, 4, k(4, 1)).err(),
        Some(Failure::Budget)
    );
    a.complete(&mut s, &mut t, ka, 4, k(4, 1));
    a.complete(&mut s, &mut t, ka, 5, k(1, 2));
}

#[test]
fn sparse_ids_cannot_skip_the_remaining_names() {
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new_two_bars(minimum()).unwrap();
    let last = u64::MAX;
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 1, k(last - 2, 1)).err(),
        Some(Failure::Budget)
    );
    a.complete(&mut s, &mut t, ka, 1, k(last - 3, 1));
    a.complete(&mut s, &mut t, ka, 2, k(last - 2, 1));
    b.complete(&mut s, &mut t, kb, 3, k(last - 1, 1));
    b.complete(&mut s, &mut t, kb, 4, k(last, 1));
}

#[test]
fn three_shared_places_block_issue_until_the_other_release_is_confirmed() {
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new(ContentLimits {
        max_live_resources: 3,
        ..minimum()
    })
    .unwrap();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    a.complete(&mut s, &mut t, ka, 3, k(3, 1));
    let held = s.lease(G, k(1, 1)).unwrap();
    retire(&mut s, k(1, 1));
    let next = b.admit(&mut s, &mut t, kb, 4, k(4, 1)).unwrap();
    assert_eq!(b.issue(&mut s, &t, kb, &next), Err(Failure::Budget));
    drop(held);
    drain(&mut s, k(1, 1));
    assert_eq!(b.issue(&mut s, &t, kb, &next), Err(Failure::Budget));
    s.confirm_isb_release(k(1, 1)).unwrap();
    let (request, loan) = b.issue(&mut s, &t, kb, &next).unwrap();
    b.finish(&mut s, 4, k(4, 1), request);
    t.settle_loan(loan).unwrap();
}

fn with_popout() -> ContentLimits {
    ContentLimits {
        max_resource_ids: 8,
        max_live_resources: 6,
        max_resident_bytes: 48,
        max_retiring_bytes: 48,
        max_control_records: 8,
        ..minimum()
    }
}

fn popout(parent: OutputPanelTarget, id: u64) -> OutputPanelTarget {
    OutputPanelTarget {
        allocation: ContentAllocationId { id, generation: 1 },
        role: OutputPanelRole::Popout,
        ..parent
    }
}

#[test]
fn popout_handoff_waits_for_copy_reader_and_release_while_both_bars_progress() {
    let (mut a, mut b, _) = setup();
    let (mut p, mut q, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let (pa, pb) = (popout(ka, 3), popout(kb, 4));
    let ticket = p.admit(&mut s, &mut t, pa, 1, k(1, 1)).unwrap();
    assert_eq!(
        q.admit(&mut s, &mut t, pb, 2, k(2, 1)).err(),
        Some(Failure::Busy)
    );
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 2, k(2, 1)).err(),
        Some(Failure::Busy)
    );
    let (request, loan) = p.issue(&mut s, &t, pa, &ticket).unwrap();
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    assert_eq!(
        q.admit(&mut s, &mut t, pb, 3, k(3, 1)).err(),
        Some(Failure::Busy)
    );
    p.finish(&mut s, 1, k(1, 1), request);
    t.settle_loan(loan).unwrap();
    a.complete(&mut s, &mut t, ka, 3, k(3, 1));
    p.complete(&mut s, &mut t, pa, 4, k(4, 1));
    a.complete(&mut s, &mut t, ka, 5, k(5, 1));
    b.complete(&mut s, &mut t, kb, 6, k(6, 1));
    assert_eq!(s.usage().backing, 48);
    let held = s.lease(G, k(1, 1)).unwrap();
    retire(&mut s, k(1, 1));
    release(&mut s, k(4, 1));
    assert_eq!(
        q.admit(&mut s, &mut t, pb, 7, k(7, 1)).err(),
        Some(Failure::Busy)
    );
    assert_eq!(
        p.admit(&mut s, &mut t, popout(ka, 5), 7, k(7, 1)).err(),
        Some(Failure::Busy)
    );
    drop(held);
    drain(&mut s, k(1, 1));
    assert_eq!(
        q.admit(&mut s, &mut t, pb, 7, k(7, 1)).err(),
        Some(Failure::Busy)
    );
    s.confirm_isb_release(k(1, 1)).unwrap();
    assert_eq!(
        q.admit(&mut s, &mut t, pb, 7, k(1, 2)).err(),
        Some(Failure::Stale)
    );
    q.complete(&mut s, &mut t, pb, 7, k(7, 1));
    q.complete(&mut s, &mut t, pb, 8, k(8, 1));
    release(&mut s, k(7, 1));
    release(&mut s, k(8, 1));
    p.complete(&mut s, &mut t, popout(ka, 6), 9, k(1, 2));
}

#[test]
fn popout_staging_and_permanent_names_are_reserved_before_admission() {
    for limits in [
        ContentLimits {
            max_resource_ids: 7,
            ..with_popout()
        },
        ContentLimits {
            max_live_resources: 5,
            ..with_popout()
        },
        ContentLimits {
            max_staging_bytes: 15,
            ..with_popout()
        },
        ContentLimits {
            max_open_transfers: 1,
            ..with_popout()
        },
        ContentLimits {
            max_control_records: 7,
            ..with_popout()
        },
        ContentLimits {
            max_resident_bytes: 47,
            ..with_popout()
        },
        ContentLimits {
            max_retiring_bytes: 47,
            ..with_popout()
        },
    ] {
        assert_eq!(
            Store::new_two_bars_with_popout(limits).err(),
            Some(ContentStoreError::Budget)
        );
    }
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let mut s = Store::new_two_bars_with_popout(ContentLimits {
        max_resource_ids: 16,
        ..with_popout()
    })
    .unwrap();
    let pa = popout(ka, 3);
    let pb = popout(kb, 4);
    assert_eq!(
        a.admit(&mut s, &mut t, pa, 1, k(u64::MAX - 6, 1)).err(),
        Some(Failure::Budget)
    );
    for n in 1..=2 {
        let ticket = a.admit(&mut s, &mut t, pa, n, k(n, 1)).unwrap();
        let loan = a.rx.cancel_output(&mut s, &ticket).unwrap();
        assert!(!s.popout_drained(&t));
        assert_eq!(
            b.admit(&mut s, &mut t, pb, n + 1, k(n + 1, 1)).err(),
            Some(Failure::Busy)
        );
        t.settle_loan(loan).unwrap();
        assert!(s.popout_drained(&t));
    }
    assert_eq!(
        a.admit(&mut s, &mut t, pa, 3, k(3, 1)).err(),
        Some(Failure::Budget)
    );
    assert_eq!(s.usage(), ContentMemoryUsage::default());
    b.complete(&mut s, &mut t, pb, 3, k(3, 1));
    a.complete(&mut s, &mut t, ka, 4, k(4, 1));
}

#[test]
fn drain_follows_an_exact_retiring_binding_through_both_roles_and_confirmation() {
    for child in [false, true] {
        let (mut a, mut b, _) = setup();
        let (mut t, ka, kb) = bindings();
        let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
        let site = if child { popout(ka, 3) } else { ka };
        let key = ka.binding;
        assert!(s.output_drained(&t, key));
        b.complete(&mut s, &mut t, kb, 1, k(1, 1));
        let ticket = a.admit(&mut s, &mut t, site, 2, k(2, 1)).unwrap();
        assert!(!s.output_drained(&t, key));
        let (request, loan) = a.issue(&mut s, &t, site, &ticket).unwrap();
        assert!(!s.output_drained(&t, key));
        a.finish(&mut s, 2, k(2, 1), request);
        t.settle_loan(loan).unwrap();
        let held = s.lease(G, k(2, 1)).unwrap();
        let facts = ContentOutputFacts {
            grant: G,
            facts_generation: 2,
            outputs: vec![],
        };
        t.publish(&facts, |_| OutputEligibility::Eligible, |_| true)
            .unwrap();
        assert!(!s.output_drained(&t, key));
        retire(&mut s, k(2, 1));
        assert!(!s.output_drained(&t, key));
        drop(held);
        drain(&mut s, k(2, 1));
        assert!(!s.output_drained(&t, key));
        s.confirm_isb_release(k(2, 1)).unwrap();
        assert!(s.output_drained(&t, key));
        assert!(!s.output_drained(&t, kb.binding));
        t.settle_retirement(key, |_| true).unwrap();
        assert!(!s.output_drained(&t, key));
    }
}

#[test]
fn cancellation_keeps_a_retiring_source_busy_until_the_loan_settles() {
    let (mut a, _, _) = setup();
    let (mut t, ka, _) = bindings();
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let ticket = a.admit(&mut s, &mut t, ka, 1, k(1, 1)).unwrap();
    let loan = a.rx.cancel_output(&mut s, &ticket).unwrap();
    t.publish(
        &ContentOutputFacts {
            grant: G,
            facts_generation: 2,
            outputs: vec![],
        },
        |_| OutputEligibility::Eligible,
        |_| true,
    )
    .unwrap();
    assert!(!s.output_drained(&t, ka.binding));
    t.settle_loan(loan).unwrap();
    assert!(s.output_drained(&t, ka.binding));
}

#[test]
fn owner_retires_each_accepted_picture_once_on_its_original_transaction() {
    let (mut a, mut b, _) = setup();
    let (mut t, ka, kb) = bindings();
    let pa = popout(ka, 3);
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let bar = k(1, 1);
    let child = k(2, 1);
    let other = k(3, 1);
    a.complete(&mut s, &mut t, ka, 11, bar);
    a.complete(&mut s, &mut t, pa, 12, child);
    b.complete(&mut s, &mut t, kb, 13, other);
    let wrong = OutputBindingKey {
        binding_generation: ka.binding.binding_generation + 1,
        ..ka.binding
    };
    let stale = ContentAllocationId {
        generation: 2,
        ..pa.allocation
    };
    assert!(s.output_resource_matches(ka.binding, ka.allocation, bar));
    assert!(!s.output_resource_matches(ka.binding, ka.allocation, k(1, 2)));
    assert!(!s.output_resource_matches(ka.binding, ka.allocation, child));
    assert!(!s.output_resource_matches(wrong, pa.allocation, child));
    assert!(!s.output_resource_matches(ka.binding, stale, child));
    s.retire_output(wrong).unwrap();
    s.retire_output_allocation(ka.binding, stale).unwrap();
    let held = s.lease(G, child).unwrap();
    s.retire_output_allocation(ka.binding, pa.allocation)
        .unwrap();
    assert!(s.lease(G, child).is_err());
    assert!(s.lease(G, bar).is_ok());
    assert!(s.take_event().is_none());
    s.retire_output(ka.binding).unwrap();
    s.retire_output(ka.binding).unwrap();
    assert_eq!(s.usage().retiring, 16);
    let release = s.take_event().unwrap();
    assert_eq!(release.transaction, tx(11));
    assert!(matches!(release.record, ShellContentRecord::ResourceReleased(r) if r.resource == bar));
    assert!(s.output_resource_matches(ka.binding, ka.allocation, bar));
    s.confirm_isb_release(bar).unwrap();
    assert!(!s.output_resource_matches(ka.binding, ka.allocation, bar));
    assert!(!s.output_drained(&t, ka.binding));
    drop(held);
    s.collect();
    let release = s.take_event().unwrap();
    assert_eq!(release.transaction, tx(12));
    assert!(
        matches!(release.record, ShellContentRecord::ResourceReleased(r) if r.resource == child)
    );
    s.confirm_isb_release(child).unwrap();
    assert!(s.output_drained(&t, ka.binding));
    assert!(s.lease(G, other).is_ok());
    assert_eq!(s.usage().resident, 8);
    assert_eq!(s.usage().retiring, 0);
    assert!(s.take_event().is_none());
}

#[test]
fn owner_retirement_preflights_both_roles_before_moving_a_charge() {
    let (mut a, _, _) = setup();
    let (mut t, ka, _) = bindings();
    let mut limits = with_popout();
    limits.max_retiring_bytes = 8;
    let mut s = Store::new(limits).unwrap();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    a.complete(&mut s, &mut t, popout(ka, 3), 2, k(2, 1));
    let before = s.usage();
    assert_eq!(s.retire_output(ka.binding), Err(ContentStoreError::Budget));
    assert_eq!(s.usage(), before);
    assert!(s.lease(G, k(1, 1)).is_ok());
    assert!(s.lease(G, k(2, 1)).is_ok());
    assert!(s.take_event().is_none());
}

#[test]
fn retiring_both_roles_preserves_a_prior_explicit_retire_and_a_reused_name() {
    let (mut a, _, _) = setup();
    let (mut t, ka, _) = bindings();
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let old = popout(ka, 3);
    let next = popout(ka, 4);
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    a.complete(&mut s, &mut t, old, 2, k(2, 1));
    let held = s.lease(G, k(1, 1)).unwrap();
    retire(&mut s, k(1, 1));
    s.retire_output(ka.binding).unwrap();
    assert_eq!(s.take_event().unwrap().transaction, tx(2));
    s.confirm_isb_release(k(2, 1)).unwrap();
    drop(held);
    s.collect();
    assert_eq!(s.take_event().unwrap().transaction, tx(1001));
    s.confirm_isb_release(k(1, 1)).unwrap();
    a.complete(&mut s, &mut t, next, 3, k(2, 2));
    assert!(!s.output_resource_matches(ka.binding, old.allocation, k(2, 1)));
    s.retire_output_allocation(ka.binding, old.allocation)
        .unwrap();
    assert!(s.output_resource_matches(ka.binding, next.allocation, k(2, 2)));
    assert!(s.lease(G, k(2, 2)).is_ok());
}

#[test]
fn a_retire_racing_binding_loss_never_replaces_the_owners_release_transaction() {
    let (mut a, mut b, _) = setup();
    let (mut table, ka, kb) = bindings();
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let child = popout(ka, 3);
    a.complete(&mut s, &mut table, ka, 11, k(1, 1));
    a.complete(&mut s, &mut table, child, 12, k(2, 1));
    b.complete(&mut s, &mut table, kb, 13, k(3, 1));
    let request = |id| ContentResourceRetire {
        grant: G,
        resource: k(id, 1),
    };
    let facts = ContentOutputFacts {
        grant: G,
        facts_generation: 2,
        outputs: vec![],
    };
    s.retire_output_request(tx(991), &request(3), &table)
        .unwrap();
    table
        .publish(&facts, |_| OutputEligibility::Eligible, |_| true)
        .unwrap();
    assert_eq!(s.take_event().unwrap().transaction, tx(991));
    s.confirm_isb_release(k(3, 1)).unwrap();
    for id in [1, 2, 3] {
        s.retire_output_request(tx(992), &request(id), &table)
            .unwrap();
    }
    assert_eq!(s.usage().retiring, 0);
    assert!(s.take_event().is_none());
    let held = s.lease(G, k(2, 1)).unwrap();
    s.retire_output(ka.binding).unwrap();
    s.retire_output_request(tx(993), &request(2), &table)
        .unwrap();
    let release = s.take_event().unwrap();
    assert_eq!(release.transaction, tx(11));
    s.confirm_isb_release(k(1, 1)).unwrap();
    s.retire_output_request(tx(994), &request(1), &table)
        .unwrap();
    let mut foreign = request(1);
    foreign.grant.connection_epoch += 1;
    let mut future = request(1);
    future.resource.generation += 1;
    for (transaction, value) in [
        (tx(0), request(1)),
        (tx(995), foreign),
        (tx(996), future),
        (tx(997), request(7)),
    ] {
        assert_eq!(
            s.retire_output_request(transaction, &value, &table),
            Err(ContentStoreError::Stale)
        );
    }
    drop(held);
    s.collect();
    assert_eq!(s.take_event().unwrap().transaction, tx(12));
    s.confirm_isb_release(k(2, 1)).unwrap();
    assert!(s.output_drained(&table, ka.binding));
    table.settle_retirement(ka.binding, |_| true).unwrap();
    assert_eq!(
        s.retire_output_request(tx(998), &request(1), &table),
        Err(ContentStoreError::Stale)
    );
    assert!(s.take_event().is_none());
}

#[test]
fn a_cancelled_waiting_offer_never_counts_as_a_retiring_picture() {
    let (mut a, _, _) = setup();
    let (mut table, ka, _) = bindings();
    let mut s = Store::new_two_bars_with_popout(with_popout()).unwrap();
    let resource = k(1, 1);
    let ticket = a.admit(&mut s, &mut table, ka, 1, resource).unwrap();
    table
        .publish(
            &ContentOutputFacts {
                grant: G,
                facts_generation: 2,
                outputs: vec![],
            },
            |_| OutputEligibility::Eligible,
            |_| true,
        )
        .unwrap();
    let request = ContentResourceRetire { grant: G, resource };
    assert_eq!(
        s.retire_output_request(tx(9), &request, &table),
        Err(ContentStoreError::Stale)
    );
    let loan = a.rx.cancel_output(&mut s, &ticket).unwrap();
    table.settle_loan(loan).unwrap();
    s.retire_output(ka.binding).unwrap();
    assert_eq!(
        s.retire_output_request(tx(10), &request, &table),
        Err(ContentStoreError::Stale)
    );
    assert!(s.take_event().is_none());
}
