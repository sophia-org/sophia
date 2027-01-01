// A ThinkPad may report a top button on the TrackPoint and motion on the pad.
use super::*;
use sophia_protocol::DeviceId;

const BUTTONS: u64 = sophia_backend_live::NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW;
const PAD: u64 = BUTTONS + 1;

fn packet(serial: u64, device: u64, kind: InputEventKind) -> InputEventPacket {
    InputEventPacket {
        device: DeviceId::from_raw(device),
        ..event(serial, kind, 5.0)
    }
}

fn button(pressed: bool) -> InputEventKind {
    InputEventKind::PointerButton {
        button: 272,
        pressed,
    }
}

fn pointer() -> SessionPointerPlacement {
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    pointer
}

#[test]
fn selection_keeps_the_button_owner_and_reports_the_actual_motion_device() {
    for confirmed in [false, true] {
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = pointer();
        let mut next = 1;
        let mut frontend = FrontendAnswers::default();
        let (updates, answers) = sync_channel(8);
        let down = route_with_lease(
            vec![packet(1, BUTTONS, button(true))],
            &mut state,
            &mut pointer,
            &mut next,
        );
        let id = down[0].route_lease.unwrap();
        frontend.answer(&down, &updates);
        if confirmed {
            drain_application_route_lease_updates(&answers, &mut state);
        }
        let moved = route_with_lease(
            vec![packet(2, PAD, InputEventKind::PointerMotion)],
            &mut state,
            &mut pointer,
            &mut next,
        );
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].request.device, DeviceId::from_raw(PAD));
        assert_eq!(
            moved[0].request.target_surface,
            down[0].request.target_surface
        );
        let held = state.lease(id.seat).unwrap();
        assert_eq!(held.identity, id);
        assert_eq!(held.initiating_device, Some(DeviceId::from_raw(BUTTONS)));
        let up = route_with_lease(
            vec![packet(3, BUTTONS, button(false))],
            &mut state,
            &mut pointer,
            &mut next,
        );
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].route_lease, Some(id));
        assert_eq!(up[0].request.device, DeviceId::from_raw(BUTTONS));
        frontend.answer(&up, &updates);
        drain_application_route_lease_updates(&answers, &mut state);
        assert!(state.lease(id.seat).is_none());
    }
}

#[test]
fn another_button_or_synthetic_motion_cannot_take_over_a_drag() {
    for (device, kind) in [
        (PAD, button(true)),
        (PAD, button(false)),
        (SESSION_DEMO_DEVICE_RAW, InputEventKind::PointerMotion),
        (SESSION_XTEST_DEVICE_RAW, InputEventKind::PointerMotion),
    ] {
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = pointer();
        let mut next = 1;
        let sent = route_with_lease(
            vec![packet(1, BUTTONS, button(true)), packet(2, device, kind)],
            &mut state,
            &mut pointer,
            &mut next,
        );
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].request.serial, 1);
        assert_eq!(
            state.routing_readiness(sent[0].request.seat),
            Some(ApplicationRouteLeaseReadiness::Releasing)
        );
    }
}

#[test]
fn held_motion_is_rechecked_and_only_the_button_device_owes_a_release() {
    let mut state = ApplicationRouteLeaseState::default();
    let mut pointer = pointer();
    let mut next = 1;
    let down = route_with_lease(
        vec![packet(1, BUTTONS, button(true))],
        &mut state,
        &mut pointer,
        &mut next,
    );
    let lease = state.lease(down[0].request.seat).unwrap();
    let mut layout = PersistentLiveLayout::default();
    let scene = projection(vec![add_surface(
        &mut layout,
        lease.target_surface,
        admission(1, 4),
        0,
    )]);
    assert!(
        application_cursor_tests::under_from(&scene, &layout, &state, 5.0, PAD, scene.output,)
            .is_some()
    );
    let mut foreign = packet(2, PAD, InputEventKind::PointerMotion);
    foreign.seat = SeatId::from_raw(2);
    assert_eq!(lease_boundary_device(lease, &foreign), None);
    let mut held = PendingLeaseInput::default();
    held.defer(
        lease,
        scene.output,
        10,
        packet(2, PAD, InputEventKind::PointerMotion),
    )
    .unwrap();
    let (sender, receiver) = sync_channel(8);
    let (releases, _asked) = sync_channel(8);
    flush_held_lease_input(
        &mut held,
        &mut state,
        &layout.client_routes,
        &[scene],
        &sender,
        &releases,
        &mut next,
        11,
        &mut PhysicalInputRouteReport::default(),
    )
    .unwrap();
    let moved: AuthorityRoutedInput = receiver.try_recv().unwrap();
    assert_eq!(moved.request.device, DeviceId::from_raw(PAD));
    let removed = |serial, device| InputEventPacket {
        global_position: None,
        ..packet(serial, device, InputEventKind::DeviceRemoved)
    };
    let sent = route_with_lease(
        vec![removed(3, PAD), removed(4, BUTTONS), removed(5, BUTTONS)],
        &mut state,
        &mut pointer,
        &mut next,
    );
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].request.kind, button(false));
    assert_eq!(sent[0].request.device, DeviceId::from_raw(BUTTONS));
    assert_eq!(sent[0].route_lease, Some(lease.identity));
}
