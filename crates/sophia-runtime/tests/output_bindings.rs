#![cfg(feature = "experimental-output-bindings")]

use sophia_engine::OutputLogicalGeometry;
use sophia_protocol::{
    ContentGrant, ContentOutputFacts, ContentOutputFactsEntry, ContentOutputId, OutputId, Rect,
    Size,
};
use sophia_runtime::{
    OutputBindingError::*,
    OutputBindingKey,
    OutputBindingRow::{self, *},
    OutputBindings, OutputBindingsSnapshot,
    OutputEligibility::{self, *},
    UnboundReason,
};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 6,
    content_grant_epoch: 7,
};

fn entry(id: u64) -> ContentOutputFactsEntry {
    ContentOutputFactsEntry {
        output: ContentOutputId { id, generation: 1 },
        local_width: 1920,
        local_height: 1080,
        scale_numerator: 1,
        scale_denominator: 1,
        scale_generation: 1,
    }
}

fn facts(generation: u64, ids: &[u64]) -> ContentOutputFacts {
    ContentOutputFacts {
        grant: GRANT,
        facts_generation: generation,
        outputs: ids.iter().copied().map(entry).collect(),
    }
}

fn eligible(_: &ContentOutputFactsEntry) -> OutputEligibility {
    Eligible
}

fn accepted(_: &OutputBindingsSnapshot) -> bool {
    true
}
fn unexpected(_: &OutputBindingsSnapshot) -> bool {
    panic!("unexpected publication")
}

fn start(ids: &[u64]) -> OutputBindings {
    let mut state = OutputBindings::new(GRANT).unwrap();
    state.publish(&facts(1, ids), eligible, accepted).unwrap();
    state
}

fn row(state: &OutputBindings, id: u64) -> OutputBindingRow {
    let rows = &state.snapshot().unwrap().rows;
    let mut matching = rows.iter().filter(|r| r.output().id == id);
    let result = *matching.next().unwrap();
    assert_eq!(matching.next(), None);
    result
}

fn bound(state: &OutputBindings, id: u64) -> OutputBindingKey {
    let Bound(key) = row(state, id) else {
        panic!("not bound")
    };
    assert!(state.current(key));
    key
}

#[test]
fn position_is_local_and_moves_do_not_republish_or_spend_generations() {
    let mut state = OutputBindings::new(GRANT).unwrap();
    let mut original = None;
    // Project the actual bar rectangles before supplying the local facts.
    for (x, y) in [(1920, 0), (0, 1080), (240, 1200), (-1280, -720)] {
        let mut topology = facts(1, &[1, 2]);
        let mut pixels = Vec::new();
        for (f, (left, top, width, height, scale)) in topology
            .outputs
            .iter_mut()
            .zip([(0, 0, 1920, 1080, 1), (x, y, 1280, 720, 2)])
        {
            let geometry = OutputLogicalGeometry {
                output: OutputId::from_raw(f.output.id),
                logical: Rect {
                    x: left,
                    y: top,
                    width,
                    height,
                },
                pixel_size: Size {
                    width: width * scale,
                    height: height * scale,
                },
                scale: scale as u32,
            };
            let local = geometry.project_rect(geometry.logical).unwrap();
            f.local_width = local.width as u32;
            f.local_height = local.height as u32;
            f.scale_numerator = geometry.scale;
            let bar = geometry
                .project_rect_pixels(Rect {
                    height: 26,
                    ..geometry.logical
                })
                .unwrap();
            assert_eq!((bar.x, bar.y), (0, 0));
            pixels.push((bar.width, bar.height));
        }
        assert_eq!(pixels, [(1920, 26), (2560, 52)]);
        if let Some(previous) = &original {
            topology.outputs.reverse();
            state.publish(&topology, eligible, unexpected).unwrap();
            assert_eq!(state.snapshot(), Some(previous));
        } else {
            state.publish(&topology, eligible, accepted).unwrap();
            original = state.snapshot().cloned();
        }
        assert_ne!(bound(&state, 1).source, bound(&state, 2).source);
        assert_eq!(state.last_issued(), 2);
    }
}

#[test]
fn refused_pair_preserves_the_entire_snapshot_and_both_loans() {
    let mut state = start(&[1, 2]);
    let a = bound(&state, 1);
    let b = bound(&state, 2);
    let la = state.begin_loan(a).unwrap();
    let lb = state.begin_loan(b).unwrap();
    let previous = state.snapshot().unwrap().clone();
    let mut change = facts(2, &[2, 3]);
    change.outputs[0].local_width += 1;
    assert_eq!(
        state.publish(&change, eligible, |next| {
            assert!(next.rows.contains(&Retiring(a)) && next.rows.contains(&Retiring(b)));
            false
        }),
        Err(PublicationFailed)
    );
    assert_eq!(state.snapshot(), Some(&previous));
    assert_eq!(bound(&state, 1), a);
    assert_eq!(bound(&state, 2), b);
    assert_eq!(state.last_issued(), 2);
    state.settle_loan(la).unwrap();
    state.settle_loan(lb).unwrap();
}

#[test]
fn failed_publication_never_issues_a_generation_even_on_first_attach() {
    let mut state = OutputBindings::new(GRANT).unwrap();
    let mut proposed = None;
    assert_eq!(
        state.publish(&facts(1, &[4]), eligible, |next| {
            proposed = Some(next.clone());
            false
        }),
        Err(PublicationFailed)
    );
    assert_eq!(state.snapshot(), None);
    assert_eq!(state.last_issued(), 0);
    state.publish(&facts(1, &[4]), eligible, accepted).unwrap();
    assert_eq!(state.snapshot(), proposed.as_ref());
    let key = bound(&state, 4);
    assert_eq!(key.binding_generation, 1);
    let held = state.begin_loan(key).unwrap();
    let added = facts(2, &[4, 1]);
    assert_eq!(
        state.publish(&added, eligible, |_| false),
        Err(PublicationFailed)
    );
    assert_eq!(state.snapshot(), proposed.as_ref());
    state.publish(&added, eligible, accepted).unwrap();
    assert_eq!(bound(&state, 4), key);
    assert_eq!(bound(&state, 1).binding_generation, 2);
    state.settle_loan(held).unwrap();
}

#[test]
fn unplug_during_a_loan_leaves_the_neighbor_live_and_waits_before_reuse() {
    let mut state = start(&[1, 2, 3]);
    let a = bound(&state, 1);
    let b = bound(&state, 2);
    let loan = state.begin_loan(a).unwrap();
    let other = state.begin_loan(b).unwrap();
    assert_eq!(
        row(&state, 3),
        Unbound(entry(3).output, UnboundReason::AllBound)
    );
    state
        .publish(&facts(2, &[3, 2]), eligible, accepted)
        .unwrap();
    assert_eq!(row(&state, 1), Retiring(a));
    assert!(!state.current(a));
    assert_eq!(state.begin_loan(a), Err(Stale));
    assert_eq!(state.settle_retirement(a, unexpected), Err(LoanHeld));
    assert_eq!(
        row(&state, 3),
        Unbound(entry(3).output, UnboundReason::Settling)
    );
    state
        .publish(&facts(3, &[2, 3, 4]), eligible, accepted)
        .unwrap();
    assert_eq!(bound(&state, 2), b);
    state.settle_loan(other).unwrap();
    let next_other = state.begin_loan(b).unwrap();
    state.settle_loan(loan).unwrap();
    let before = state.snapshot().unwrap().clone();
    assert_eq!(
        state.settle_retirement(a, |_| false),
        Err(PublicationFailed)
    );
    assert_eq!(state.snapshot(), Some(&before));
    assert_eq!(state.last_issued(), 2);
    state.settle_retirement(a, accepted).unwrap();
    let now = state.snapshot().unwrap();
    assert_eq!(now.facts_generation, before.facts_generation);
    assert_eq!(now.bindings_revision, before.bindings_revision + 1);
    assert!(!now.rows.iter().any(|r| r.output().id == 1));
    let c = bound(&state, 3);
    assert_eq!((c.source, c.binding_generation), (a.source, 3));
    let current = state.begin_loan(c).unwrap();
    assert_eq!(state.settle_loan(loan), Err(Stale));
    assert_eq!(state.settle_loan(other), Err(Stale));
    assert_eq!(state.settle_retirement(a, unexpected), Err(Stale));
    assert_eq!(state.begin_loan(c), Err(LoanHeld));
    assert_eq!(bound(&state, 2), b);
    state.settle_loan(current).unwrap();
    state.settle_loan(next_other).unwrap();
}

#[test]
fn return_during_drain_keeps_exactly_one_old_row_even_with_a_free_source() {
    let mut state = start(&[7]);
    let prior = bound(&state, 7);
    state.publish(&facts(2, &[]), eligible, accepted).unwrap();
    let mut back = facts(3, &[7]);
    back.outputs[0].output.generation = 3;
    state.publish(&back, eligible, accepted).unwrap();
    assert_eq!(state.snapshot().unwrap().rows, [Retiring(prior)]);
    state.settle_retirement(prior, accepted).unwrap();
    let fresh = bound(&state, 7);
    assert_eq!(fresh.output, back.outputs[0].output);
    assert_eq!(fresh.source, prior.source);
    assert_eq!(fresh.binding_generation, 2);
    state.publish(&facts(4, &[]), eligible, accepted).unwrap();
    state.settle_retirement(fresh, accepted).unwrap();
    assert!(state.snapshot().unwrap().rows.is_empty());
    back.facts_generation = 5;
    state.publish(&back, eligible, accepted).unwrap();
    assert_eq!(bound(&state, 7).binding_generation, 3);
    assert_eq!(state.begin_loan(fresh), Err(Stale));
}

#[test]
fn an_eligible_resize_or_rollback_keeps_the_source_ahead_of_a_waiter() {
    let mut state = start(&[1, 2, 3]);
    let b = bound(&state, 2);
    let mut outputs = facts(1, &[1, 2, 3]);
    for i in 2..=4 {
        let prior = bound(&state, 1);
        outputs.facts_generation = i;
        match i {
            2 => outputs.outputs[0].local_height = 720,
            3 => {
                outputs.outputs[0].scale_numerator = 2;
                outputs.outputs[0].scale_generation = i;
            }
            _ => outputs.outputs[0].local_width += 1,
        }
        state.publish(&outputs, eligible, accepted).unwrap();
        assert_eq!(row(&state, 1), Retiring(prior));
        assert_eq!(
            row(&state, 3),
            Unbound(entry(3).output, UnboundReason::AllBound)
        );
        if i == 4 {
            outputs.outputs[0].local_width -= 1;
            outputs.facts_generation += 1;
            state.publish(&outputs, eligible, accepted).unwrap();
            assert_eq!(row(&state, 1), Retiring(prior));
        }
        state.settle_retirement(prior, accepted).unwrap();
        let next = bound(&state, 1);
        assert_eq!(next.source, prior.source);
        assert_eq!(next.output, prior.output);
        assert!(next.binding_generation > prior.binding_generation);
        assert_eq!(bound(&state, 2), b);
    }
}

#[test]
fn scale_refusal_releases_only_its_source_after_settlement() {
    let mut state = start(&[1, 2]);
    let a = bound(&state, 1);
    let b = bound(&state, 2);
    let mut outputs = facts(2, &[1, 2, 3, 4]);
    outputs.outputs[0].scale_denominator = 2;
    outputs.outputs[0].scale_generation = 2;
    state
        .publish(
            &outputs,
            |f| match f.output.id {
                4 => Excluded,
                _ if f.scale_denominator != 1 => UnsupportedScale,
                _ => Eligible,
            },
            accepted,
        )
        .unwrap();
    assert_eq!(row(&state, 1), Retiring(a));
    state.settle_retirement(a, accepted).unwrap();
    assert_eq!(
        row(&state, 1),
        Unbound(entry(1).output, UnboundReason::UnsupportedScale)
    );
    assert_eq!(
        row(&state, 4),
        Unbound(entry(4).output, UnboundReason::Excluded)
    );
    assert_eq!(bound(&state, 3).source, a.source);
    assert_eq!(bound(&state, 2), b);
}

#[test]
fn disconnect_cannot_free_a_loan_or_settle_a_new_connection() {
    let mut old = start(&[1]);
    let key = bound(&old, 1);
    let loan = old.begin_loan(key).unwrap();
    old.disconnect();
    assert!(!old.drained());
    assert!(!old.current(key));
    assert_eq!(old.snapshot(), None);
    assert_eq!(old.begin_loan(key), Err(Disconnected));
    assert_eq!(
        old.publish(&facts(2, &[1]), eligible, unexpected),
        Err(Disconnected)
    );
    assert_eq!(old.settle_retirement(key, unexpected), Err(LoanHeld));
    old.settle_loan(loan).unwrap();
    old.settle_retirement(key, unexpected).unwrap();
    assert!(old.drained());
    let mut next = facts(1, &[1]);
    next.grant.connection_epoch += 1;
    let mut new = OutputBindings::new(next.grant).unwrap();
    new.publish(&next, eligible, accepted).unwrap();
    let fresh = bound(&new, 1);
    let held = new.begin_loan(fresh).unwrap();
    assert_eq!(new.settle_loan(loan), Err(Stale));
    new.publish(
        &ContentOutputFacts {
            facts_generation: 2,
            outputs: vec![],
            ..next
        },
        eligible,
        accepted,
    )
    .unwrap();
    assert_eq!(new.settle_retirement(key, unexpected), Err(Stale));
    assert_eq!(new.settle_retirement(fresh, unexpected), Err(LoanHeld));
    new.settle_loan(held).unwrap();
    new.settle_retirement(fresh, accepted).unwrap();
}

#[test]
fn invalid_facts_and_replayed_changes_never_reach_publication() {
    assert!(matches!(
        OutputBindings::new(ContentGrant::default()),
        Err(InvalidFacts)
    ));
    let mut state = start(&[1, 2]);
    let before = state.snapshot().cloned();
    let mut duplicate = facts(2, &[1, 1]);
    duplicate.outputs[1].output.generation = 2;
    for bad in [
        duplicate,
        facts(0, &[1]),
        facts(1, &[1]),
        facts(2, &[0]),
        facts(2, &(1..=17).collect::<Vec<_>>()),
    ] {
        assert_eq!(state.publish(&bad, eligible, unexpected), Err(InvalidFacts));
    }
    assert_eq!(state.snapshot(), before.as_ref());
    state
        .publish(&facts(2, &[1, 2]), eligible, accepted)
        .unwrap();
    assert_eq!(
        state.publish(&facts(1, &[1]), eligible, unexpected),
        Err(Stale)
    );
    assert_eq!(state.last_issued(), 2);
    assert_eq!(state.snapshot().unwrap().rows, before.unwrap().rows);
}

#[test]
fn a_late_retirement_cannot_settle_a_new_retirement_of_the_same_output() {
    let mut state = start(&[1, 2]);
    let old = bound(&state, 1);
    let neighbor = bound(&state, 2);
    let mut changed = facts(2, &[1, 2]);
    changed.outputs[0].local_height += 20;
    state.publish(&changed, eligible, accepted).unwrap();
    state.settle_retirement(old, accepted).unwrap();
    let replacement = bound(&state, 1);
    assert_eq!(replacement.output, old.output);
    assert_eq!(replacement.source, old.source);
    assert_ne!(replacement.binding_generation, old.binding_generation);
    state.publish(&facts(3, &[2]), eligible, accepted).unwrap();
    let before = state.snapshot().cloned();
    for stale in [
        old,
        OutputBindingKey {
            source: neighbor.source,
            ..replacement
        },
        OutputBindingKey {
            output: neighbor.output,
            ..replacement
        },
        OutputBindingKey {
            grant: ContentGrant {
                content_grant_epoch: 8,
                ..GRANT
            },
            ..replacement
        },
    ] {
        assert_eq!(state.settle_retirement(stale, unexpected), Err(Stale));
        assert_eq!(state.snapshot(), before.as_ref());
    }
    state.settle_retirement(replacement, accepted).unwrap();
    assert_eq!(bound(&state, 2), neighbor);
}

#[test]
fn two_retiring_sources_coexist_with_sixteen_new_logical_outputs() {
    let mut state = start(&[1, 2]);
    let a = bound(&state, 1);
    let b = bound(&state, 2);
    state
        .publish(&facts(2, &(3..=18).collect::<Vec<_>>()), eligible, accepted)
        .unwrap();
    assert_eq!(state.snapshot().unwrap().rows.len(), 18);
    assert_eq!(row(&state, 1), Retiring(a));
    assert_eq!(row(&state, 2), Retiring(b));
    for id in 3..=18 {
        assert_eq!(
            row(&state, id),
            Unbound(entry(id).output, UnboundReason::Settling)
        );
    }
    state.settle_retirement(b, accepted).unwrap();
    let c = bound(&state, 3);
    assert_eq!(c.source, b.source);
    state.settle_retirement(a, accepted).unwrap();
    assert_eq!(bound(&state, 3), c);
    assert_eq!(bound(&state, 4).source, a.source);
    assert_eq!(state.snapshot().unwrap().rows.len(), 16);
    assert_eq!(state.last_issued(), 4);
}

#[test]
fn paired_install_is_atomic_and_does_not_emit_legacy_facts() {
    use sophia_protocol::ContentLimits;
    use sophia_runtime::{ContentAllocationError, ContentAllocationStore};
    let mut table = OutputBindings::new(GRANT).unwrap();
    let mut store = ContentAllocationStore::new(ContentLimits::prototype(GRANT)).unwrap();
    for (n, ids) in [(1, &[][..]), (2, &[1, 2][..])] {
        let f = facts(n, ids);
        for accept in [false, true] {
            let outcome = table.publish(&f, eligible, |proposed| {
                store.install_output_facts(&f, proposed, || accept).is_ok()
            });
            assert_eq!(outcome.is_ok(), accept);
            assert_eq!(store.facts_generation(), n - u64::from(!accept));
            assert!(store.take_event().is_none());
        }
    }
    assert!(store.routes_current(&table));
    let mut bad = table.snapshot().unwrap().clone();
    bad.bindings_revision += 1;
    let mut key = bound(&table, 1);
    key.source = 3;
    bad.rows[0] = Bound(key);
    assert_eq!(
        store.install_output_facts(&facts(2, &[1, 2]), &bad, || panic!()),
        Err(ContentAllocationError::Malformed)
    );
    let mut wrong_scale = facts(3, &[1, 2]);
    wrong_scale.outputs[1].scale_denominator = 0;
    bad.rows[0] = Bound(bound(&table, 1));
    bad.facts_generation = 3;
    assert_eq!(
        store.install_output_facts(&wrong_scale, &bad, || panic!()),
        Err(ContentAllocationError::Malformed)
    );
    let mut wrong_grant = facts(3, &[1, 2]);
    wrong_grant.grant.connection_epoch += 1;
    assert_eq!(
        store.install_output_facts(&wrong_grant, &bad, || panic!()),
        Err(ContentAllocationError::Stale)
    );
    assert!(store.routes_current(&table));
    assert_eq!(store.outputs(), facts(2, &[1, 2]).outputs);
}
