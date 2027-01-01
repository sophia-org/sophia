// Physical pointer routing with a window hanging over the next output (t400).
// Included by application_lease_routing.rs, whose fixtures it uses.

const OVERHANGING: SurfaceId = SurfaceId::new(201, 1);
const NEIGHBOUR: SurfaceId = SurfaceId::new(202, 1);

/// What one batch delivered, and how many lease releases it asked for.
type TwoOutputBatch = (
    PhysicalInputRouteReport,
    Vec<sophia_protocol::RoutedInputRequest>,
    usize,
);

/// Routes `events` on two 100-wide outputs side by side. The first presents a
/// 120-wide window at x 20..140, so 40 of it lie over the second. The second
/// presents the neighbour, filling it, or nothing. The overhanging window is
/// stacked above the neighbour, so only the choice of list can favour the
/// neighbour. An event's x is a desktop position: the pointer has no offset.
fn route_on_two_outputs(
    events: Vec<InputEventPacket>,
    neighbour: bool,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
) -> TwoOutputBatch {
    let size = Size {
        width: 100,
        height: 100,
    };
    let outputs = [1, 2].map(|id| sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(id),
        size,
        scale: 1,
    });
    pointer.set_output_bounds(
        wm_output_bounds(&outputs)
            .into_iter()
            .map(|(_, bounds)| bounds)
            .collect(),
    );
    let mut layout = PersistentLiveLayout::default();
    let mut wide = add_surface(&mut layout, OVERHANGING, admission(1, 4), 20);
    wide.geometry.width = 120;
    wide.source_size.width = 120;
    wide.stack_rank = 300;
    // The same namespace, so a drag is not refused for leaving its scope.
    let beside = add_surface(&mut layout, NEIGHBOUR, admission(2, 4), 100);
    for surface in [OVERHANGING, NEIGHBOUR] {
        layout.presentation_roles.insert(
            surface,
            sophia_protocol::SurfacePresentationRole::PolicyManaged,
        );
    }
    let first = projection(vec![wide]);
    let mut second = projection(neighbour.then_some(beside).into_iter().collect());
    second.output = outputs[1].id;
    second.epoch = 9;
    route_presented_outputs(
        events,
        state,
        pointer,
        &layout,
        (&outputs, &[first, second]),
        PhysicalInputRoutingMode::Full,
        None,
    )
}

pub(in crate::live_session) fn route_presented_outputs<'a>(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    layout: &PersistentLiveLayout,
    (outputs, projections): (
        &[sophia_engine::HeadlessOutput],
        &[sophia_backend_live::LivePresentedInputProjection],
    ),
    mode: PhysicalInputRoutingMode,
    content: impl Into<ContentRouting<'a>>,
) -> TwoOutputBatch {
    let primary = projections
        .iter()
        .find(|p| p.output == outputs[0].id)
        .unwrap();
    let (sender, receiver) = sync_channel(32);
    let (release_sender, release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    let report = route_input_events_with_launcher(
        events,
        &InputFocusState::new(),
        &[],
        // As the owner loop passes them: the first output's own.
        &primary.layers,
        &layout.presentation_roles,
        &layout.client_routes,
        &sender,
        &mut FrontendKeyMapper::new(),
        &mut repeat,
        &keymap,
        &mut SessionClientKeyState::default(),
        &mut EmergencyChordState::awaiting_arm(),
        &mut VirtualTerminalChordState::default(),
        &mut PhysicalKeyboardCoverage::default(),
        None,
        pointer,
        true,
        false,
        false,
        mode,
        &mut 1,
        10,
        None,
        None,
        None,
        None,
        None,
        Some(state),
        Some(&mut sophia_engine::ChromeCaptureState::default()),
        Some(&mut sophia_engine::PresentedChromeCaptureState::default()),
        content,
        Some(&release_sender),
        Some(primary.output),
        primary.epoch,
        Some(projections),
        Some(outputs),
        None,
        None,
        Some(&mut PendingLeaseInput::default()),
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut None,
        std::time::Duration::ZERO,
        None,
    )
    .unwrap();
    let delivered = receiver
        .try_iter()
        .map(|routed: AuthorityRoutedInput| routed.request)
        .collect();
    (report, delivered, release_receiver.try_iter().count())
}

/// Motion to `x`, then a press there.
fn click_at(x: f64) -> Vec<InputEventPacket> {
    let press = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    vec![
        event(1, InputEventKind::PointerMotion, x),
        event(2, press, x),
    ]
}

/// The window takes the pointer up to its own output's last column. One column
/// further its rectangle still covers the point, but that output does not show
/// it: the click goes to the window presented there, or to nobody.
#[test]
fn an_overhanging_window_takes_the_pointer_only_on_its_own_output() {
    for (x, neighbour, output, revision, target) in [
        (99.0, false, 1, 5, Some((OVERHANGING, 79.0))),
        (99.0, true, 1, 5, Some((OVERHANGING, 79.0))),
        (100.0, false, 2, 9, None),
        (100.0, true, 2, 9, Some((NEIGHBOUR, 0.0))),
    ] {
        let output = OutputId::from_raw(output);
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = SessionPointerPlacement::default();
        let (report, delivered, _) =
            route_on_two_outputs(click_at(x), neighbour, &mut state, &mut pointer);
        let case = format!("x={x} neighbour={neighbour}");
        assert_eq!(
            delivered
                .iter()
                .map(|request| (request.target_surface, request.local_position))
                .collect::<Vec<_>>(),
            target.map_or_else(Vec::new, |(surface, x)| vec![
                (surface, Point { x, y: 10.0 });
                2
            ]),
            "{case}"
        );
        assert_eq!(
            report.pointer_buttons_suppressed_no_target,
            usize::from(target.is_none()),
            "{case}"
        );
        assert_eq!(
            report.policy_inputs,
            vec![PhysicalPolicyInput::Hover(PresentedPointerFocus {
                output,
                target: target.map(|(surface, _)| surface),
            })],
            "{case}"
        );
        // A press binds its lease to the output it was made on.
        assert_eq!(
            state
                .lease(SeatId::from_raw(1))
                .map(|lease| (lease.target_surface, lease.binding())),
            target.map(|(surface, _)| (
                surface,
                ApplicationRouteLeaseBinding::Bound { output, revision }
            )),
            "{case}"
        );
    }
}

/// A press is pinned to its output. Dragging along the window is delivered up
/// to the edge; past it the lease is released, though the window's rectangle
/// runs on, and neither window receives the rest of the drag.
#[test]
fn a_drag_along_an_overhanging_window_ends_at_its_outputs_edge() {
    for neighbour in [false, true] {
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = SessionPointerPlacement::default();
        let mut events = click_at(50.0);
        events.push(event(3, InputEventKind::PointerMotion, 99.0));
        let (report, delivered, releases) =
            route_on_two_outputs(events, neighbour, &mut state, &mut pointer);
        assert_eq!(
            delivered
                .iter()
                .map(|request| (request.target_surface, request.local_position.x))
                .collect::<Vec<_>>(),
            [30.0, 30.0, 79.0].map(|x| (OVERHANGING, x))
        );
        assert_eq!((report.pointer_lease_rejections, releases), (0, 0));

        let release = InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        };
        let (report, delivered, releases) = route_on_two_outputs(
            vec![
                event(4, InputEventKind::PointerMotion, 100.0),
                event(5, release, 100.0),
            ],
            neighbour,
            &mut state,
            &mut pointer,
        );
        assert!(delivered.is_empty(), "neighbour={neighbour}: {delivered:?}");
        assert_eq!((report.pointer_lease_rejections, releases), (1, 1));
        assert_eq!(
            state.routing_readiness(SeatId::from_raw(1)),
            Some(ApplicationRouteLeaseReadiness::Releasing)
        );
    }
}

// One connection, the same target number on both outputs, and two different
// allocations. The bar is 24 logical units high on each. Only the lower
// output is scaled, so its target starts at pixel 40 rather than pixel 20.
fn presented_bar(
    head: sophia_engine::HeadlessOutput,
    viewport: Rect,
) -> sophia_backend_live::LivePresentedInputProjection {
    use sophia_engine::{
        PresentedContentBinding, PresentedContentTarget, PresentedContentTransform,
    };
    use sophia_protocol::{
        ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
    };
    let grant = ContentGrant {
        connection_epoch: 3,
        content_grant_epoch: 4,
    };
    let output = ContentOutputId {
        id: head.id.raw(),
        generation: 1,
    };
    let allocation = ContentAllocationId {
        id: output.id,
        generation: 1,
    };
    let logical = ContentLogicalRect {
        x: 0,
        y: 0,
        width: viewport.width.try_into().unwrap(),
        height: 24,
    };
    let pixel = ContentPixelRect {
        x: 0,
        y: 0,
        width: head.size.width.try_into().unwrap(),
        height: 24 * head.scale,
    };
    let mut scene = projection(Vec::new());
    scene.output = head.id;
    scene.epoch = 5 + output.id;
    let mut binding = PresentedContentBinding {
        grant,
        output,
        candidate_generation: 1,
        presentation_epoch: scene.epoch,
        interaction_generation: 1,
        transform: PresentedContentTransform {
            viewport,
            layout_generation: 1,
        },
        authority_current: true,
        targets: vec![PresentedContentTarget {
            pointer: Default::default(),
            continuity: None,
            scale_generation: 1,
            grant,
            output,
            candidate_generation: 1,
            presentation_epoch: scene.epoch,
            interaction_generation: 1,
            allocation,
            allocation_logical: logical,
            allocation_pixel: pixel,
            target_id: 7,
            target_generation: 1,
            action_id: 9,
            bounds_px: ContentPixelRect {
                x: (20 * head.scale).try_into().unwrap(),
                width: 20 * head.scale,
                ..pixel
            },
        }],
        popouts: Vec::new(),
        allocations: vec![(allocation, logical, pixel)],
    };
    sophia_engine::reconcile_content_continuity(None, &mut binding);
    scene.content.push(binding);
    scene
}

fn stacked_outputs() -> ([sophia_engine::HeadlessOutput; 2], [Rect; 2]) {
    let upper = Rect {
        x: 0,
        y: 0,
        width: 1280,
        height: 720,
    };
    let lower = Rect {
        x: 160,
        y: 720,
        width: 960,
        height: 540,
    };
    let heads =
        [(1, upper, 1), (2, lower, 2)].map(|(id, viewport, scale)| sophia_engine::HeadlessOutput {
            id: OutputId::from_raw(id),
            size: Size {
                width: viewport.width * scale,
                height: viewport.height * scale,
            },
            scale: scale.try_into().unwrap(),
        });
    (heads, [upper, lower])
}

fn click_stacked(
    outputs: &[sophia_engine::HeadlessOutput],
    bounds: &[Rect],
    projections: &[sophia_backend_live::LivePresentedInputProjection],
    x: f64,
    y: f64,
) -> PhysicalInputRouteReport {
    let mut events = click_at(x);
    events.push(event(
        3,
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
        x,
    ));
    for packet in &mut events {
        packet.global_position = Some(Point { x, y });
    }
    let mut pointer = SessionPointerPlacement::default();
    pointer.set_output_bounds(bounds.to_vec());
    let (report, delivered, releases) = route_presented_outputs(
        events,
        &mut ApplicationRouteLeaseState::default(),
        &mut pointer,
        &PersistentLiveLayout::default(),
        (outputs, projections),
        PhysicalInputRoutingMode::Full,
        Some(&mut sophia_engine::ContentCaptureState::default()),
    );
    assert!(delivered.is_empty());
    assert_eq!(releases, 0);
    report
}

#[test]
fn stacked_bars_select_the_presented_output_before_applying_its_scale() {
    let (outputs, bounds) = stacked_outputs();
    let upper = presented_bar(outputs[0], bounds[0]);
    let lower = presented_bar(outputs[1], bounds[1]);
    let upper_target = upper.content[0].targets.as_slice();
    let lower_target = lower.content[0].targets.as_slice();
    for projections in [[&upper, &lower], [&lower, &upper]] {
        let projections = projections.map(Clone::clone);
        for (x, y, expected) in [
            (20.0, 0.0, upper_target),
            (40.0, 0.0, &[]),
            (180.0, 719.0, &[]),
            (179.5, 720.0, &[]),
            (180.0, 720.0, lower_target),
            (199.5, 743.5, lower_target),
            (200.0, 720.0, &[]),
            (180.0, 744.0, &[]),
        ] {
            let report = click_stacked(&outputs, &bounds, &projections, x, y);
            assert_eq!(
                report.content_activations, expected,
                "({x},{y}), first projection {:?}",
                projections[0].output
            );
            assert!(report.content_dismissals.is_empty());
        }
    }
}

#[test]
fn stacked_lower_output_without_a_retired_projection_borrows_nothing() {
    let (outputs, bounds) = stacked_outputs();
    let upper = presented_bar(outputs[0], bounds[0]);
    let report = click_stacked(&outputs, &bounds, &[upper], 180.0, 720.0);
    assert!(report.content_activations.is_empty());
    assert!(report.content_dismissals.is_empty());
    assert!(report.policy_inputs.is_empty(), "no hover on the primary");
    assert_eq!(report.chrome_events_consumed, 0);
    assert_eq!(report.pointer_buttons_suppressed_no_target, 2);
}

#[test]
fn stacked_lower_bar_click_only_dismisses_the_upper_popout() {
    let (outputs, bounds) = stacked_outputs();
    let mut upper = presented_bar(outputs[0], bounds[0]);
    let lower = presented_bar(outputs[1], bounds[1]);
    let owner = &mut upper.content[0];
    let (parent, mut logical, mut pixel) = owner.allocations[0];
    let allocation = sophia_protocol::ContentAllocationId {
        id: 3,
        generation: 1,
    };
    logical.y = 24;
    pixel.y = 24;
    owner.allocations.push((allocation, logical, pixel));
    owner.popouts.push(sophia_engine::PresentedContentPopout {
        allocation,
        parent,
        surface_index: 1,
    });
    let expected = sophia_engine::PresentedContentDismissal {
        grant: owner.grant,
        output: owner.output,
        candidate_generation: owner.candidate_generation,
        presentation_epoch: owner.presentation_epoch,
        interaction_generation: owner.interaction_generation,
        allocation,
    };
    let report = click_stacked(&outputs, &bounds, &[lower, upper], 180.0, 720.0);
    assert_eq!(report.content_dismissals, [expected]);
    assert!(report.content_activations.is_empty());
    assert_eq!(report.pointer_buttons_suppressed_no_target, 0);
}

#[cfg(feature = "experimental-target-pointer")]
#[path = "pointer_turn.rs"]
mod pointer_turn;

/// A release can arrive on the same turn as a cover or after the owner
/// already cancelled the press. It must neither activate nor eat the next press.
#[test]
fn a_covered_release_settles_the_original_button_before_the_next_press() {
    use PhysicalInputRoutingMode::{ControlPlaneOnly, CursorOnly, Full, ShortcutsOnly};
    let (heads, rects) = stacked_outputs();
    let scene = presented_bar(heads[0], rects[0]);
    for mode in [Full, ControlPlaneOnly, ShortcutsOnly, CursorOnly] {
        for descriptor in [false, true] {
            for cancelled in [false, true] {
                let mut covered = scene.clone();
                if descriptor {
                    covered.descriptor_occlusion = Some(rects[0]);
                } else {
                    covered.chrome_occlusion = Some(rects[0]);
                }
                let mut pointer = SessionPointerPlacement::default();
                pointer.set_output_bounds(rects.to_vec());
                let mut captures = sophia_engine::ContentCaptureState::default();
                let mut route = |captures: &mut sophia_engine::ContentCaptureState,
                                 serial,
                                 pressed,
                                 mode,
                                 picture: &_| {
                    let packet = event(
                        serial,
                        InputEventKind::PointerButton {
                            button: 272,
                            pressed,
                        },
                        25.,
                    );
                    let (report, delivered, _) = route_presented_outputs(
                        vec![packet],
                        &mut ApplicationRouteLeaseState::default(),
                        &mut pointer,
                        &PersistentLiveLayout::default(),
                        (&heads, std::slice::from_ref(picture)),
                        mode,
                        Some(captures),
                    );
                    assert!(delivered.is_empty());
                    report
                };
                let seat = SeatId::from_raw(1);
                assert_eq!(
                    route(&mut captures, 1, true, Full, &scene).chrome_captures_started,
                    1
                );
                if cancelled {
                    captures.cancel_content_pointer(seat);
                }
                let report = route(&mut captures, 2, false, mode, &covered);
                assert_eq!(report.chrome_actions_activated, 0);
                assert!(report.content_activations.is_empty());
                assert!(
                    !captures.owes_content_release(
                        seat,
                        sophia_protocol::DeviceId::from_raw(1),
                        272
                    ),
                    "{mode:?} descriptor={descriptor} cancelled={cancelled}"
                );
                assert_eq!(
                    route(&mut captures, 3, true, Full, &scene).chrome_captures_started,
                    1
                );
                assert_eq!(
                    route(&mut captures, 4, false, Full, &scene).content_activations,
                    scene.content[0].targets
                );
            }
        }
    }
}

#[test]
fn a_launcher_cover_retires_only_the_matching_chrome_release() {
    let (heads, rects) = stacked_outputs();
    let mut indicators = sophia_engine::ChromeCaptureState::default();
    let mut switcher = sophia_engine::PresentedChromeCaptureState::default();
    let output = heads[0].id;
    let geometry = rects[0];
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let mut up = event(2, button(false), 25.);
    let seat = up.seat;
    let device = up.device;
    let position = up.global_position;
    let indicator = sophia_engine::IndicatorChromeHitTarget {
        publication_generation: 1,
        connection_epoch: 1,
        output,
        indicator: 1,
        action: Some(sophia_protocol::WmActionId::from_raw(1)),
        geometry,
    };
    let row = sophia_engine::PresentedChromeTarget {
        id: sophia_engine::PresentedChromeTargetId {
            authority_session_epoch: 5,
            slot: 2,
            generation: 8,
            tab_generation: None,
        },
        output,
        geometry,
        action: sophia_protocol::ToplevelActionCapabilityRef {
            token: 2,
            issuer_epoch: 3,
            issuer_revocation_epoch: 4,
            recipient_epoch: 5,
            target_slot: 2,
            target_generation: 8,
        },
    };
    for descriptor in [false, true] {
        if descriptor {
            assert_eq!(
                sophia_engine::resolve_presented_chrome_pointer_event(
                    &mut switcher,
                    seat,
                    device,
                    button(true),
                    position,
                    Some(output),
                    1,
                    std::slice::from_ref(&row),
                    None,
                    false
                )
                .unwrap(),
                sophia_engine::PresentedChromePointerDisposition::Captured
            );
        } else {
            assert_eq!(
                sophia_engine::resolve_chrome_pointer_event(
                    &mut indicators,
                    seat,
                    device,
                    button(true),
                    position,
                    Some(output),
                    1,
                    std::slice::from_ref(&indicator),
                    None,
                    false
                )
                .unwrap(),
                sophia_engine::ChromePointerDisposition::Captured
            );
        }
        up.device = sophia_protocol::DeviceId::from_raw(2);
        assert!(!release_covered_chrome(&up, Some(&mut indicators), Some(&mut switcher)).unwrap());
        up.device = device;
        assert!(release_covered_chrome(&up, Some(&mut indicators), Some(&mut switcher)).unwrap());
        assert!(indicators.capture(seat).is_none() && switcher.capture(seat).is_none());
        assert!(!release_covered_chrome(&up, Some(&mut indicators), Some(&mut switcher)).unwrap());
    }
}
