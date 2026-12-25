//! Route a press on the simulated retired stack through the component's own
//! action ledger and read its notification from the real bar connection.
use super::*;
use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition, PresentedContentDismissal,
    resolve_content_pointer_stack,
};

fn open_popout(
    h: &mut Harness,
) -> (
    ComponentConnectionKey,
    ShellConnection,
    ContentAllocationResult,
) {
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let heads = [output()];
    let facts = scale::publish(h, key, &mut peer, &heads, None);
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    let parent = scale::allocate(h, key, &mut peer, &heads, &request);
    assert_eq!(parent.status, 1);
    let _pixels = h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, facts.facts_generation);
    h.complete(key, &mut peer, 1);
    let binding = &h.backend.runtime().input_projections()[0].content[0];
    let anchor = ContentPixelRect {
        x: 31,
        y: 0,
        width: 1,
        height: 1,
    };
    let request = ContentAllocationRequest {
        allocation_request_id: 2,
        role: 2,
        parent: parent.allocation,
        parent_presentation_epoch: binding.presentation_epoch,
        anchor_parent_rect: anchor,
        desired_width: 1,
        ..request
    };
    let child = scale::allocate(h, key, &mut peer, &heads, &request);
    assert_eq!(child.status, 1);
    h.owner.with_service(key, |service, t| {
        let ShellComponentService::Bar(bar) = service else { panic!("bar") };
        t.grant_content_permit(
            TransactionId::from_raw(4),
            OUTPUT,
            2,
            2,
            crate::shell_component_connections::content_now_msec(),
        ).unwrap();
        assert!(matches!(wire::read(t, &mut peer).1, ShellContentRecord::FramePermit(p) if p.permit_id == 2));
        let records = [
            ShellContentRecord::CandidateBegin(ContentCandidateBegin {
                grant: key.grant,
                output: OUTPUT,
                candidate_generation: 2,
                facts_generation: facts.facts_generation,
                pacing_permit: 2,
                interaction_generation: 1,
                surface_count: 2,
                placement_count: 2,
                target_count: 1,
            }),
            ShellContentRecord::CandidateChunk(ContentCandidateChunk {
                grant: key.grant,
                candidate_generation: 2,
                chunk_ordinal: 0,
                surfaces: vec![
                    ContentSurface {
                        allocation: parent.allocation,
                        scale_generation: parent.scale_generation,
                        role: 1,
                        edge: 1,
                        margins: ContentMargins::default(),
                        reservation_extent: 1,
                        parent_surface_index: u16::MAX,
                        anchor_parent_rect: ContentPixelRect::default(),
                    },
                    ContentSurface {
                        allocation: child.allocation,
                        scale_generation: child.scale_generation,
                        role: 2,
                        edge: 1,
                        margins: ContentMargins::default(),
                        reservation_extent: 0,
                        parent_surface_index: 0,
                        anchor_parent_rect: anchor,
                    },
                ],
                placements: (0..2).map(|surface_index| ContentPlacement {
                    resource: RESOURCE,
                    surface_index,
                    destination_x_px: 0,
                    destination_y_px: 0,
                }).collect(),
                targets: vec![ContentTarget {
                    surface_index: 1,
                    action_kind: 1,
                    target_id: 7,
                    target_generation: 8,
                    action_id: 9,
                    bounds_px: ContentPixelRect { x: 0, ..anchor },
                }],
            }),
            ShellContentRecord::CandidateEnd(ContentCandidateEnd {
                grant: key.grant,
                candidate_generation: 2,
                surface_count: 2,
                placement_count: 2,
                target_count: 1,
            }),
        ];
        let admission = peer.enqueue_content_group_tracked(TransactionId::from_raw(11), &records).unwrap();
        wire::flush(t, &mut peer, admission);
        wire::admit_queued(t, 2, OUTPUT, facts.facts_generation);
        let bundle = t.begin_content_submission(
            OUTPUT, 2, crate::shell_component_connections::content_now_msec()
        ).unwrap();
        prepare(&mut bar.content, t, &mut h.backend, output(), bundle);
        wire::outcome(t, &mut peer, 2, 1);
    }).unwrap();
    h.backend.simulate_submit(output().id);
    assert!(
        h.backend.runtime().input_projections()[0].content[0]
            .popouts
            .is_empty()
    );
    h.complete(key, &mut peer, 2);
    (key, peer, child)
}

fn button(
    h: &Harness,
    state: &mut ContentCaptureState,
    point: Point,
    pressed: bool,
) -> ContentPointerDisposition {
    resolve_content_pointer_stack(
        state,
        SeatId::from_raw(1),
        DeviceId::from_raw(2),
        InputEventKind::PointerButton {
            button: sophia_engine::CHROME_PRIMARY_BUTTON,
            pressed,
        },
        Some(point),
        &h.backend.runtime().input_projections()[0].content,
        false,
    )
}

fn outside(h: &Harness, state: &mut ContentCaptureState) -> PresentedContentDismissal {
    let ContentPointerDisposition::OutsideDismiss(popout) =
        button(h, state, Point { x: 40.0, y: 20.0 }, true)
    else {
        panic!("outside press should name the presented popout")
    };
    popout
}

fn issue(h: &mut Harness, popout: &PresentedContentDismissal) -> Option<u64> {
    component_service::issue_component_dismissal(&mut h.owner, popout.clone(), h.backend.runtime())
        .unwrap()
}

#[test]
fn the_presented_component_popout_gets_its_action_then_one_outside_dismissal() {
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let mut state = ContentCaptureState::default();
    let point = Point {
        x: f64::from(child.pixel.x),
        y: f64::from(child.pixel.y),
    };
    assert_eq!(
        button(&h, &mut state, point, true),
        ContentPointerDisposition::Captured
    );
    let ContentPointerDisposition::Activated(target) = button(&h, &mut state, point, false) else {
        panic!("popout target should activate")
    };
    assert_eq!(target.allocation, child.allocation);
    let activation = component_service::issue_component_activation(
        &mut h.owner,
        target,
        h.backend.runtime(),
        &mut h.catalog,
    )
    .unwrap()
    .unwrap();
    let popout = outside(&h, &mut state);
    let event = issue(&mut h, &popout).unwrap();
    assert_eq!(event, activation + 1);
    assert_eq!(
        issue(&mut h, &popout),
        Some(event),
        "one obligation per allocation"
    );
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::Action(click) = wire::read(t, &mut peer).1 else {
                panic!("activation")
            };
            assert_eq!(
                (click.kind, click.event_id, click.target_id, click.action_id),
                (1, activation, 7, 9)
            );
            assert_eq!(click.allocation, child.allocation);
            let ShellContentRecord::Action(dismiss) = wire::read(t, &mut peer).1 else {
                panic!("dismissal")
            };
            assert_eq!(
                dismiss,
                ContentAction {
                    grant: key.grant,
                    output: OUTPUT,
                    candidate_generation: 2,
                    presentation_epoch: popout.presentation_epoch,
                    interaction_generation: 1,
                    allocation: child.allocation,
                    target_id: 0,
                    target_generation: 0,
                    action_id: 0,
                    event_id: event,
                    kind: 2,
                    reason: ContentReason::None as u16,
                }
            );
            assert!(peer.poll_content().unwrap().is_none());
        })
        .unwrap();
    assert_eq!(
        button(&h, &mut state, point, false),
        ContentPointerDisposition::Consumed
    );
}

#[test]
fn a_queued_lock_cover_stops_component_dismissal_before_the_flip() {
    let mut h = Harness::new();
    let (_key, _peer, _child) = open_popout(&mut h);
    let current = outside(&h, &mut ContentCaptureState::default());
    h.backend.queue_lock(Some(lock::lock_cover()));
    assert_eq!(issue(&mut h, &current), None);
}

#[test]
fn a_component_dismissal_cannot_cross_a_presentation_or_connection_boundary() {
    let mut h = Harness::new();
    let (key, peer, child) = open_popout(&mut h);
    let mut state = ContentCaptureState::default();
    let current = outside(&h, &mut state);
    assert_eq!(current.allocation, child.allocation);
    for stale in [
        PresentedContentDismissal {
            presentation_epoch: current.presentation_epoch + 1,
            ..current
        },
        PresentedContentDismissal {
            candidate_generation: current.candidate_generation + 1,
            ..current
        },
        PresentedContentDismissal {
            interaction_generation: current.interaction_generation + 1,
            ..current
        },
        PresentedContentDismissal {
            allocation: ALLOCATION,
            ..current
        },
    ] {
        assert_eq!(issue(&mut h, &stale), None);
    }
    drop(peer);
    h.service_until_revoked(key);
    assert_eq!(issue(&mut h, &current), None);
    let (fresh, _peer) = wire::connect(&mut h.owner, 0);
    assert_ne!(fresh.grant, key.grant);
    assert_eq!(issue(&mut h, &current), None);
    assert_eq!(
        h.owner.phase(fresh).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert_eq!(
        button(&h, &mut state, Point::default(), false),
        ContentPointerDisposition::Consumed
    );
}
