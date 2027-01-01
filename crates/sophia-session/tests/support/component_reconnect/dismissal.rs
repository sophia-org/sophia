//! Route a press on the simulated retired stack through the component's own
//! action ledger and read its notification from the real bar connection.
use super::*;
use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition, PresentedContentDismissal,
    resolve_content_pointer_stack,
};

/// The bar and its popout as one frame.
fn popout_candidate(
    key: ComponentConnectionKey,
    child: &ContentAllocationResult,
    facts_generation: u64,
    generation: u64,
) -> [ShellContentRecord; 3] {
    [
        ShellContentRecord::CandidateBegin(ContentCandidateBegin {
            grant: key.grant,
            output: OUTPUT,
            candidate_generation: generation,
            facts_generation,
            pacing_permit: generation,
            interaction_generation: 1,
            surface_count: 2,
            placement_count: 2,
            target_count: 1,
        }),
        ShellContentRecord::CandidateChunk(ContentCandidateChunk {
            grant: key.grant,
            candidate_generation: generation,
            chunk_ordinal: 0,
            surfaces: vec![
                ContentSurface {
                    allocation: child.parent,
                    scale_generation: child.scale_generation,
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
                    anchor_parent_rect: child.acknowledged_anchor,
                },
            ],
            placements: (0..2)
                .map(|surface_index| ContentPlacement {
                    resource: RESOURCE,
                    surface_index,
                    destination_x_px: 0,
                    destination_y_px: 0,
                })
                .collect(),
            targets: vec![ContentTarget {
                surface_index: 1,
                action_kind: 1,
                target_id: 7,
                target_generation: 8,
                action_id: 9,
                bounds_px: ContentPixelRect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            }],
        }),
        ShellContentRecord::CandidateEnd(ContentCandidateEnd {
            grant: key.grant,
            candidate_generation: generation,
            surface_count: 2,
            placement_count: 2,
            target_count: 1,
        }),
    ]
}

fn open_popout(
    h: &mut Harness,
) -> (
    ComponentConnectionKey,
    ShellConnection,
    ContentAllocationResult,
) {
    let (key, peer, child, _) = open_popout_with_facts(h);
    (key, peer, child)
}

fn open_popout_with_facts(
    h: &mut Harness,
) -> (
    ComponentConnectionKey,
    ShellConnection,
    ContentAllocationResult,
    u64,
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
    submit_popout_frame(h, key, &mut peer, &child, facts.facts_generation, 2);
    h.backend.simulate_submit(output().id);
    assert!(
        h.backend.runtime().input_projections()[0].content[0]
            .popouts
            .is_empty()
    );
    h.complete(key, &mut peer, 2);
    (key, peer, child, facts.facts_generation)
}

/// Session accepts one frame of the bar and its popout. It is not drawn yet.
pub(super) fn submit_popout_frame(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    child: &ContentAllocationResult,
    facts: u64,
    generation: u64,
) {
    use crate::shell_component_connections::content_now_msec;
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("bar")
            };
            t.grant_content_permit(
                TransactionId::from_raw(generation + 2),
                OUTPUT,
                generation,
                generation,
                content_now_msec(),
            )
            .unwrap();
            assert!(matches!(
                wire::read(t, peer).1,
                ShellContentRecord::FramePermit(p) if p.permit_id == generation
            ));
            let records = popout_candidate(key, child, facts, generation);
            let admission = peer
                .enqueue_content_group_tracked(TransactionId::from_raw(generation + 9), &records)
                .unwrap();
            wire::flush(t, peer, admission);
            wire::admit_queued(t, generation, OUTPUT, facts);
            let bundle = t
                .begin_content_submission(OUTPUT, generation, content_now_msec())
                .unwrap();
            prepare(&mut bar.content, t, &mut h.backend, output(), bundle);
            wire::outcome(t, peer, generation, 1);
        })
        .unwrap();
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
        None,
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

fn expect_lost(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    child: &ContentAllocationResult,
) {
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::AllocationResult(lost) = wire::read(t, peer).1 else {
                panic!("the popout's owner must learn that it ended")
            };
            assert_eq!(
                (lost.allocation, lost.status, lost.reason),
                (child.allocation, 4, ContentReason::AllocationLost as u16)
            );
            let left = t.content_allocation_snapshots();
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].role, 1, "the bar keeps its allocation");
        })
        .unwrap();
}

fn flip(h: &mut Harness) {
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
}

#[test]
fn a_lock_ends_an_open_popout_and_unlock_shows_only_the_bar() {
    // Session can service the bar before the cover flips, or only after it.
    for shown_first in [false, true] {
        let mut h = Harness::new();
        let (key, mut peer, child) = open_popout(&mut h);
        let before = h.backend.runtime().input_projections()[0].content[0].clone();
        assert_eq!(before.popouts.len(), 1);
        let bands = h.owner.work_area_bands();
        h.backend.queue_lock(Some(lock::lock_cover()));
        if shown_first {
            flip(&mut h);
        }
        h.service_in(&[output()], ComponentPresentation::Covered);
        expect_lost(&mut h, key, &mut peer, &child);
        if !shown_first {
            flip(&mut h);
        }
        h.service_in(&[output()], ComponentPresentation::Covered);
        h.backend.queue_lock(None);
        flip(&mut h);
        let after = &h.backend.runtime().input_projections()[0].content[0];
        assert!(after.popouts.is_empty(), "shown first: {shown_first}");
        assert!(after.targets.is_empty());
        assert!(after.authority_current);
        assert_eq!(after.presentation_epoch, before.presentation_epoch);
        assert_eq!(h.owner.work_area_bands(), bands);
        h.service_in(&[output()], ComponentPresentation::Active);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
    }
}

#[test]
fn a_covered_bar_cannot_open_a_popout_and_keeps_its_connection() {
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let binding = h.backend.runtime().input_projections()[0].content[0].clone();
    h.backend.queue_lock(Some(lock::lock_cover()));
    h.service_in(&[output()], ComponentPresentation::Covered);
    expect_lost(&mut h, key, &mut peer, &child);
    let request = ContentAllocationRequest {
        allocation_request_id: 3,
        role: 2,
        parent: child.parent,
        parent_presentation_epoch: binding.presentation_epoch,
        anchor_parent_rect: child.acknowledged_anchor,
        desired_width: 1,
        ..wire::panel_request(key.grant, OUTPUT, 1)
    };
    h.owner
        .with_service(key, |_, t| {
            wire::send(
                t,
                &mut peer,
                ShellContentRecord::AllocationRequest(request.clone()),
            )
        })
        .unwrap();
    h.service_in(&[output()], ComponentPresentation::Covered);
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::AllocationResult(refused) = wire::read(t, &mut peer).1 else {
                panic!("a refusal")
            };
            assert_eq!((refused.allocation_request_id, refused.status), (3, 2));
            assert_eq!(t.content_allocation_snapshots().len(), 1);
        })
        .unwrap();
    // The same bar opens one again after the unlock.
    flip(&mut h);
    h.backend.queue_lock(None);
    flip(&mut h);
    let request = ContentAllocationRequest {
        allocation_request_id: 4,
        ..request
    };
    let again = scale::allocate(&mut h, key, &mut peer, &[output()], &request);
    assert_eq!(again.status, 1);
    assert_ne!(again.allocation, child.allocation);
}

#[test]
fn a_lock_cancels_a_dismissal_its_owner_has_not_answered() {
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let popout = outside(&h, &mut ContentCaptureState::default());
    let event = issue(&mut h, &popout).unwrap();
    h.backend.queue_lock(Some(lock::lock_cover()));
    h.service_in(&[output()], ComponentPresentation::Covered);
    h.owner
        .with_service(key, |_, t| {
            for kind in [2, 3] {
                let ShellContentRecord::Action(action) = wire::read(t, &mut peer).1 else {
                    panic!("dismissal, then its cancellation")
                };
                assert_eq!((action.event_id, action.kind), (event, kind));
            }
        })
        .unwrap();
    expect_lost(&mut h, key, &mut peer, &child);
}

fn bar_binding(h: &Harness, key: ComponentConnectionKey) -> sophia_engine::PresentedContentBinding {
    h.backend.runtime().input_projections()[0]
        .content
        .iter()
        .find(|binding| binding.grant == key.grant)
        .expect("the bar stays on screen")
        .clone()
}

#[test]
fn an_opening_launcher_ends_an_open_popout_without_waiting_for_its_owner() {
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let (_launcher, _launcher_peer, _focus) =
        super::coordination::present_launcher(&mut h, &[output()]);
    assert!(bar_binding(&h, key).authority_current);
    h.service();
    assert!(
        !bar_binding(&h, key).authority_current,
        "Session did not withdraw the popout"
    );
    assert!(
        h.backend
            .withdraw_popout(key.grant, OUTPUT, child.allocation)
    );
    flip(&mut h);
    h.service();
    expect_lost(&mut h, key, &mut peer, &child);
    // The image is retired on its owner's own request, not by the withdrawal.
    h.owner
        .with_service(key, |_, t| {
            t.poll_io().unwrap();
            assert!(peer.poll_content().unwrap().is_none());
        })
        .unwrap();
    let binding = bar_binding(&h, key);
    assert!(binding.popouts.is_empty());
    let request = ContentAllocationRequest {
        allocation_request_id: 3,
        role: 2,
        parent: child.parent,
        parent_presentation_epoch: binding.presentation_epoch,
        anchor_parent_rect: child.acknowledged_anchor,
        desired_width: 1,
        ..wire::panel_request(key.grant, OUTPUT, 1)
    };
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, &mut peer, ShellContentRecord::AllocationRequest(request))
        })
        .unwrap();
    h.service();
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::AllocationResult(refused) = wire::read(t, &mut peer).1 else {
                panic!("a refusal")
            };
            assert_eq!((refused.allocation_request_id, refused.status), (3, 2));
        })
        .unwrap();
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}

/// The renderer cannot take the popout off yet, and its owner, still running,
/// draws another frame with it. That frame is late, not a renderer failure.
#[test]
fn a_frame_sent_during_a_deferred_withdrawal_is_cancelled_and_not_a_renderer_failure() {
    let mut h = Harness::new();
    let (key, mut peer, child, facts) = open_popout_with_facts(&mut h);
    let (_launcher, _launcher_peer, _focus) =
        super::coordination::present_launcher(&mut h, &[output()]);
    h.service();
    assert!(!bar_binding(&h, key).authority_current);
    h.owner
        .with_service(key, |_, t| {
            t.grant_content_permit(
                TransactionId::from_raw(5),
                OUTPUT,
                3,
                3,
                crate::shell_component_connections::content_now_msec(),
            )
            .unwrap();
            assert!(matches!(
                wire::read(t, &mut peer).1,
                ShellContentRecord::FramePermit(p) if p.permit_id == 3
            ));
            let records = popout_candidate(key, &child, facts, 3);
            let admission = peer
                .enqueue_content_group_tracked(TransactionId::from_raw(12), &records)
                .unwrap();
            wire::flush(t, &mut peer, admission);
        })
        .unwrap();
    h.service();
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::CandidateOutcome(late) = wire::read(t, &mut peer).1 else {
                panic!("an outcome for the late frame")
            };
            assert_eq!(
                (late.candidate_generation, late.kind, late.reason),
                (3, 3, ContentReason::Cancelled as u16)
            );
        })
        .unwrap();
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}

#[test]
fn a_reply_after_the_popout_was_withdrawn_has_no_effect_and_is_no_fault() {
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let popout = outside(&h, &mut ContentCaptureState::default());
    let event = issue(&mut h, &popout).unwrap();
    let (_launcher, _launcher_peer, _focus) =
        super::coordination::present_launcher(&mut h, &[output()]);
    h.service();
    let dismissal = h
        .owner
        .with_service(key, |_, t| {
            let [dismissal, cancelled] = [2, 3].map(|kind| {
                let ShellContentRecord::Action(action) = wire::read(t, &mut peer).1 else {
                    panic!("dismissal, then its cancellation")
                };
                assert_eq!((action.event_id, action.kind), (event, kind));
                action
            });
            assert_eq!(cancelled.allocation, dismissal.allocation);
            dismissal
        })
        .unwrap();
    assert!(
        h.backend
            .withdraw_popout(key.grant, OUTPUT, child.allocation)
    );
    flip(&mut h);
    h.service();
    expect_lost(&mut h, key, &mut peer, &child);
    h.owner
        .with_service(key, |_, t| {
            wire::send(
                t,
                &mut peer,
                ShellContentRecord::ActionAck(wire::consumed(&dismissal)),
            )
        })
        .unwrap();
    h.service();
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert!(bar_binding(&h, key).popouts.is_empty());
}

/// Reads the dismissal and, once Session gave up waiting, its cancellation.
#[cfg(feature = "native-session")]
fn expect_dismissal(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    event: u64,
    kind: u16,
) {
    h.owner
        .with_service(key, |_, t| {
            let ShellContentRecord::Action(action) = wire::read(t, peer).1 else {
                panic!("a dismissal record")
            };
            assert_eq!((action.event_id, action.kind), (event, kind));
        })
        .unwrap();
}

/// The owner reads its dismissal and does nothing. A second press inside the
/// deadline does not extend it.
#[cfg(feature = "native-session")]
#[test]
fn an_owner_that_never_answers_an_outside_press_loses_its_popout_at_the_deadline() {
    use crate::shell_component_connections::images::advance_content_clock;
    let mut h = Harness::new();
    let (key, mut peer, child) = open_popout(&mut h);
    let wait = h
        .owner
        .with_service(key, |_, t| {
            u64::from(t.content_limits().unwrap().action_ack_timeout_ms)
        })
        .unwrap();
    let popout = outside(&h, &mut ContentCaptureState::default());
    let event = issue(&mut h, &popout).unwrap();
    expect_dismissal(&mut h, key, &mut peer, event, 2);
    advance_content_clock(wait / 2);
    h.service();
    let binding = bar_binding(&h, key);
    assert!(binding.authority_current, "the owner still has time");
    assert_eq!(binding.popouts.len(), 1);
    assert_eq!(issue(&mut h, &popout), Some(event), "no second deadline");
    advance_content_clock(wait - wait / 2);
    h.service();
    assert!(!bar_binding(&h, key).authority_current);
    expect_dismissal(&mut h, key, &mut peer, event, 3);
    assert!(
        h.backend
            .withdraw_popout(key.grant, OUTPUT, child.allocation)
    );
    flip(&mut h);
    h.service();
    expect_lost(&mut h, key, &mut peer, &child);
    let binding = bar_binding(&h, key);
    assert!(binding.popouts.is_empty() && binding.authority_current);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}

/// The owner's next frame is accepted and not shown yet when the withdrawal
/// falls due. The renderer finishes that frame first, then the withdrawal.
#[cfg(feature = "native-session")]
#[test]
fn a_withdrawal_waits_for_the_frame_in_the_renderer_and_then_completes() {
    let mut h = Harness::new();
    let (key, mut peer, child, facts) = open_popout_with_facts(&mut h);
    submit_popout_frame(&mut h, key, &mut peer, &child, facts, 3);
    h.backend.simulate_submit(output().id);
    h.service();
    assert!(bar_binding(&h, key).authority_current);
    let popout = outside(&h, &mut ContentCaptureState::default());
    let event = issue(&mut h, &popout).unwrap();
    expect_dismissal(&mut h, key, &mut peer, event, 2);
    crate::shell_component_connections::images::advance_content_clock(1000);
    h.service();
    expect_dismissal(&mut h, key, &mut peer, event, 3);
    for _ in 0..3 {
        assert!(
            !h.backend
                .withdraw_popout(key.grant, OUTPUT, child.allocation),
            "the renderer still owes frame 3"
        );
        h.service();
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        assert_eq!(bar_binding(&h, key).popouts.len(), 1);
    }
    h.complete(key, &mut peer, 3);
    h.service();
    assert!(
        h.backend
            .withdraw_popout(key.grant, OUTPUT, child.allocation)
    );
    flip(&mut h);
    h.service();
    expect_lost(&mut h, key, &mut peer, &child);
    let binding = bar_binding(&h, key);
    assert!(binding.popouts.is_empty() && binding.authority_current);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}

/// A popout opens and closes, both presented, while the pointer neither moves
/// nor changes a button. Seat 1 holds a press in another component and seat 2
/// one in the popout's own.
#[test]
fn a_popout_that_came_and_went_under_a_still_pointer_ends_only_a_press_held_elsewhere() {
    use ContentPointerDisposition::{Activated, Cancelled, Captured};
    let mut h = Harness::new();
    let (key, mut peer, child, facts) = open_popout_with_facts(&mut h);
    let mut own = h.backend.runtime().input_projections()[0].content[0].clone();
    own.popouts.clear();
    let mut other = own.clone();
    other.grant.connection_epoch += 1000;
    other.targets[0].grant = other.grant;
    let at = own.targets[0].allocation_logical;
    let button = |state: &mut ContentCaptureState, seat, pressed| {
        resolve_content_pointer_stack(
            state,
            SeatId::from_raw(seat),
            DeviceId::from_raw(seat),
            InputEventKind::PointerButton {
                button: sophia_engine::CHROME_PRIMARY_BUTTON,
                pressed,
            },
            Some(Point {
                x: f64::from(at.x),
                y: f64::from(at.y),
            }),
            std::slice::from_ref(if seat == 1 { &other } else { &own }),
            None,
            false,
        )
    };
    let mut state = ContentCaptureState::default();
    // The opening was before these presses, and a repaint is not another one.
    h.backend
        .runtime_mut()
        .end_presses_under_opened_popouts(&mut state);
    assert_eq!(button(&mut state, 1, true), Captured);
    submit_popout_frame(&mut h, key, &mut peer, &child, facts, 3);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 3);
    h.backend
        .runtime_mut()
        .end_presses_under_opened_popouts(&mut state);
    assert!(matches!(button(&mut state, 1, false), Activated(_)));

    assert_eq!(button(&mut state, 1, true), Captured);
    assert_eq!(button(&mut state, 2, true), Captured);
    let mut h = Harness::new();
    let (key, _peer, child) = open_popout(&mut h);
    assert_eq!(key.grant, own.grant);
    assert!(
        h.backend
            .withdraw_popout(key.grant, OUTPUT, child.allocation)
    );
    flip(&mut h);
    assert!(bar_binding(&h, key).popouts.is_empty());
    h.backend
        .runtime_mut()
        .end_presses_under_opened_popouts(&mut state);
    assert_eq!(button(&mut state, 1, false), Cancelled);
    assert!(matches!(button(&mut state, 2, false), Activated(_)));

    // Nothing is left over for a later press.
    assert_eq!(button(&mut state, 1, true), Captured);
    h.backend
        .runtime_mut()
        .end_presses_under_opened_popouts(&mut state);
    assert!(matches!(button(&mut state, 1, false), Activated(_)));
}

/// The bar and its popout may cover half of this output: 1024 of 2048 pixels,
/// of which the bar holds 64.
#[test]
fn a_popout_over_the_coverage_limit_is_refused_and_the_bar_goes_on() {
    let mut h = Harness::new();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let heads = [output()];
    let facts = scale::publish(&mut h, key, &mut peer, &heads, None);
    let bar = wire::panel_request(key.grant, OUTPUT, 1);
    let parent = scale::allocate(&mut h, key, &mut peer, &heads, &bar);
    let _pixels = h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, facts.facts_generation);
    h.complete(key, &mut peer, 1);
    let shown = bar_binding(&h, key);
    let held = |h: &mut Harness| {
        h.owner
            .with_service(key, |_, t| t.content_allocation_snapshots())
            .expect("the bar stays connected")
    };
    let before = held(&mut h);
    let request = |id: u64, height: u32| ContentAllocationRequest {
        allocation_request_id: id,
        role: 2,
        parent: parent.allocation,
        parent_presentation_epoch: shown.presentation_epoch,
        anchor_parent_rect: ContentPixelRect {
            x: 31,
            y: 0,
            width: 1,
            height: 1,
        },
        desired_height: height,
        ..bar.clone()
    };
    let refused = (2, ContentReason::Budget as u16);

    let over = scale::allocate(&mut h, key, &mut peer, &heads, &request(2, 16));
    assert_eq!((over.status, over.reason), refused);
    assert_eq!(held(&mut h), before);
    assert_eq!(bar_binding(&h, key), shown);

    // The same bar opens one at the limit, and growing past it loses neither.
    let child = scale::allocate(&mut h, key, &mut peer, &heads, &request(3, 15));
    assert_eq!(child.status, 1);
    let both = held(&mut h);
    assert_eq!(both.len(), 2);
    let grown = ContentAllocationRequest {
        operation: 2,
        prior: child.allocation,
        ..request(4, 16)
    };
    let over = scale::allocate(&mut h, key, &mut peer, &heads, &grown);
    assert_eq!((over.status, over.reason), refused);
    assert_eq!(held(&mut h), both);
    assert_eq!(bar_binding(&h, key), shown);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}
