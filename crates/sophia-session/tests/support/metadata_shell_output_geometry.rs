//! One logical thickness, two independent placement and reservation decisions.
use super::super::geometry;
use super::*;
use sophia_runtime::{ContentAllocationError, OutputBindings, OutputEligibility};

fn head(id: u64, width: i32, height: i32, scale: u32) -> HeadlessOutput {
    HeadlessOutput {
        id: OutputId::from_raw(id),
        size: Size { width, height },
        scale,
    }
}

fn bar(output: ContentOutputId, width: u32) -> ContentAllocationRequest {
    ContentAllocationRequest {
        grant: GRANT,
        output,
        allocation_request_id: output.id,
        operation: 1,
        role: 1,
        edge: 1,
        prior: ContentAllocationId::default(),
        parent: ContentAllocationId::default(),
        parent_presentation_epoch: 0,
        anchor_parent_rect: ContentPixelRect::default(),
        desired_width: width,
        desired_height: 26,
        margins: ContentMargins::default(),
    }
}

#[test]
fn a_logical_profile_limit_applies_locally_to_each_bar() {
    let heads = [head(1, 640, 360, 1), head(2, 1600, 1200, 2)];
    let mut session = LiveContentSession::new(true, false, Some(26));
    session.each_output = true;
    let mut bounds = crate::live_session::wm_output_bounds(&heads);
    let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
    let view = geometry::project(GRANT, 0, &[], &heads).unwrap();
    for (display, thickness) in heads.into_iter().zip([26, 52]) {
        let facts = session.output_facts_entry(display).unwrap();
        assert_eq!(view.eligibility(&facts), OutputEligibility::Eligible);
        let mut request = bar(facts.output, facts.local_width);
        let allocation = session.resolve_allocation(&request, &heads, &[]).unwrap();
        assert_eq!(allocation.logical.height, 26);
        assert_eq!(allocation.pixel.height, thickness);
        assert_eq!(
            allocation.pixel.width,
            u32::try_from(display.size.width).unwrap()
        );
        assert_eq!(allocation.allowed_reservation_extent, thickness);
        request.desired_height += 1;
        assert_eq!(
            session.resolve_allocation(&request, &heads, &[]),
            Err(ContentAllocationError::Budget)
        );
        let mut bundle = render_bundle();
        bundle.output = facts.output;
        bundle.surfaces[0].allocation = allocation.allocation;
        bundle.surfaces[0].reservation_extent = thickness;
        let claims = candidate_bands(&bundle, &[allocation], &bounds, root).unwrap();
        session.work_area.insert(display.id, claims);
    }
    for (x, y) in [(640, 0), (0, 360), (72, 410)] {
        bounds[1].1.x = x;
        bounds[1].1.y = y;
        let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
        session.reproject_work_area(&bounds, root);
        let bands = session.work_area_bands();
        assert_eq!(bands.len(), 2);
        let areas =
            sophia_engine::reduce_output_work_areas(root, bounds.iter().copied(), &[], &bands);
        for (id, mut expected) in bounds.iter().copied() {
            expected.y += 26;
            expected.height -= 26;
            let area = areas.iter().find(|area| area.output == id).unwrap();
            assert_eq!(area.work, Some(expected));
        }
    }

    let mut bindings = OutputBindings::new(GRANT).unwrap();
    bindings
        .publish(&view.facts, |f| view.eligibility(f), |_| true)
        .unwrap();
    session.retain_bound_work_areas(&bindings.snapshot().unwrap().rows);
    assert_eq!(session.work_area_bands().len(), 2);
    let mut changed = heads;
    changed[1].size.width += 1;
    let next = geometry::project(GRANT, 1, &view.facts.outputs, &changed).unwrap();
    bindings
        .publish(&next.facts, |f| next.eligibility(f), |_| true)
        .unwrap();
    session.retain_bound_work_areas(&bindings.snapshot().unwrap().rows);
    let remaining = session.work_area_bands();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].output, heads[0].id);
}

#[test]
fn a_nondivisible_output_has_facts_but_no_allocation() {
    let mut session = LiveContentSession::new(true, false, Some(26));
    session.each_output = true;
    for display in [head(1, 1601, 1200, 2), head(2, 1600, 1201, 2)] {
        let view = geometry::project(GRANT, 0, &[], &[display]).unwrap();
        let facts = &view.facts.outputs[0];
        assert_eq!(view.eligibility(facts), OutputEligibility::UnsupportedScale);
        assert_eq!((facts.local_width, facts.local_height), (800, 600));
        assert!(session.output_facts_entry(display).is_err());
        let request = bar(facts.output, facts.local_width);
        assert!(
            session
                .resolve_allocation(&request, &[display], &[])
                .is_err()
        );
    }
    assert_eq!(session.next_allocation_id, 1);
    for malformed in [head(1, 0, 600, 2), head(1, 800, 600, 0)] {
        assert!(geometry::project(GRANT, 0, &[], &[malformed]).is_err());
    }
}
