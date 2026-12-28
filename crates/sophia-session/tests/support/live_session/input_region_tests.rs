// When Session takes a surface's input region from what the X service says,
// and which of them it keeps until the runtime can be told (t404).

use super::*;
use sophia_protocol::Region;

const PANEL: SurfaceId = SurfaceId::new(9, 1);

fn region(width: i32) -> Region {
    Region::single(Rect {
        x: 0,
        y: 0,
        width,
        height: 4,
    })
}

fn shape_batch(transaction: u64, width: i32) -> AuthorityObservedTransactionBatch {
    let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(transaction));
    batch
        .input_regions
        .push(sophia_protocol::AuthoritySurfaceInputRegion {
            surface: PANEL,
            region: Some(region(width)),
        });
    batch
}

fn layout_with_panel() -> PersistentLiveLayout {
    let mut layout = PersistentLiveLayout::default();
    layout.presentation_roles.insert(
        PANEL,
        sophia_protocol::SurfacePresentationRole::PolicyManaged,
    );
    layout
}

#[test]
fn shapes_without_a_draw_merge_and_need_no_production_cycle() {
    let queued = (2..=40).map(|id| shape_batch(id, 1)).collect::<Vec<_>>();
    assert_eq!(
        authority_merge_run_len(
            &shape_batch(1, 1),
            queued.iter(),
            true,
            AUTHORITY_MERGE_RUN_LIMIT
        ),
        40
    );
    assert!(!authority_batch_has_engine_work(&shape_batch(1, 1)));
}

/// Before the runtime exists the regions wait, one for each surface.
#[test]
fn only_the_newest_shape_waits_for_the_runtime() {
    let layout = layout_with_panel();
    let mut pending = PendingInputRegions::default();
    let mut one = shape_batch(1, 1);
    for width in 2..=100 {
        one.input_regions
            .extend(shape_batch(1, width).input_regions);
    }
    pending.take_in(&[one], &layout, None);
    assert_eq!(pending.0, BTreeMap::from([(PANEL, Some(region(100)))]));

    let many = (2..=100)
        .map(|id| shape_batch(id, id as i32 + 100))
        .collect::<Vec<_>>();
    pending.take_in(&many, &layout, None);
    assert_eq!(pending.0, BTreeMap::from([(PANEL, Some(region(200)))]));
}

#[test]
fn a_shape_of_a_surface_that_has_gone_is_dropped() {
    let mut layout = layout_with_panel();
    let mut pending = PendingInputRegions::default();
    pending.take_in(&[shape_batch(1, 8)], &layout, None);
    let mut removal = shape_batch(2, 9);
    removal.removed_surfaces.push(PANEL);
    pending.take_in(std::slice::from_ref(&removal), &layout, None);
    assert!(pending.0.is_empty(), "it goes with its surface");

    layout.observe_authority_batch(&removal);
    pending.take_in(&[shape_batch(3, 10)], &layout, None);
    assert!(pending.0.is_empty(), "and one that comes later is not kept");
}
