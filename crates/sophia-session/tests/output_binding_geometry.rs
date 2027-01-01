#![cfg(feature = "experimental-output-bindings")]
//! Session's logical output projection and Runtime's actual source selection.
#[path = "../src/live_session/metadata_shell/content/geometry.rs"]
mod geometry;

use geometry::BindingProjection;
use sophia_engine::HeadlessOutput;
use sophia_protocol::{ContentGrant, ContentOutputFactsEntry, OutputId, Rect, Size};
use sophia_runtime::{OutputBindingError, OutputBindingRow, OutputBindings, UnboundReason};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 3,
    content_grant_epoch: 5,
};

fn head(id: u64, width: i32, height: i32, scale: u32) -> HeadlessOutput {
    HeadlessOutput {
        id: OutputId::from_raw(id),
        size: Size { width, height },
        scale,
    }
}

fn project(
    generation: u64,
    previous: &[ContentOutputFactsEntry],
    heads: &[HeadlessOutput],
) -> BindingProjection {
    geometry::project(GRANT, generation, previous, heads).unwrap()
}

#[test]
fn one_bad_scale_and_one_unfunded_output_leave_two_independent_bars() {
    let heads = [
        head(4, 1440, 900, 1),
        head(2, 1601, 1200, 2),
        head(3, 1600, 1200, 2),
        head(1, 640, 360, 1),
    ];
    let view = project(0, &[], &heads);
    let facts = &view.facts;
    assert_eq!(facts.facts_generation, 1);
    let mut owner = OutputBindings::new(GRANT).unwrap();
    owner
        .publish(facts, |row| view.eligibility(row), |_| true)
        .unwrap();
    let snapshot = owner.snapshot().unwrap();
    let output = |id| facts.outputs.iter().find(|f| f.output.id == id).unwrap();
    let scale_two = output(3);
    assert_eq!((scale_two.local_width, scale_two.local_height), (800, 600));
    assert_eq!(scale_two.scale_numerator, 2);
    assert!(snapshot.rows.contains(&OutputBindingRow::Unbound(
        output(2).output,
        UnboundReason::UnsupportedScale
    )));
    assert!(snapshot.rows.contains(&OutputBindingRow::Unbound(
        output(4).output,
        UnboundReason::AllBound
    )));
    let bound: Vec<_> = snapshot
        .rows
        .iter()
        .filter_map(|row| match row {
            OutputBindingRow::Bound(key) => Some(*key),
            _ => None,
        })
        .collect();
    assert_eq!(bound.len(), 2);
    assert_ne!(bound[0].source, bound[1].source);
    assert_ne!(bound[0].binding_generation, bound[1].binding_generation);
    let mut reordered = heads;
    reordered.reverse();
    let same = project(1, &facts.outputs, &reordered);
    assert_eq!(same.facts, *facts);
    owner
        .publish(
            &same.facts,
            |row| same.eligibility(row),
            |_| panic!("published a reorder"),
        )
        .unwrap();
}

#[test]
fn changing_divisibility_alone_retires_only_the_changed_binding_once_published() {
    let mut heads = [head(1, 640, 360, 1), head(2, 1600, 1200, 2)];
    let old = project(0, &[], &heads);
    let mut owner = OutputBindings::new(GRANT).unwrap();
    owner
        .publish(&old.facts, |row| old.eligibility(row), |_| true)
        .unwrap();
    let before = owner.snapshot().unwrap().clone();
    let [
        OutputBindingRow::Bound(first),
        OutputBindingRow::Bound(second),
    ] = before.rows[..]
    else {
        panic!("expected two bindings")
    };
    heads[1].size.height += 1;
    let next = project(1, &old.facts.outputs, &heads);
    assert_eq!(old.facts, next.facts);
    assert_ne!(old.unsupported, next.unsupported);
    assert_eq!(next.interruption(&old.facts.outputs, first.output), None);
    assert_eq!(
        next.interruption(&old.facts.outputs, second.output),
        Some(6)
    );
    assert_eq!(
        owner.publish(&next.facts, |row| next.eligibility(row), |_| false),
        Err(OutputBindingError::PublicationFailed)
    );
    assert_eq!(owner.snapshot(), Some(&before));
    owner
        .publish(&next.facts, |row| next.eligibility(row), |_| true)
        .unwrap();
    assert!(owner.current(first));
    assert!(!owner.current(second));
    assert!(
        owner
            .snapshot()
            .unwrap()
            .rows
            .contains(&OutputBindingRow::Retiring(second))
    );
    owner.settle_retirement(second, |_| true).unwrap();
    assert!(
        owner
            .snapshot()
            .unwrap()
            .rows
            .contains(&OutputBindingRow::Unbound(
                second.output,
                UnboundReason::UnsupportedScale
            ))
    );
    assert!(owner.current(first));
}

#[test]
fn scale_change_keeps_output_identity_and_moves_only_its_scale_generation() {
    let mut heads = [head(1, 640, 360, 1), head(2, 1600, 1200, 2)];
    let old = project(0, &[], &heads);
    heads[1].scale = 1;
    let resized = project(1, &old.facts.outputs, &heads);
    assert_eq!(resized.facts.facts_generation, 2);
    assert_eq!(old.facts.outputs[0], resized.facts.outputs[0]);
    assert_eq!(old.facts.outputs[1].output, resized.facts.outputs[1].output);
    assert_eq!(resized.facts.outputs[1].scale_generation, 2);
    assert_eq!(resized.facts.outputs[1].local_width, 1600);
    let removed = project(2, &resized.facts.outputs, &heads[..1]);
    assert_eq!(
        removed.interruption(&resized.facts.outputs, resized.facts.outputs[1].output),
        Some(7)
    );
    let back = project(3, &removed.facts.outputs, &heads);
    assert_eq!(back.facts.outputs[1].output.generation, 4);
    assert_eq!(back.facts.outputs[0], old.facts.outputs[0]);
}

#[test]
fn mixed_scale_bars_reserve_only_their_own_work_areas_across_layouts() {
    let heads = [head(1, 640, 360, 1), head(2, 1600, 1200, 2)];
    let view = project(0, &[], &heads);
    let mut bindings = OutputBindings::new(GRANT).unwrap();
    bindings
        .publish(&view.facts, |row| view.eligibility(row), |_| true)
        .unwrap();
    for (x, y) in [(640, 0), (0, 360), (72, 410)] {
        let bounds = [
            (
                heads[0].id,
                Rect {
                    x: 0,
                    y: 0,
                    width: 640,
                    height: 360,
                },
            ),
            (
                heads[1].id,
                Rect {
                    x,
                    y,
                    width: 800,
                    height: 600,
                },
            ),
        ];
        let root = Rect {
            x: 0,
            y: 0,
            width: x + 800,
            height: y + 600,
        };
        let mut bands = Vec::new();
        for ((output, bounds), (row, thickness)) in bounds
            .into_iter()
            .zip(view.facts.outputs.iter().zip([26, 52]))
        {
            let reservation = geometry::logical_reservation(
                1,
                thickness,
                row.scale_numerator,
                row.scale_denominator,
            )
            .unwrap();
            let band = sophia_engine::shell_reservation_band(reservation, root, bounds).unwrap();
            bands.push(sophia_engine::ShellReservationBand { output, band });
        }
        for kept in [2, 1] {
            let areas = sophia_engine::reduce_output_work_areas(root, bounds, &[], &bands[..kept]);
            for (index, (output, mut expected)) in bounds.into_iter().enumerate() {
                if index < kept {
                    expected.y += 26;
                    expected.height -= 26;
                }
                let area = areas.iter().find(|area| area.output == output).unwrap();
                assert_eq!(area.work, Some(expected));
            }
        }
    }
}
