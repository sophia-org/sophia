mod support;
use sophia_engine::{
    KEYBOARD_FOCUS_HANDOFF_CAPACITY, KeyboardFocusHandoffState, OutputUnionPointerState,
    POINTER_FOCUS_HANDOFF_CAPACITY, PointerBoundaryContact, PointerBoundarySide,
    confine_pointer_to_outputs, scene_contains_input_surface,
};
use support::*;

/// Evidence for a lease whose pointer has resolved into another scope.
fn evidence_in_scope(
    lease: &sophia_engine::ApplicationRouteLease,
    resolved_scope: ApplicationRouteScope,
) -> sophia_engine::ApplicationRouteTargetEvidence {
    sophia_engine::ApplicationRouteTargetEvidence {
        resolved_scope,
        ..unchanged_evidence(lease, DeviceId::from_raw(5))
    }
}

/// Evidence for a lease that is unchanged since it was taken.
fn unchanged_evidence(
    lease: &sophia_engine::ApplicationRouteLease,
    device: DeviceId,
) -> sophia_engine::ApplicationRouteTargetEvidence {
    let sophia_engine::ApplicationRouteLeaseBinding::Bound { output, revision } = lease.binding
    else {
        panic!("evidence helper expects a bound lease")
    };
    sophia_engine::ApplicationRouteTargetEvidence {
        resolved_scope: lease.scope,
        target_surface: lease.target_surface,
        target_admission: lease.admission,
        target_eligible: true,
        presentation_revision: revision,
        output,
        device,
        authority_session_epoch: lease.authority_session_epoch,
    }
}

#[test]
fn physical_pointer_is_confined_to_the_nearest_visible_output() {
    let outputs = [
        Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        },
        Rect {
            x: 2560,
            y: 0,
            width: 1920,
            height: 1080,
        },
    ];

    assert_eq!(
        confine_pointer_to_outputs(
            Point {
                x: -500.0,
                y: 900.0
            },
            &outputs
        ),
        Some(Point { x: 0.0, y: 900.0 }),
    );
    assert_eq!(
        confine_pointer_to_outputs(
            Point {
                x: 6000.0,
                y: 1300.0,
            },
            &outputs,
        ),
        Some(Point {
            x: 4479.0,
            y: 1079.0,
        }),
    );
    assert_eq!(
        confine_pointer_to_outputs(
            Point {
                x: 3000.0,
                y: 1300.0,
            },
            &outputs,
        ),
        Some(Point {
            x: 3000.0,
            y: 1079.0,
        }),
    );
}

#[test]
fn output_union_pointer_corrects_overshoot_before_the_first_reverse_delta() {
    let outputs = [
        Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        },
        Rect {
            x: 2560,
            y: 0,
            width: 1920,
            height: 1080,
        },
    ];
    let mut pointer = OutputUnionPointerState::default();
    pointer.set_output_bounds(outputs.to_vec());
    pointer.center_on_primary_output(Size {
        width: 2560,
        height: 1440,
    });

    let edge = pointer.place(Point { x: 6000.0, y: 0.0 }, None);
    assert_eq!(
        edge.position,
        Point {
            x: 4479.0,
            y: 720.0
        }
    );
    assert_eq!(
        edge.contact,
        PointerBoundaryContact {
            horizontal: Some(PointerBoundarySide::Maximum),
            vertical: None,
        }
    );
    assert_eq!(edge.entered, edge.contact);
    assert_eq!(edge.output_index, Some(1));

    let stationary = pointer.place(Point { x: 6000.0, y: 0.0 }, None);
    assert_eq!(stationary.contact, edge.contact);
    assert!(stationary.entered.is_empty());
    assert_eq!(pointer.boundary_metrics().clamps, 1);

    let reversed = pointer.place(Point { x: 5990.0, y: 0.0 }, None);
    assert_eq!(
        reversed.position,
        Point {
            x: 4469.0,
            y: 720.0
        }
    );
    assert_eq!(
        reversed.reversed,
        PointerBoundaryContact {
            horizontal: Some(PointerBoundarySide::Maximum),
            vertical: None,
        }
    );
    assert!(reversed.entered.is_empty());
    assert_eq!(pointer.boundary_metrics().clamps, 1);
    assert_eq!(pointer.boundary_metrics().immediate_reversals, 1);
}

#[test]
fn output_union_pointer_retains_one_edge_entry_during_perpendicular_motion() {
    let mut pointer = OutputUnionPointerState::default();
    pointer.set_output_bounds(vec![Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 80,
    }]);
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 80,
    });

    let edge = pointer.place(Point { x: -500.0, y: 0.0 }, None);
    assert_eq!(
        edge.entered,
        PointerBoundaryContact {
            horizontal: Some(PointerBoundarySide::Minimum),
            vertical: None,
        }
    );

    let perpendicular = pointer.place(Point { x: -500.0, y: 10.0 }, None);
    assert_eq!(perpendicular.contact, edge.contact);
    assert!(perpendicular.entered.is_empty());

    let reversed = pointer.place(Point { x: -490.0, y: 10.0 }, None);
    assert!(reversed.contact.is_empty());
    assert!(reversed.entered.is_empty());
    assert_eq!(reversed.reversed, edge.contact);
}

#[test]
fn output_union_pointer_reports_horizontal_and_vertical_edge_reversals() {
    let cases = [
        (
            Point { x: -500.0, y: 0.0 },
            Point { x: -490.0, y: 0.0 },
            PointerBoundaryContact {
                horizontal: Some(PointerBoundarySide::Minimum),
                vertical: None,
            },
        ),
        (
            Point { x: 500.0, y: 0.0 },
            Point { x: 490.0, y: 0.0 },
            PointerBoundaryContact {
                horizontal: Some(PointerBoundarySide::Maximum),
                vertical: None,
            },
        ),
        (
            Point { x: 0.0, y: -500.0 },
            Point { x: 0.0, y: -490.0 },
            PointerBoundaryContact {
                horizontal: None,
                vertical: Some(PointerBoundarySide::Minimum),
            },
        ),
        (
            Point { x: 0.0, y: 500.0 },
            Point { x: 0.0, y: 490.0 },
            PointerBoundaryContact {
                horizontal: None,
                vertical: Some(PointerBoundarySide::Maximum),
            },
        ),
    ];

    for (edge, reverse, expected) in cases {
        let mut pointer = OutputUnionPointerState::default();
        pointer.set_output_bounds(vec![Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 80,
        }]);
        pointer.center_on_primary_output(Size {
            width: 100,
            height: 80,
        });
        let edge = pointer.place(edge, None);
        assert_eq!(edge.contact, expected);
        assert_eq!(edge.entered, expected);
        assert_eq!(pointer.place(reverse, None).reversed, expected);
        assert_eq!(pointer.boundary_metrics().clamps, 1);
        assert_eq!(pointer.boundary_metrics().immediate_reversals, 1);
    }
}

#[test]
fn physical_pointer_confinement_rejects_invalid_or_missing_geometry() {
    assert_eq!(
        confine_pointer_to_outputs(
            Point {
                x: f64::NAN,
                y: 10.0,
            },
            &[Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            }],
        ),
        None,
    );
    assert_eq!(
        confine_pointer_to_outputs(Point { x: 10.0, y: 10.0 }, &[]),
        None,
    );

    let mut pointer = OutputUnionPointerState::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 80,
    });
    let placement = pointer.place(
        Point {
            x: f64::INFINITY,
            y: 10.0,
        },
        None,
    );
    assert_eq!(placement.position, Point { x: 50.0, y: 40.0 });
    assert_eq!(placement.output_index, Some(0));
    assert!(placement.entered.is_empty());
    assert!(placement.contact.is_empty());
    assert!(placement.reversed.is_empty());
}

#[test]
fn output_union_pointer_reports_free_internal_output_transitions() {
    let mut pointer = OutputUnionPointerState::default();
    pointer.set_output_bounds(vec![
        Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 80,
        },
        Rect {
            x: 100,
            y: 0,
            width: 100,
            height: 80,
        },
    ]);
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 80,
    });

    let right = pointer.place(Point { x: 60.0, y: 0.0 }, None);
    assert_eq!(right.output_index, Some(1));
    assert_eq!(
        right.transition,
        Some(sophia_engine::PointerOutputTransition { from: 0, to: 1 })
    );
    assert!(right.contact.is_empty());

    let left = pointer.place(Point { x: 40.0, y: 0.0 }, None);
    assert_eq!(left.output_index, Some(0));
    assert_eq!(
        left.transition,
        Some(sophia_engine::PointerOutputTransition { from: 1, to: 0 })
    );
    assert!(left.contact.is_empty());
}

#[test]
fn routed_input_coalescer_keeps_latest_stable_motion_until_frame() {
    let mut coalescer = RoutedInputCoalescer::new();

    assert_eq!(
        coalescer.push(motion_event(1, 10.0, 10.0), route(1, 0x30, 10.0, 10.0)),
        RoutedInputQueueAction::BufferedMotion
    );
    assert_eq!(
        coalescer.push(motion_event(2, 20.0, 20.0), route(2, 0x30, 20.0, 20.0)),
        RoutedInputQueueAction::BufferedMotion
    );

    let flush = coalescer.flush_frame().unwrap();

    assert_eq!(flush.reason, RoutedInputFlushReason::FrameBoundary);
    assert_eq!(flush.inputs.len(), 1);
    assert_eq!(flush.inputs[0].event.serial, 2);
    assert!(!coalescer.has_pending_motion());
}

#[test]
fn routed_input_coalescer_flushes_on_target_crossing() {
    let mut coalescer = RoutedInputCoalescer::new();
    coalescer.push(motion_event(1, 10.0, 10.0), route(1, 0x30, 10.0, 10.0));

    let action = coalescer.push(motion_event(2, 11.0, 11.0), route(2, 0x40, 1.0, 1.0));

    let RoutedInputQueueAction::Flushed(flush) = action else {
        panic!("expected target crossing flush");
    };
    assert_eq!(flush.reason, RoutedInputFlushReason::TargetCrossing);
    assert_eq!(
        flush
            .inputs
            .iter()
            .map(|input| input.event.serial)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(!coalescer.has_pending_motion());
}

#[test]
fn routed_input_coalescer_flushes_for_button_and_key_events() {
    let mut coalescer = RoutedInputCoalescer::new();
    coalescer.push(motion_event(1, 10.0, 10.0), route(1, 0x30, 10.0, 10.0));

    let button = input_event(
        2,
        InputEventKind::PointerButton {
            button: 1,
            pressed: true,
        },
        10.0,
        10.0,
    );
    let action = coalescer.push(button, route(2, 0x30, 10.0, 10.0));

    let RoutedInputQueueAction::Flushed(flush) = action else {
        panic!("expected button flush");
    };
    assert_eq!(flush.reason, RoutedInputFlushReason::StateChangingInput);
    assert_eq!(flush.inputs.len(), 2);
    assert!(!coalescer.has_pending_motion());

    let key = input_event(
        3,
        InputEventKind::Key {
            keycode: 38,
            pressed: true,
        },
        0.0,
        0.0,
    );
    let action = coalescer.push(key, route(3, 0x30, 0.0, 0.0));

    let RoutedInputQueueAction::Flushed(flush) = action else {
        panic!("expected key flush");
    };
    assert_eq!(flush.reason, RoutedInputFlushReason::StateChangingInput);
    assert_eq!(flush.inputs.len(), 1);
    assert_eq!(flush.inputs[0].event.serial, 3);
}

#[test]
fn routed_input_coalescer_flushes_for_drag_grab_and_focus_barriers() {
    for reason in [
        RoutedInputFlushReason::DragStateChanged,
        RoutedInputFlushReason::GrabChanged,
        RoutedInputFlushReason::FocusChanged,
    ] {
        let mut coalescer = RoutedInputCoalescer::new();
        coalescer.push(motion_event(1, 10.0, 10.0), route(1, 0x30, 10.0, 10.0));

        let flush = coalescer.flush_barrier(reason).unwrap();

        assert_eq!(flush.reason, reason);
        assert_eq!(flush.inputs.len(), 1);
        assert_eq!(flush.inputs[0].event.serial, 1);
        assert!(!coalescer.has_pending_motion());
    }
}

#[test]
fn transformed_scene_hit_test_routes_to_topmost_layer_local_coordinates() {
    let mut lower = test_layer(0, 0, 0, Region::empty());
    lower.authority_local_id = Some(AuthorityLocalId::new(0x20, 1));
    let mut upper = test_layer(1, 10, 0, Region::empty());
    upper.authority_local_id = Some(AuthorityLocalId::new(0x30, 1));
    upper.transform = scale_translate_transform(2.0, 30.0, 40.0);
    let event = motion_event(70, 50.0, 60.0);

    let route = hit_test_scene_for_input(&event, &[lower, upper]);

    assert_eq!(route.outcome, InputRouteOutcome::Routed);
    assert_eq!(route.target_surface, Some(SurfaceId::new(1, 1)));
    assert_eq!(route.global_position, Point { x: 50.0, y: 60.0 });
    assert_eq!(route.local_position, Some(Point { x: 10.0, y: 10.0 }));
    assert_eq!(route.transform, scale_translate_transform(2.0, 30.0, 40.0));
}

#[test]
fn transformed_scene_hit_test_reports_no_target_for_miss() {
    let mut layer = test_layer(0, 0, 0, Region::empty());
    layer.authority_local_id = Some(AuthorityLocalId::new(0x20, 1));
    layer.transform = scale_translate_transform(2.0, 30.0, 40.0);
    let event = motion_event(71, 10.0, 10.0);

    let route = hit_test_scene_for_input(&event, &[layer]);

    assert_eq!(route.outcome, InputRouteOutcome::NoTarget);
    assert_eq!(route.target_surface, None);
    assert_eq!(route.local_position, None);
}

#[test]
fn surface_hit_test_routes_without_exposing_authority_window_identity() {
    let layer = test_layer(0, 0, 0, Region::empty());
    let event = motion_event(73, 10.0, 10.0);

    let route = hit_test_scene_surface_for_input(&event, &[layer]);

    assert_eq!(route.outcome, InputRouteOutcome::Routed);
    assert_eq!(route.target_surface, Some(SurfaceId::new(0, 1)));
    assert_eq!(route.local_position, Some(Point { x: 10.0, y: 10.0 }));
}

#[test]
fn presented_input_membership_requires_the_exact_renderable_surface_generation() {
    let current = test_layer(8, 0, 0, Region::empty());
    let current_surface = current.surface;
    let replacement = SurfaceId::new(current_surface.index(), 2);
    let mut hidden = current.clone();
    hidden.opacity = 0.0;

    assert!(scene_contains_input_surface(&[current], current_surface));
    assert!(!scene_contains_input_surface(&[hidden], current_surface));
    assert!(!scene_contains_input_surface(&[], current_surface));
    assert!(!scene_contains_input_surface(
        &[test_layer(8, 0, 0, Region::empty())],
        replacement,
    ));
}

#[test]
fn transformed_scene_hit_test_feeds_routed_input_request_generation() {
    let mut layer = test_layer(0, 0, 0, Region::empty());
    layer.authority_local_id = Some(AuthorityLocalId::new(0x30, 1));
    layer.transform = scale_translate_transform(2.0, 30.0, 40.0);
    let event = motion_event(72, 54.0, 64.0);

    let route = hit_test_scene_for_input(&event, &[layer]);
    let request = routed_input_request_from_physical_event(&event, &route).unwrap();

    assert_eq!(request.serial, 72);
    assert_eq!(request.target_surface, SurfaceId::new(0, 1));
    assert_eq!(request.local_position, Point { x: 12.0, y: 12.0 });
    assert_eq!(request.kind, InputEventKind::PointerMotion);
}

#[test]
fn physical_input_route_becomes_authority_request() {
    let event = motion_event(77, 25.0, 35.0);
    let route = route(77, 0x44, 5.0, 6.0);

    let request = routed_input_request_from_physical_event(&event, &route).unwrap();

    assert_eq!(request.serial, 77);
    assert_eq!(request.seat, event.seat);
    assert_eq!(request.device, event.device);
    assert_eq!(request.time_msec, event.time_msec);
    assert_eq!(request.target_surface, SurfaceId::new(0x44, 1));
    assert_eq!(request.local_position, Point { x: 5.0, y: 6.0 });
    assert_eq!(request.kind, InputEventKind::PointerMotion);
}

#[test]
fn selected_surface_route_preserves_drag_outside_its_geometry() {
    let target = SurfaceId::new(0x44, 1);
    let layer = test_layer(0x44, 1, 10, Region::empty());
    let event = motion_event(78, 150.0, 120.0);

    let route = route_scene_surface_for_input(&event, &[layer], target);

    assert_eq!(route.target_surface, Some(target));
    assert_eq!(route.global_position, Point { x: 150.0, y: 120.0 });
    assert_eq!(route.local_position, Some(Point { x: 140.0, y: 120.0 }));
}

#[test]
fn physical_input_flush_becomes_authority_requests_after_state_change() {
    let mut coalescer = RoutedInputCoalescer::new();
    coalescer.push(motion_event(1, 10.0, 10.0), route(1, 0x30, 10.0, 10.0));
    let button = input_event(
        2,
        InputEventKind::PointerButton {
            button: 1,
            pressed: true,
        },
        10.0,
        10.0,
    );

    let RoutedInputQueueAction::Flushed(flush) = coalescer.push(button, route(2, 0x30, 10.0, 10.0))
    else {
        panic!("expected state-changing flush");
    };
    let requests = routed_input_requests_from_flush(&flush).unwrap();

    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].serial, 1);
    assert_eq!(requests[1].serial, 2);
    assert_eq!(
        requests[1].kind,
        InputEventKind::PointerButton {
            button: 1,
            pressed: true
        }
    );
}

#[test]
fn physical_input_route_rejects_malformed_routes() {
    let event = motion_event(1, 10.0, 10.0);
    let mut mismatched = route(2, 0x30, 10.0, 10.0);
    assert_eq!(
        routed_input_request_from_physical_event(&event, &mismatched),
        Err(RoutedInputRequestError::SerialMismatch)
    );

    mismatched.input_serial = 1;
    mismatched.outcome = InputRouteOutcome::NoTarget;
    assert_eq!(
        routed_input_request_from_physical_event(&event, &mismatched),
        Err(RoutedInputRequestError::RouteNotAccepted)
    );

    mismatched.outcome = InputRouteOutcome::Routed;
    mismatched.target_surface = None;
    assert_eq!(
        routed_input_request_from_physical_event(&event, &mismatched),
        Err(RoutedInputRequestError::MissingTargetSurface)
    );

    mismatched.target_surface = Some(SurfaceId::new(0x30, 1));
    mismatched.local_position = None;
    assert_eq!(
        routed_input_request_from_physical_event(&event, &mismatched),
        Err(RoutedInputRequestError::MissingLocalPosition)
    );
}

fn keyboard_handoff_event(serial: u64, target: SurfaceId, pressed: bool) -> InputEventPacket {
    InputEventPacket {
        serial,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(2),
        time_msec: serial,
        kind: InputEventKind::Key {
            keycode: 35,
            pressed,
        },
        global_position: None,
        target_surface: Some(target),
        local_position: None,
    }
}

#[test]
fn keyboard_focus_handoff_releases_one_exact_ordered_sequence() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = KeyboardFocusHandoffState::default();
    handoff
        .defer(
            target,
            100,
            keyboard_handoff_event(1, target, true),
            Some(0),
        )
        .unwrap();
    handoff
        .defer(
            target,
            100,
            keyboard_handoff_event(2, target, false),
            Some(1),
        )
        .unwrap();

    assert!(handoff.take_ready(Some(SurfaceId::new(9, 1))).is_none());
    let ready = handoff.take_ready(Some(target)).unwrap();
    assert_eq!(
        ready
            .into_iter()
            .map(|(event, layout)| (event.serial, layout))
            .collect::<Vec<_>>(),
        [(1, Some(0)), (2, Some(1))]
    );
    assert_eq!(handoff.target(), None);
}

#[test]
fn keyboard_focus_handoff_rejects_retargeting_and_discards_the_prefix() {
    let target = SurfaceId::new(8, 1);
    let replacement = SurfaceId::new(8, 2);
    let mut handoff = KeyboardFocusHandoffState::default();
    handoff
        .defer(target, 100, keyboard_handoff_event(1, target, true), None)
        .unwrap();

    assert!(
        handoff
            .defer(
                replacement,
                101,
                keyboard_handoff_event(2, replacement, false),
                None
            )
            .is_err()
    );
    assert_eq!(handoff.target(), None);
    assert!(handoff.take_ready(Some(target)).is_none());
}

#[test]
fn keyboard_focus_handoff_discards_a_removed_generation_before_acknowledgement() {
    let target = SurfaceId::new(8, 1);
    let replacement = SurfaceId::new(8, 2);
    let mut handoff = KeyboardFocusHandoffState::default();
    handoff
        .defer(target, 100, keyboard_handoff_event(1, target, true), None)
        .unwrap();

    assert!(handoff.cancel_if_target_stale(|surface| surface == replacement));
    assert_eq!(handoff.target(), None);
    assert!(handoff.take_ready(Some(target)).is_none());
}

#[test]
fn keyboard_focus_handoff_expires_and_is_capacity_bounded() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = KeyboardFocusHandoffState::default();
    for serial in 1..=KEYBOARD_FOCUS_HANDOFF_CAPACITY as u64 {
        handoff
            .defer(
                target,
                100,
                keyboard_handoff_event(serial, target, serial % 2 != 0),
                None,
            )
            .unwrap();
    }
    assert!(
        handoff
            .defer(target, 100, keyboard_handoff_event(999, target, true), None)
            .is_err()
    );
    assert_eq!(handoff.target(), None);

    handoff
        .defer(
            target,
            200,
            keyboard_handoff_event(1_000, target, true),
            None,
        )
        .unwrap();
    assert!(!handoff.expire(4_199));
    assert!(handoff.expire(4_200));
    assert_eq!(handoff.target(), None);
}

#[test]
fn pointer_focus_handoff_releases_ordered_input_only_after_focus_applies() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = PointerFocusHandoffState::default();
    let press = handoff_request(
        1,
        target,
        InputEventKind::PointerButton {
            button: 0x110,
            pressed: true,
        },
    );
    let motion = handoff_request(2, target, InputEventKind::PointerMotion);
    let release = handoff_request(
        3,
        target,
        InputEventKind::PointerButton {
            button: 0x110,
            pressed: false,
        },
    );

    handoff.begin(target, 100, press).unwrap();
    handoff.defer(motion).unwrap();
    handoff.defer(release).unwrap();

    assert!(handoff.take_ready(Some(SurfaceId::new(9, 1))).is_none());
    let ready = handoff.take_ready(Some(target)).unwrap();
    assert_eq!(
        ready
            .into_iter()
            .map(|request| request.serial)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(handoff.target(), None);
}

#[test]
fn pointer_focus_handoff_expires_without_frontend_acknowledgment() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = PointerFocusHandoffState::default();
    handoff
        .begin(
            target,
            100,
            handoff_request(1, target, InputEventKind::PointerMotion),
        )
        .unwrap();

    assert!(!handoff.expire(4_099));
    assert!(handoff.expire(4_100));
    assert_eq!(handoff.target(), None);
    assert!(handoff.take_ready(Some(target)).is_none());
}

#[test]
fn pointer_focus_handoff_discards_everything_when_a_target_identity_is_stale() {
    let target = SurfaceId::new(8, 1);
    let replacement = SurfaceId::new(8, 2);
    let mut handoff = PointerFocusHandoffState::default();
    handoff
        .begin(
            target,
            100,
            handoff_request(
                1,
                target,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
            ),
        )
        .unwrap();
    handoff
        .defer(handoff_request(2, target, InputEventKind::PointerMotion))
        .unwrap();

    assert!(handoff.cancel_if_target_stale(|surface| surface == replacement));
    assert_eq!(handoff.target(), None);
    assert!(handoff.take_ready(Some(target)).is_none());
    assert!(!handoff.cancel_if_target_stale(|_| false));
}

#[test]
fn pointer_focus_handoff_coalesces_adjacent_motion() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = PointerFocusHandoffState::default();
    handoff
        .begin(
            target,
            100,
            handoff_request(
                1,
                target,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
            ),
        )
        .unwrap();
    handoff
        .defer(handoff_request(2, target, InputEventKind::PointerMotion))
        .unwrap();
    handoff
        .defer(handoff_request(3, target, InputEventKind::PointerMotion))
        .unwrap();
    handoff
        .defer(handoff_request(
            4,
            target,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: false,
            },
        ))
        .unwrap();

    let ready = handoff.take_ready(Some(target)).unwrap();
    assert_eq!(
        ready
            .into_iter()
            .map(|request| request.serial)
            .collect::<Vec<_>>(),
        [1, 3, 4]
    );
}

#[test]
fn pointer_focus_handoff_capacity_failure_discards_the_atomic_sequence() {
    let target = SurfaceId::new(8, 1);
    let mut handoff = PointerFocusHandoffState::default();
    handoff
        .begin(
            target,
            100,
            handoff_request(
                1,
                target,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
            ),
        )
        .unwrap();
    for serial in 2..=POINTER_FOCUS_HANDOFF_CAPACITY as u64 {
        handoff
            .defer(handoff_request(
                serial,
                target,
                InputEventKind::PointerAxis {
                    horizontal_v120: 0,
                    vertical_v120: 120,
                },
            ))
            .unwrap();
    }

    assert_eq!(
        handoff.defer(handoff_request(
            POINTER_FOCUS_HANDOFF_CAPACITY as u64 + 1,
            target,
            InputEventKind::PointerAxis {
                horizontal_v120: 0,
                vertical_v120: 120,
            },
        )),
        Err("pointer focus handoff capacity exhausted")
    );
    assert_eq!(handoff.target(), None);
    assert!(handoff.take_ready(Some(target)).is_none());
}

/// However the held press goes, its own release is taken once, and only that.
#[test]
fn a_withdrawn_press_takes_its_release_with_it() {
    let target = SurfaceId::new(8, 1);
    let button = |button, pressed| InputEventKind::PointerButton { button, pressed };
    let packet = |request: RoutedInputRequest| InputEventPacket {
        serial: request.serial,
        seat: request.seat,
        device: request.device,
        time_msec: request.time_msec,
        kind: request.kind,
        global_position: None,
        target_surface: None,
        local_position: None,
    };
    let release = packet(handoff_request(9, target, button(0x110, false)));
    let withdrawals: [fn(&mut PointerFocusHandoffState); 3] = [
        |handoff| assert!(handoff.expire(4_100)),
        |handoff| assert!(handoff.cancel_if_target_stale(|_| false)),
        |handoff| {
            let more = handoff_request(3, SurfaceId::new(8, 1), InputEventKind::PointerMotion);
            let axis = InputEventKind::PointerAxis {
                horizontal_v120: 0,
                vertical_v120: 120,
            };
            let axis = RoutedInputRequest { kind: axis, ..more };
            while handoff.defer(axis.clone()).is_ok() {}
        },
    ];
    for withdraw in withdrawals {
        let mut handoff = PointerFocusHandoffState::default();
        // A whole click of another button is held too: nothing of it is to come.
        let press = handoff_request(1, target, button(0x110, true));
        handoff.begin(target, 100, press).unwrap();
        for (serial, pressed) in [(2, true), (3, false)] {
            let other = handoff_request(serial, target, button(0x111, pressed));
            handoff.defer(other).unwrap();
        }
        assert!(!handoff.takes_release(&release), "the press is still held");
        withdraw(&mut handoff);
        assert_eq!(handoff.target(), None);
        let other = packet(handoff_request(8, target, button(0x111, false)));
        assert!(!handoff.takes_release(&other));
        assert!(handoff.takes_release(&release));
        assert!(!handoff.takes_release(&release), "once");
    }
    // Its release never came. The next press of the button is a new one.
    let mut handoff = PointerFocusHandoffState::default();
    let press = handoff_request(1, target, button(0x110, true));
    handoff.begin(target, 100, press.clone()).unwrap();
    handoff.clear();
    assert!(!handoff.takes_release(&packet(press)));
    assert!(!handoff.takes_release(&release));
}

fn handoff_request(
    serial: u64,
    target_surface: SurfaceId,
    kind: InputEventKind,
) -> RoutedInputRequest {
    RoutedInputRequest {
        serial,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(2),
        time_msec: serial,
        target_surface,
        global_position: Point { x: 5.0, y: 6.0 },
        local_position: Point { x: 5.0, y: 6.0 },
        kind,
    }
}

fn route_lease_candidate(
    profile: NamespaceProfile,
    authority: u64,
) -> ApplicationRouteLeaseCandidate {
    ApplicationRouteLeaseCandidate {
        seat: SeatId::from_raw(1),
        origin: ApplicationRouteLeaseOrigin::PointerBoundary,
        target_surface: SurfaceId::new(40, 3),
        admission: ClientAdmissionId::from_raw(7),
        scope: ApplicationRouteScope {
            profile,
            authority: NamespaceId::from_raw(authority),
        },
        authority_session_epoch: 9,
        binding: sophia_engine::ApplicationRouteLeaseBinding::Bound {
            output: OutputId::from_raw(2),
            revision: 11,
        },
        initiating_device: Some(DeviceId::from_raw(5)),
        initiating_button: Some(0x110),
    }
}

#[test]
fn application_route_lease_is_provisional_before_frontend_confirmation() {
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();

    assert_eq!(lease.phase, ApplicationRouteLeasePhase::Provisional);
    assert_eq!(lease.identity.control_epoch, 1);
    assert_eq!(
        state.begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4)),
        Err(ApplicationRouteLeaseError::SeatAlreadyOwned)
    );
    assert_eq!(
        state
            .confirm(lease.identity, lease.target_surface, lease.admission, 9)
            .unwrap()
            .phase,
        ApplicationRouteLeasePhase::Active
    );
}

#[test]
fn explicit_pointer_lease_withholds_input_until_exact_activation() {
    let mut state = ApplicationRouteLeaseState::default();
    let mut candidate = route_lease_candidate(NamespaceProfile::Confined, 4);
    candidate.origin = ApplicationRouteLeaseOrigin::ExplicitPointer;
    candidate.initiating_device = None;
    candidate.initiating_button = None;
    let lease = state.begin_provisional(candidate).unwrap();

    // Still withheld, and now the refusal says what it is waiting on rather
    // than reporting a generic bad phase.
    assert_eq!(
        state.authorize(
            lease.identity,
            unchanged_evidence(&lease, DeviceId::from_raw(99))
        ),
        Err(ApplicationRouteLeaseError::NotRoutable(
            sophia_engine::ApplicationRouteLeaseReadiness::WaitForActivation
        ))
    );
    state
        .confirm(
            lease.identity,
            lease.target_surface,
            lease.admission,
            lease.authority_session_epoch,
        )
        .unwrap();
    assert!(
        state
            .authorize(
                lease.identity,
                unchanged_evidence(&lease, DeviceId::from_raw(99))
            )
            .is_ok()
    );
}

#[test]
fn explicit_pointer_regrab_replaces_the_exact_active_owner_without_a_gap() {
    let mut state = ApplicationRouteLeaseState::default();
    let mut first_candidate = route_lease_candidate(NamespaceProfile::ClassicShared, 4);
    first_candidate.origin = ApplicationRouteLeaseOrigin::ExplicitPointer;
    first_candidate.initiating_device = None;
    first_candidate.initiating_button = None;
    let first = state.begin_provisional(first_candidate).unwrap();
    state
        .confirm(
            first.identity,
            first.target_surface,
            first.admission,
            first.authority_session_epoch,
        )
        .unwrap();

    let mut replacement = first_candidate;
    replacement.target_surface = SurfaceId::new(41, 1);
    replacement.binding = sophia_engine::ApplicationRouteLeaseBinding::Bound {
        output: OutputId::from_raw(2),
        revision: 12,
    };
    let replacement = state
        .replace_explicit_provisional(first.identity, replacement)
        .unwrap();

    assert_ne!(replacement.identity, first.identity);
    assert_eq!(replacement.phase, ApplicationRouteLeasePhase::Provisional);
    assert_eq!(state.lease(first.identity.seat), Some(replacement));
    assert_eq!(
        state.replace_explicit_provisional(first.identity, first_candidate),
        Err(ApplicationRouteLeaseError::IdentityMismatch)
    );
}

#[test]
fn exact_release_does_not_mutate_a_replaced_explicit_pointer_lease() {
    let mut state = ApplicationRouteLeaseState::default();
    let mut candidate = route_lease_candidate(NamespaceProfile::Confined, 4);
    candidate.origin = ApplicationRouteLeaseOrigin::ExplicitPointer;
    candidate.initiating_device = None;
    candidate.initiating_button = None;
    let lease = state.begin_provisional(candidate).unwrap();
    let active = state
        .confirm(
            lease.identity,
            lease.target_surface,
            lease.admission,
            lease.authority_session_epoch,
        )
        .unwrap();

    let stale = ApplicationRouteLeaseIdentity {
        frontend_sequence: lease.identity.frontend_sequence + 1,
        ..lease.identity
    };
    assert_eq!(
        state.request_exact_release(stale, lease.admission, 50),
        Err(ApplicationRouteLeaseError::IdentityMismatch)
    );
    assert_eq!(state.lease(lease.identity.seat), Some(active));
}

#[test]
fn application_route_lease_rejects_stale_confirmation_after_security_transition() {
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();
    assert_eq!(state.security_transition().unwrap(), [lease]);
    assert_eq!(state.control_epoch(), 2);
    assert_eq!(
        state.confirm(lease.identity, lease.target_surface, lease.admission, 9),
        Err(ApplicationRouteLeaseError::StaleControlEpoch)
    );
    assert_eq!(state.lease(SeatId::from_raw(1)), None);
}

#[test]
fn confined_and_classic_application_route_scopes_do_not_cross_security_domains() {
    let mut confined = ApplicationRouteLeaseState::default();
    let confined_lease = confined
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();
    confined
        .confirm(
            confined_lease.identity,
            confined_lease.target_surface,
            confined_lease.admission,
            9,
        )
        .unwrap();
    assert!(
        confined
            .authorize(
                confined_lease.identity,
                evidence_in_scope(
                    &confined_lease,
                    ApplicationRouteScope {
                        profile: NamespaceProfile::Confined,
                        authority: NamespaceId::from_raw(4),
                    }
                )
            )
            .is_ok()
    );
    assert_eq!(
        confined.authorize(
            confined_lease.identity,
            evidence_in_scope(
                &confined_lease,
                ApplicationRouteScope {
                    profile: NamespaceProfile::Confined,
                    authority: NamespaceId::from_raw(5),
                }
            )
        ),
        Err(ApplicationRouteLeaseError::OutsideScope)
    );
    assert_eq!(
        confined.authorize(
            confined_lease.identity,
            unchanged_evidence(&confined_lease, DeviceId::from_raw(6)),
        ),
        Err(ApplicationRouteLeaseError::WrongDevice)
    );

    let mut classic = ApplicationRouteLeaseState::default();
    let classic_lease = classic
        .begin_provisional(route_lease_candidate(NamespaceProfile::ClassicShared, 4))
        .unwrap();
    classic
        .confirm(
            classic_lease.identity,
            classic_lease.target_surface,
            classic_lease.admission,
            9,
        )
        .unwrap();
    assert!(
        classic
            .authorize(
                classic_lease.identity,
                evidence_in_scope(
                    &classic_lease,
                    ApplicationRouteScope {
                        profile: NamespaceProfile::ClassicShared,
                        authority: NamespaceId::from_raw(99),
                    }
                )
            )
            .is_ok()
    );
    assert_eq!(
        classic.authorize(
            classic_lease.identity,
            evidence_in_scope(
                &classic_lease,
                ApplicationRouteScope {
                    profile: NamespaceProfile::Confined,
                    authority: NamespaceId::from_raw(4),
                }
            )
        ),
        Err(ApplicationRouteLeaseError::OutsideScope)
    );
}

#[test]
fn application_route_release_requires_exact_ack_and_times_out_fail_closed() {
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();
    state
        .confirm(lease.identity, lease.target_surface, lease.admission, 9)
        .unwrap();
    let releasing = state.request_release(lease.identity.seat, 1_000).unwrap();
    assert!(matches!(
        releasing.phase,
        ApplicationRouteLeasePhase::Releasing {
            deadline_msec: 1_500
        }
    ));
    let stale = ApplicationRouteLeaseIdentity {
        frontend_sequence: releasing.identity.frontend_sequence + 1,
        ..releasing.identity
    };
    assert_eq!(
        state.acknowledge_release(stale, releasing.admission),
        Err(ApplicationRouteLeaseError::IdentityMismatch)
    );
    assert_eq!(
        state.observe_timeout(lease.identity.seat, 1_499),
        ApplicationRouteLeaseTimeout::Pending
    );
    assert_eq!(
        state.observe_timeout(lease.identity.seat, 1_500),
        ApplicationRouteLeaseTimeout::Quarantine(releasing)
    );
    assert_eq!(state.lease(lease.identity.seat), None);
}

#[test]
fn presentation_or_admission_invalidation_cancels_exact_route_leases() {
    let mut state = ApplicationRouteLeaseState::default();
    let first = state
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();
    assert_eq!(state.lose_output(OutputId::from_raw(2)), [first]);

    let second = state
        .begin_provisional(route_lease_candidate(NamespaceProfile::Confined, 4))
        .unwrap();
    assert_eq!(
        state.revoke_admission(ClientAdmissionId::from_raw(7)),
        [second]
    );
    assert_eq!(state.lease(SeatId::from_raw(1)), None);
}

/// A shaped input region punches through to whatever is beneath it.
///
/// This is what a Qt panel asks for when it sets an input shape: the parts of
/// its window that are not the panel should not swallow clicks. Skipping the
/// layer rather than consuming the event is what makes that true, and it is
/// the behaviour that had to exist before SHAPE could honestly be advertised.
#[test]
fn a_shaped_input_region_lets_a_click_fall_through_to_the_layer_beneath() {
    let mut lower = test_layer(0, 0, 0, Region::empty());
    lower.authority_local_id = Some(AuthorityLocalId::new(0x20, 1));
    let mut upper = test_layer(1, 0, 1, Region::empty());
    upper.authority_local_id = Some(AuthorityLocalId::new(0x30, 1));
    // The upper layer answers only in its left half.
    upper.input_region = Some(Region {
        rects: vec![Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 100,
        }],
    });

    // Inside the region: the upper layer takes it.
    let route =
        hit_test_scene_for_input(&motion_event(80, 5.0, 5.0), &[lower.clone(), upper.clone()]);
    assert_eq!(route.target_surface, Some(SurfaceId::new(1, 1)));

    // Outside it: the click reaches the layer beneath rather than being
    // swallowed by the shaped one.
    let route = hit_test_scene_for_input(
        &motion_event(81, 50.0, 5.0),
        &[lower.clone(), upper.clone()],
    );
    assert_eq!(
        route.target_surface,
        Some(SurfaceId::new(0, 1)),
        "a click outside the input shape belongs to what is underneath"
    );
    assert_eq!(route.outcome, InputRouteOutcome::Routed);
}

/// An empty input region is wholly click-through, and an absent one is
/// wholly interactive.
///
/// These are different answers, and the difference is exactly the tri-state
/// the shape store keeps: a client that sets an empty shape has asked for
/// every click to pass, which is not the same as never having asked.
#[test]
fn an_empty_input_region_is_click_through_and_an_absent_one_is_not() {
    let mut lower = test_layer(0, 0, 0, Region::empty());
    lower.authority_local_id = Some(AuthorityLocalId::new(0x20, 1));

    let mut empty = test_layer(1, 0, 1, Region::empty());
    empty.authority_local_id = Some(AuthorityLocalId::new(0x30, 1));
    empty.input_region = Some(Region::empty());
    let route = hit_test_scene_for_input(&motion_event(82, 5.0, 5.0), &[lower.clone(), empty]);
    assert_eq!(
        route.target_surface,
        Some(SurfaceId::new(0, 1)),
        "an explicitly empty input shape passes every click"
    );

    let mut unset = test_layer(1, 0, 1, Region::empty());
    unset.authority_local_id = Some(AuthorityLocalId::new(0x30, 1));
    assert_eq!(unset.input_region, None);
    let route = hit_test_scene_for_input(&motion_event(83, 5.0, 5.0), &[lower, unset]);
    assert_eq!(
        route.target_surface,
        Some(SurfaceId::new(1, 1)),
        "a window that never shaped its input answers everywhere"
    );
}
