//! The owner refreshes a negotiated bar even on a turn without input.
use super::*;
use crate::live_session::component_service::pointer::PointerTurn;
use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition as Disposition, LauncherCapture,
    resolve_content_pointer_input,
};
use sophia_protocol::{DeviceId, NativeLauncherBinding, SeatId};

const AT: Point = Point { x: 25., y: 10. };

#[test]
fn a_focused_launcher_keeps_its_row_press_across_a_bar_refresh() {
    let (heads, rects) = stacked_outputs();
    let scene = presented_bar(heads[0], rects[0]);
    let row = &scene.content[0].targets[0];
    let mut launcher = LauncherCapture::default();
    let mut captures = ContentCaptureState::default();
    let seat = SeatId::from_raw(1);
    let click = |state: &mut ContentCaptureState,
                 scene: &sophia_backend_live::LivePresentedInputProjection,
                 pressed| {
        resolve_content_pointer_input(
            state,
            seat,
            DeviceId::from_raw(1),
            InputEventKind::PointerButton {
                button: 272,
                pressed,
            },
            Some(AT),
            &scene.content,
            None,
            false,
        )
        .disposition
    };
    let binding = NativeLauncherBinding {
        grant: row.grant,
        opening: 3,
        output: row.output,
        allocation: row.allocation,
        catalog_generation: 7,
        candidate_generation: row.candidate_generation,
        presentation_epoch: row.presentation_epoch,
        interaction_generation: row.interaction_generation,
        state_revision: 8,
        focus_lease: 6,
    };
    launcher.present_native(Some(binding));
    assert_eq!(click(&mut captures, &scene, true), Disposition::Captured);
    let empty_turn = |captures: &mut ContentCaptureState, launcher: &LauncherCapture| {
        PointerTurn {
            launcher,
            application: false,
            modal: false,
        }
        .resolve(captures, seat, Some(AT), Some(&scene), None)
    };
    empty_turn(&mut captures, &launcher);
    assert_eq!(
        click(&mut captures, &scene, false),
        Disposition::Activated(row.clone())
    );

    // The launcher redraws the same row while the button is down. Its
    // first picture's identity is stale, but the row still has authority.
    assert_eq!(click(&mut captures, &scene, true), Disposition::Captured);
    let mut paint = scene.clone();
    let mut current = binding;
    current.candidate_generation += 1;
    current.presentation_epoch += 1;
    current.focus_lease += 1;
    paint.epoch = current.presentation_epoch;
    let next = &mut paint.content[0];
    next.candidate_generation = current.candidate_generation;
    next.presentation_epoch = current.presentation_epoch;
    next.targets[0].candidate_generation = current.candidate_generation;
    next.targets[0].presentation_epoch = current.presentation_epoch;
    sophia_engine::reconcile_content_continuity(Some(&scene.content[0]), next);
    launcher.present_native(Some(current));
    PointerTurn {
        launcher: &launcher,
        application: false,
        modal: false,
    }
    .resolve(&mut captures, seat, Some(AT), Some(&paint), None);
    assert_eq!(
        click(&mut captures, &paint, false),
        Disposition::Activated(paint.content[0].targets[0].clone())
    );

    // An unrelated press cannot follow the launcher to a different grant.
    assert_eq!(click(&mut captures, &scene, true), Disposition::Captured);
    let mut replacement = binding;
    replacement.grant.connection_epoch += 1;
    launcher.present_native(Some(replacement));
    assert_eq!(empty_turn(&mut captures, &launcher).unwrap().1, 4);
    assert_eq!(click(&mut captures, &scene, false), Disposition::Consumed);
}

#[test]
fn a_still_pointer_cannot_see_through_a_sheet_or_switcher() {
    let (heads, rects) = stacked_outputs();
    let mut scene = presented_bar(heads[0], rects[0]);
    scene.content[0].targets[0].pointer.hover = true;
    let launcher = LauncherCapture::default();
    let mut captures = ContentCaptureState::default();
    let seat = SeatId::from_raw(1);
    let refresh = |captures: &mut ContentCaptureState, scene: &_, modal, application| {
        PointerTurn {
            launcher: &launcher,
            application,
            modal,
        }
        .resolve(captures, seat, Some(AT), Some(scene), None)
        .unwrap()
    };
    assert!(
        refresh(&mut captures, &scene, false, false)
            .0
            .hover
            .over
            .is_some()
    );
    assert!(
        refresh(&mut captures, &scene, true, false)
            .0
            .hover
            .clear
            .is_some()
    );
    scene.descriptor_occlusion = Some(rects[0]);
    assert!(
        refresh(&mut captures, &scene, false, false)
            .0
            .hover
            .over
            .is_none()
    );
    scene.descriptor_occlusion = None;
    scene.chrome_occlusion = Some(rects[0]);
    assert!(
        refresh(&mut captures, &scene, false, false)
            .0
            .hover
            .over
            .is_none()
    );
    scene.chrome_occlusion.as_mut().unwrap().width = 25;
    assert!(
        refresh(&mut captures, &scene, false, false)
            .0
            .hover
            .over
            .is_some()
    );
    let (blocked, reason) = refresh(&mut captures, &scene, false, true);
    assert_eq!(reason, 5);
    assert!(blocked.hover.clear.is_some());
}

#[test]
fn a_focus_handoff_and_a_floating_move_each_claim_the_pointer_without_a_lease() {
    let mut handoff = PointerFocusHandoffState::default();
    let mut gesture = FloatingPointerGestureState::default();
    let seat = SeatId::from_raw(1);
    let kind = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    let target = SurfaceId::new(2, 1);
    let owned = |h: &PointerFocusHandoffState, g: &FloatingPointerGestureState| {
        application_pointer_owned(seat, None, Some(h), Some(g))
    };
    assert!(!owned(&handoff, &gesture));
    handoff
        .begin(
            target,
            1,
            sophia_protocol::RoutedInputRequest {
                serial: 1,
                seat,
                device: DeviceId::from_raw(1),
                time_msec: 1,
                kind,
                target_surface: target,
                global_position: AT,
                local_position: AT,
            },
        )
        .unwrap();
    assert!(owned(&handoff, &gesture));
    handoff.clear();
    assert!(!owned(&handoff, &gesture));
    let started = observe_floating_pointer_gesture(
        &mut gesture,
        kind,
        Some(sophia_protocol::WmPointerPosition { x: 25, y: 10 }),
        Some(target),
        Some(sophia_protocol::SurfacePresentationRole::PolicyManaged),
        Some(Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 70,
        }),
        true,
    );
    assert!(started.consumed);
    assert!(owned(&handoff, &gesture));
    gesture.cancel();
    assert!(!owned(&handoff, &gesture));
}

#[test]
fn a_cursor_only_motion_after_unplug_restores_the_pointer_for_refresh() {
    let (heads, rects) = stacked_outputs();
    let mut scene = presented_bar(heads[0], rects[0]);
    scene.content[0].targets[0].pointer.hover = true;
    let mut captures = ContentCaptureState::default();
    let seat = SeatId::from_raw(1);
    let mut pointer = SessionPointerPlacement::default();
    pointer.set_output_bounds(rects.to_vec());
    let mut packet = event(1, InputEventKind::PointerMotion, AT.x);
    let mut place = |state: &mut ContentCaptureState, packet: &mut InputEventPacket| {
        let (route, placement) =
            place_pointer_event_for_routing(packet, None, &[], &mut pointer, true, Some(state));
        assert!(!route);
        assert_eq!(placement.unwrap().position, AT);
    };
    place(&mut captures, &mut packet);
    captures.remove_device(packet.device);
    let refresh = |state: &mut ContentCaptureState| {
        state
            .refresh_content_pointer(seat, Some(AT), &scene.content, None)
            .hover
            .over
    };
    assert!(refresh(&mut captures).is_none());
    packet.device = DeviceId::from_raw(2);
    place(&mut captures, &mut packet);
    assert!(refresh(&mut captures).is_some());
}

#[test]
fn a_release_during_focus_handoff_finishes_the_drag_but_never_activates_it() {
    let (heads, rects) = stacked_outputs();
    let mut scene = presented_bar(heads[0], rects[0]);
    let policy = &mut scene.content[0].targets[0].pointer;
    policy.press = true;
    policy.drag_x = true;
    policy.drag_axis_steps = 256;
    let mut captures = ContentCaptureState::default();
    let seat = SeatId::from_raw(1);
    let mut pointer = SessionPointerPlacement::default();
    pointer.set_output_bounds(rects.to_vec());
    let mut turn = |captures: &mut ContentCaptureState, pressed, mode| {
        let input = event(
            if pressed { 1 } else { 2 },
            InputEventKind::PointerButton {
                button: 272,
                pressed,
            },
            AT.x,
        );
        let (report, delivered, releases) = route_presented_outputs(
            vec![input],
            &mut ApplicationRouteLeaseState::default(),
            &mut pointer,
            &PersistentLiveLayout::default(),
            (&heads, std::slice::from_ref(&scene)),
            mode,
            Some(captures),
        );
        assert!(delivered.is_empty());
        assert_eq!(releases, 0);
        assert!(report.content_activations.is_empty());
        report
    };
    assert_eq!(
        turn(&mut captures, true, PhysicalInputRoutingMode::Full).chrome_captures_started,
        1
    );
    assert!(captures.captured_content_target(seat).is_some());
    let release = turn(
        &mut captures,
        false,
        PhysicalInputRoutingMode::ControlPlaneOnly,
    );
    assert!(captures.captured_content_target(seat).is_none());
    assert_eq!(release.chrome_events_consumed, 1);
}

#[test]
fn a_presented_launcher_without_focus_still_covers_the_bar() {
    use crate::live_session::component_service::pointer::launcher_presented;
    let (heads, rects) = stacked_outputs();
    let mut scene = presented_bar(heads[0], rects[0]);
    scene.content[0].targets[0].pointer.hover = true;
    let mut menu = presented_bar(heads[1], rects[1]);
    menu.content[0].grant.connection_epoch += 1;
    let grant = Some(menu.content[0].grant);
    let mut launcher = LauncherCapture::default();
    launcher.wait_for_native_focus(true);
    let seat = SeatId::from_raw(1);
    let device = DeviceId::from_raw(1);
    let mut captures = ContentCaptureState::default();
    let mut projections = vec![scene];
    let turn = |captures: &mut ContentCaptureState,
                scenes: &[sophia_backend_live::LivePresentedInputProjection]| {
        PointerTurn {
            launcher: &launcher,
            application: false,
            modal: launcher_presented(grant, scenes),
        }
        .resolve(captures, seat, Some(AT), scenes.first(), None)
        .unwrap()
    };
    assert!(!launcher.active());
    assert!(turn(&mut captures, &projections).0.hover.over.is_some());
    projections.push(menu);
    let (end, reason) = turn(&mut captures, &projections);
    assert_eq!(reason, 3);
    assert!(end.hover.clear.is_some());
    assert!(turn(&mut captures, &projections).0.hover.over.is_none());
    captures.consume_covered_pointer(
        seat,
        device,
        InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
    );
    projections.pop();
    turn(&mut captures, &projections);
    let up = resolve_content_pointer_input(
        &mut captures,
        seat,
        device,
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
        Some(AT),
        &projections[0].content,
        None,
        false,
    );
    assert_eq!(up.disposition, Disposition::Consumed);
    assert!(up.event.is_none());
}
