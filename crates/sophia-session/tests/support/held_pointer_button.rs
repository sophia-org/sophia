// A held pointer button released on its device's behalf (t390). Included by
// application_lease_routing.rs, whose fixtures it uses.

/// Routes `events` for a seat whose lease `state` holds, on a scene with the
/// leased surface at the origin, and returns what reached the authority.
fn route_with_lease(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
) -> Vec<AuthorityRoutedInput> {
    route_with_lease_bounded(events, state, pointer, next_delivery, 8)
}

/// As `route_with_lease`, with an authority queue that holds `capacity`.
fn route_with_lease_bounded(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
    capacity: usize,
) -> Vec<AuthorityRoutedInput> {
    let (sender, receiver) = sync_channel(capacity);
    route_with_lease_on(events, state, pointer, next_delivery, &sender, None, true);
    receiver.try_iter().collect()
}

/// As `route_with_lease`, on the caller's authority queue, with the report.
fn route_with_lease_on(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
    sender: &SyncSender<AuthorityRoutedInput>,
    handoff: Option<&mut PointerFocusHandoffState>,
    focused: bool,
) -> PhysicalInputRouteReport {
    let mut layout = PersistentLiveLayout::default();
    let target = SurfaceId::new(201, 1);
    let layer = add_surface(&mut layout, target, admission(1, 4), 0);
    layout.presentation_roles.insert(
        target,
        sophia_protocol::SurfacePresentationRole::PolicyManaged,
    );
    let scene = projection(vec![layer]);
    let (releases, _releases) = sync_channel(8);
    let focus = focused.then_some(target);
    route_on_scene(
        events,
        state,
        pointer,
        next_delivery,
        sender,
        &releases,
        handoff,
        focus,
        PhysicalInputRoutingMode::Full,
        (&layout, &scene),
    )
}

/// As `route_with_lease_on`, on the caller's windows.
#[allow(clippy::too_many_arguments)]
fn route_on_scene(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
    sender: &SyncSender<AuthorityRoutedInput>,
    releases: &SyncSender<sophia_protocol::AuthorityRouteLeaseRelease>,
    handoff: Option<&mut PointerFocusHandoffState>,
    focus: Option<SurfaceId>,
    mode: PhysicalInputRoutingMode,
    windows: (
        &PersistentLiveLayout,
        &sophia_backend_live::LivePresentedInputProjection,
    ),
) -> PhysicalInputRouteReport {
    let engine = InputFocusState::new();
    route_with_engine_focus(
        events,
        &engine,
        state,
        pointer,
        next_delivery,
        sender,
        releases,
        handoff,
        focus,
        mode,
        windows,
    )
}

/// As `route_on_scene`, with Engine's focus beside the client's.
#[allow(clippy::too_many_arguments)]
fn route_with_engine_focus(
    events: Vec<InputEventPacket>,
    engine: &InputFocusState,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
    sender: &SyncSender<AuthorityRoutedInput>,
    releases: &SyncSender<sophia_protocol::AuthorityRouteLeaseRelease>,
    handoff: Option<&mut PointerFocusHandoffState>,
    focus: Option<SurfaceId>,
    mode: PhysicalInputRoutingMode,
    (layout, scene): (
        &PersistentLiveLayout,
        &sophia_backend_live::LivePresentedInputProjection,
    ),
) -> PhysicalInputRouteReport {
    let output = sophia_engine::HeadlessOutput {
        id: scene.output,
        size: Size {
            width: 100,
            height: 100,
        },
        scale: 1,
    };
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    route_input_events_with_launcher(
        events,
        engine,
        &[],
        &scene.layers,
        &layout.presentation_roles,
        &layout.client_routes,
        sender,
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
        next_delivery,
        10,
        None,
        None,
        handoff,
        focus,
        None,
        Some(state),
        None,
        None,
        Some(&mut sophia_engine::ContentCaptureState::default()),
        Some(releases),
        Some(scene.output),
        scene.epoch,
        Some(std::slice::from_ref(scene)),
        Some(&[output]),
        None,
        None,
        None,
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut None,
        std::time::Duration::ZERO,
        None,
    )
    .unwrap()
}

/// No frontend answers for a native window's lease, so Session settles it with
/// the event: a drag stays with the window that it began in, over another of the
/// same application too, and over a stranger's it ends and nobody is asked.
#[test]
fn a_drag_in_a_native_window_needs_no_frontend_and_ends_at_a_strangers() {
    check_native_drag(false);
}

#[test]
fn a_split_pointer_drag_in_a_native_window_still_ends_at_a_strangers() {
    check_native_drag(true);
}

fn check_native_drag(split: bool) {
    let [window, sibling, stranger] = [201, 202, 203].map(|index| SurfaceId::new(index, 1));
    let own = admission(1 << 62, 4);
    let mut layout = PersistentLiveLayout::default();
    let layers = [
        (window, own, 0),
        (sibling, own, 100),
        (stranger, admission(1, 5), 200),
    ]
    .map(|(surface, admission, x)| {
        let layer = add_surface(&mut layout, surface, admission, x);
        let role = sophia_protocol::SurfacePresentationRole::PolicyManaged;
        layout.presentation_roles.insert(surface, role);
        layer
    });
    let scene = projection(layers.to_vec());
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 300,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let (sender, receiver) = sync_channel(8);
    let (releases, asked) = sync_channel(8);
    let mut next = 1;
    // `x` counts from the middle, which is over the sibling.
    let mut route = |serial, kind, x, state: &mut ApplicationRouteLeaseState| {
        let moved = InputEventPacket {
            device: sophia_protocol::DeviceId::from_raw(
                sophia_backend_live::NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW
                    + u64::from(split && kind == InputEventKind::PointerMotion),
            ),
            global_position: Some(Point { x, y: 0.0 }),
            ..event(serial, kind, 0.0)
        };
        let report = route_on_scene(
            vec![moved],
            state,
            &mut pointer,
            &mut next,
            &sender,
            &releases,
            None,
            Some(window),
            PhysicalInputRoutingMode::Full,
            (&layout, &scene),
        );
        let sent = receiver.try_iter().map(|input| {
            (
                input.request.target_surface,
                input.request.local_position.x,
            )
        });
        (sent.collect::<Vec<_>>(), report.pointer_cursor_target)
    };
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let seat = SeatId::from_raw(1);
    let (motion, ready) = (
        InputEventKind::PointerMotion,
        Some(ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation),
    );

    assert_eq!(route(1, motion, -100.0, &mut state).0, [(window, 50.0)]);
    assert_eq!(route(2, button(true), -100.0, &mut state).0, [(window, 50.0)]);
    assert_eq!(state.routing_readiness(seat), ready);
    assert_eq!(route(3, motion, 0.0, &mut state).0, [(window, 150.0)]);
    let released = route(4, button(false), 0.0, &mut state).0;
    assert_eq!(released, [(window, 150.0)]);
    assert!(state.lease(seat).is_none(), "the drag is over");
    assert_eq!(route(5, motion, 0.0, &mut state).0, [(sibling, 50.0)]);

    route(6, button(true), 0.0, &mut state);
    let (sent, cursor) = route(7, motion, 100.0, &mut state);
    assert!(sent.is_empty() && state.lease(seat).is_none());
    assert!(matches!(cursor, Some((_, None))), "over none of its windows");
    assert!(asked.try_recv().is_err(), "the X frontend knows no such lease");
}

/// A mouse unplugged with its button down: the client that took the press
/// is sent the release it is owed, once, inside the lease, on the lease's
/// own surface at the pointer's last position (t390). Another device
/// leaving owes nothing, and neither does a device whose button already
/// came up.
#[test]
fn a_departed_pointer_releases_the_button_its_lease_still_holds() {
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let presser = sophia_protocol::DeviceId::from_raw(1);
    let removed = |serial, device| InputEventPacket {
        device,
        global_position: None,
        ..event(serial, InputEventKind::DeviceRemoved, 0.0)
    };
    let held_press = |state: &mut ApplicationRouteLeaseState| {
        let lease = state
            .begin_provisional(ApplicationRouteLeaseCandidate {
                seat: SeatId::from_raw(1),
                origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
                target_surface: target,
                admission: own.client_id,
                scope: ApplicationRouteScope {
                    profile: own.namespace.profile,
                    authority: own.namespace.id,
                },
                authority_session_epoch: 1,
                binding: ApplicationRouteLeaseBinding::Bound {
                    output: OutputId::from_raw(1),
                    revision: 1,
                },
                initiating_device: Some(presser),
                initiating_button: Some(272),
            })
            .unwrap();
        state
            .confirm(lease.identity, target, own.client_id, 1)
            .unwrap()
    };
    let release = InputEventKind::PointerButton {
        button: 272,
        pressed: false,
    };
    let mut pointer = SessionPointerPlacement::default();
    let at = pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut next_delivery = 1;

    let mut state = ApplicationRouteLeaseState::default();
    let lease = held_press(&mut state);
    let other = sophia_protocol::DeviceId::from_raw(2);
    assert!(
        route_with_lease(
            vec![removed(1, other)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "a device that did not press owes no release"
    );
    let sent = route_with_lease(
        vec![removed(2, presser)],
        &mut state,
        &mut pointer,
        &mut next_delivery,
    );
    assert_eq!(sent.len(), 1, "exactly the owed release");
    assert_eq!(sent[0].request.kind, release);
    assert_eq!(sent[0].request.device, presser);
    assert_eq!(sent[0].request.target_surface, target, "never retargeted");
    assert_eq!(sent[0].request.global_position, at);
    assert_eq!(
        sent[0].route_lease,
        Some(lease.identity),
        "inside the lease"
    );
    assert!(
        route_with_lease(
            vec![removed(3, presser)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "the debt is paid once"
    );

    // The button came up before the device left: its own release, no second.
    let mut state = ApplicationRouteLeaseState::default();
    held_press(&mut state);
    let sent = route_with_lease(
        vec![event(4, release, 50.0), removed(5, presser)],
        &mut state,
        &mut pointer,
        &mut next_delivery,
    );
    assert_eq!(
        sent.iter()
            .filter(|input| input.request.kind == release)
            .count(),
        1,
        "a physical release is not followed by a synthetic one"
    );

    // A physical release after the synthetic one is the same press ending
    // twice: dropped, once.
    let press = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    let buttons = |sent: Vec<AuthorityRoutedInput>| {
        sent.into_iter()
            .map(|input| input.request.kind)
            .filter(|kind| matches!(kind, InputEventKind::PointerButton { .. }))
            .collect::<Vec<_>>()
    };
    let synthetic = |state: &mut ApplicationRouteLeaseState,
                     pointer: &mut SessionPointerPlacement,
                     next: &mut u64| {
        held_press(state);
        assert_eq!(
            route_with_lease(vec![removed(6, presser)], state, pointer, next).len(),
            1
        );
    };
    let mut state = ApplicationRouteLeaseState::default();
    synthetic(&mut state, &mut pointer, &mut next_delivery);
    assert!(
        route_with_lease(
            vec![event(7, release, 50.0)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "the late release is dropped"
    );
    // The client stays told after it: with the lease still the seat's,
    // another cleanup owes nothing.
    assert!(
        route_with_lease(
            vec![removed(8, presser)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "no second synthetic release after the late one"
    );
    // Only that one release was dropped.
    assert_eq!(
        buttons(route_with_lease(
            vec![event(9, release, 50.0)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )),
        vec![release]
    );
    // Another button on the device is its own press: delivered, and the late
    // release of the first is still dropped after it.
    let mut state = ApplicationRouteLeaseState::default();
    synthetic(&mut state, &mut pointer, &mut next_delivery);
    let right = InputEventKind::PointerButton {
        button: 273,
        pressed: true,
    };
    let other_button = vec![event(8, right, 50.0), event(9, release, 50.0)];
    assert_eq!(
        buttons(route_with_lease(other_button, &mut state, &mut pointer, &mut next_delivery)),
        vec![right]
    );
    // A fresh press ends the wait: neither it nor its release is dropped.
    let mut state = ApplicationRouteLeaseState::default();
    synthetic(&mut state, &mut pointer, &mut next_delivery);
    let fresh = vec![event(9, press, 50.0), event(10, release, 50.0)];
    assert_eq!(
        buttons(route_with_lease(
            fresh,
            &mut state,
            &mut pointer,
            &mut next_delivery
        )),
        vec![press, release]
    );
    // So does a device arriving under the departed one's ID.
    let mut state = ApplicationRouteLeaseState::default();
    synthetic(&mut state, &mut pointer, &mut next_delivery);
    let arrived = InputEventPacket {
        global_position: None,
        ..event(
            11,
            InputEventKind::DeviceAdded {
                keyboard: false,
                pointer: true,
                touch: false,
                origin: sophia_protocol::DeviceOrigin::Hardware,
            },
            0.0,
        )
    };
    let reused = vec![arrived, event(12, release, 50.0)];
    assert_eq!(
        buttons(route_with_lease(
            reused,
            &mut state,
            &mut pointer,
            &mut next_delivery
        )),
        vec![release]
    );

    // Motion still buffered when the device leaves precedes the release.
    let mut state = ApplicationRouteLeaseState::default();
    held_press(&mut state);
    let moved = vec![
        event(13, InputEventKind::PointerMotion, 60.0),
        removed(14, presser),
    ];
    let (sender, receiver) = sync_channel(8);
    let report = route_with_lease_on(
        moved,
        &mut state,
        &mut pointer,
        &mut next_delivery,
        &sender,
        None,
        true,
    );
    let kinds: Vec<_> = receiver
        .try_iter()
        .map(|input| input.request.kind)
        .collect();
    assert_eq!(kinds, vec![InputEventKind::PointerMotion, release]);
    // The synthetic release is a device release, not a routed physical button.
    assert_eq!(
        (
            report.pointer_routed,
            report.pointer_buttons_routed,
            report.device_release_deliveries.len()
        ),
        (1, 0, 1)
    );

    // A physical release the full queue refused was never delivered, so it
    // is still owed when the device leaves.
    let mut state = ApplicationRouteLeaseState::default();
    held_press(&mut state);
    let refused = vec![
        event(15, InputEventKind::PointerMotion, 60.0),
        event(16, release, 60.0),
    ];
    let sent = route_with_lease_bounded(refused, &mut state, &mut pointer, &mut next_delivery, 1);
    assert_eq!(
        buttons(sent),
        vec![],
        "the queue of one took the motion only"
    );
    assert_eq!(
        buttons(route_with_lease(
            vec![removed(17, presser)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )),
        vec![release]
    );
}

/// A press on the second head is released on that head's scene, not on the
/// one the session happens to be routing with (t390).
#[test]
fn a_held_button_is_released_on_its_leases_own_output() {
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let mut layout = PersistentLiveLayout::default();
    let first = projection(vec![add_surface(
        &mut layout,
        SurfaceId::new(202, 1),
        own,
        0,
    )]);
    let mut second = projection(vec![add_surface(&mut layout, target, own, 100)]);
    second.output = OutputId::from_raw(2);
    let mut state = ApplicationRouteLeaseState::default();
    state
        .begin_provisional(ApplicationRouteLeaseCandidate {
            seat: SeatId::from_raw(1),
            origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
            target_surface: target,
            admission: own.client_id,
            scope: ApplicationRouteScope {
                profile: own.namespace.profile,
                authority: own.namespace.id,
            },
            authority_session_epoch: 1,
            binding: ApplicationRouteLeaseBinding::Bound {
                output: second.output,
                revision: 1,
            },
            initiating_device: Some(sophia_protocol::DeviceId::from_raw(1)),
            initiating_button: Some(272),
        })
        .unwrap();
    let (sender, receiver) = sync_channel(8);
    let projections = [first.clone(), second];
    assert!(
        release_held_pointer_button(
            None,
            SeatId::from_raw(1),
            Some(&mut state),
            Some(Point { x: 150.0, y: 10.0 }),
            &first.layers,
            Some(&projections),
            &sender,
            &mut RoutedInputIngressSaturation::default(),
            &mut 60,
            5,
            &mut Vec::new(),
        )
        .unwrap()
    );
    let sent: Vec<AuthorityRoutedInput> = receiver.try_iter().collect();
    assert_eq!(sent[0].request.target_surface, target);
    assert_eq!(sent[0].request.local_position, Point { x: 50.0, y: 10.0 });
}

/// Before a requested switch to another VT the held button is released for
/// whichever device holds it, once, and an ordinary drag still completes:
/// its own release carries the lease and nothing is dropped after it (t390).
#[test]
fn a_requested_switch_releases_the_held_button_and_leaves_an_ordinary_release_alone() {
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let mut layout = PersistentLiveLayout::default();
    let layer = add_surface(&mut layout, target, own, 0);
    let candidate = ApplicationRouteLeaseCandidate {
        seat: SeatId::from_raw(1),
        origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
        target_surface: target,
        admission: own.client_id,
        scope: ApplicationRouteScope {
            profile: own.namespace.profile,
            authority: own.namespace.id,
        },
        authority_session_epoch: 1,
        binding: ApplicationRouteLeaseBinding::Bound {
            output: OutputId::from_raw(1),
            revision: 1,
        },
        initiating_device: Some(sophia_protocol::DeviceId::from_raw(1)),
        initiating_button: Some(272),
    };
    let release = InputEventKind::PointerButton {
        button: 272,
        pressed: false,
    };
    let at = Some(Point { x: 50.0, y: 10.0 });
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state.begin_provisional(candidate).unwrap();
    let (sender, receiver) = sync_channel(8);
    let mut next = 40;
    let mut deliveries = Vec::new();
    let mut switch = |state: &mut ApplicationRouteLeaseState, deliveries: &mut Vec<_>| {
        release_held_pointer_button(
            None,
            SeatId::from_raw(1),
            Some(state),
            at,
            std::slice::from_ref(&layer),
            None,
            &sender,
            &mut RoutedInputIngressSaturation::default(),
            &mut next,
            5,
            deliveries,
        )
        .unwrap()
    };
    assert!(switch(&mut state, &mut deliveries));
    assert!(!switch(&mut state, &mut deliveries), "once per press");
    let sent: Vec<AuthorityRoutedInput> = receiver.try_iter().collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].request.kind, sent[0].request.target_surface),
        (release, target)
    );
    assert_eq!(sent[0].route_lease, Some(lease.identity));
    assert_eq!(sent[0].delivery, deliveries.first().copied());

    // An ordinary drag: the physical release is the lease's boundary, the
    // lease is untouched by it, and a second physical release is not dropped.
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state.begin_provisional(candidate).unwrap();
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let sent = route_with_lease(
        vec![event(1, release, 50.0), event(2, release, 50.0)],
        &mut state,
        &mut pointer,
        &mut 50,
    );
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].route_lease, Some(lease.identity));
    let after = state.lease(SeatId::from_raw(1)).unwrap();
    assert_eq!(
        (
            after.identity,
            after.phase,
            after.initiating_device,
            after.initiating_button
        ),
        (
            lease.identity,
            lease.phase,
            lease.initiating_device,
            lease.initiating_button
        )
    );
}

/// The requested switch on the real ingress: buffered motion is delivered
/// before the synthetic release, the release alone stands behind the release
/// barrier, and both are tracked so the drain before the switch waits for
/// their receipts (t390).
#[test]
fn a_requested_switch_delivers_buffered_motion_then_the_release_behind_the_barrier() {
    use crate::session_control::SESSION_CONTROL_CAPACITY;
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let seat = SeatId::from_raw(1);
    let mut layout = PersistentLiveLayout::default();
    let layer = add_surface(&mut layout, target, own, 0);
    let layers = std::slice::from_ref(&layer);
    let mut state = ApplicationRouteLeaseState::default();
    state
        .begin_provisional(ApplicationRouteLeaseCandidate {
            seat,
            origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
            target_surface: target,
            admission: own.client_id,
            scope: ApplicationRouteScope {
                profile: own.namespace.profile,
                authority: own.namespace.id,
            },
            authority_session_epoch: 1,
            binding: ApplicationRouteLeaseBinding::Bound {
                output: OutputId::from_raw(1),
                revision: 1,
            },
            initiating_device: Some(sophia_protocol::DeviceId::from_raw(1)),
            initiating_button: Some(272),
        })
        .unwrap();
    let (ack_sender, _acks) = sync_channel(SESSION_CONTROL_CAPACITY);
    let (delivery_sender, _receipts) = std::sync::mpsc::channel();
    let broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
        std::num::NonZeroUsize::new(4).unwrap(),
        ack_sender,
        delivery_sender,
    );
    let input = FrontendInput::new(broker.routed_input_sender());
    let motion = event(1, InputEventKind::PointerMotion, 60.0);
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let route = sophia_engine::route_scene_surface_for_input(&motion, layers, target);
    assert!(matches!(
        coalescer.push(motion, route),
        sophia_engine::RoutedInputQueueAction::BufferedMotion
    ));
    let mut held_since = Some(std::time::Instant::now());
    let mut delivery = InputDeliveryState {
        next: 70,
        ..Default::default()
    };
    let mut barrier = BTreeSet::new();
    let mut switch = |state: &mut ApplicationRouteLeaseState,
                      delivery: &mut InputDeliveryState,
                      barrier: &mut BTreeSet<AuthorityInputDeliveryId>| {
        release_held_pointer_button_before_switch(
            seat,
            state,
            Some(Point { x: 60.0, y: 10.0 }),
            layers,
            None,
            &mut coalescer,
            &mut held_since,
            &layout.client_routes,
            Some(OutputId::from_raw(1)),
            1,
            &input,
            &mut RoutedInputIngressSaturation::default(),
            delivery,
            barrier,
            5,
        )
        .unwrap();
    };
    switch(&mut state, &mut delivery, &mut barrier);
    let (moved, released) = (
        AuthorityInputDeliveryId::from_raw(70),
        AuthorityInputDeliveryId::from_raw(71),
    );
    assert!(
        input.delivery_ticket(moved).is_some(),
        "the buffered motion was admitted first"
    );
    assert!(input.delivery_ticket(released).is_some());
    let tracked: Vec<_> = delivery
        .pending
        .iter()
        .map(|(id, pending)| (*id, pending.release_barrier))
        .collect();
    assert_eq!(tracked, vec![(moved, false), (released, true)]);
    assert_eq!(barrier, BTreeSet::from([released]));
    assert_eq!((delivery.next, delivery.events_expected), (72, 2));
    switch(&mut state, &mut delivery, &mut barrier);
    assert_eq!(delivery.next, 72, "a second request owes nothing");
}

/// A press the full queue refused never reached its client, so a device that
/// leaves in the same batch owes that client no release, then or once the
/// queue has room again (t390).
#[test]
fn a_refused_press_is_owed_no_release_when_its_device_leaves() {
    let press = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    let batch = vec![
        event(1, InputEventKind::PointerMotion, 50.0),
        event(2, press, 50.0),
        InputEventPacket {
            global_position: None,
            ..event(3, InputEventKind::DeviceRemoved, 0.0)
        },
    ];
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    // A queue of one, left full: it takes the motion and refuses the press.
    // A synthetic release would be offered next and discarded as a boundary.
    let (sender, receiver) = sync_channel(1);
    let report = route_with_lease_on(batch, &mut state, &mut pointer, &mut 1, &sender, None, true);
    assert_eq!(
        (
            report.ingress_saturation.ordered_discarded,
            report.ingress_saturation.boundary_discarded
        ),
        (1, 0)
    );
    assert_eq!(state.lease(SeatId::from_raw(1)), None);
    let kinds: Vec<_> = receiver.try_iter().map(|input| input.request.kind).collect();
    assert_eq!(kinds, vec![InputEventKind::PointerMotion]);
    // With room again, the device leaving still owes nothing.
    let removed = InputEventPacket {
        global_position: None,
        ..event(4, InputEventKind::DeviceRemoved, 0.0)
    };
    route_with_lease_on(vec![removed], &mut state, &mut pointer, &mut 5, &sender, None, true);
    assert_eq!(receiver.try_iter().count(), 0);
}

/// A click held for click-to-focus and replayed when the focus applies: its
/// own release settles the lease its press began, so the device leaving in
/// that same pass owes no second release (t390).
#[test]
fn a_click_replayed_on_focus_is_owed_no_release_when_its_device_leaves() {
    check_held_click(false);
}

#[test]
fn a_click_waiting_for_focus_does_not_follow_the_seat_into_a_new_epoch() {
    check_held_click(true);
}

fn check_held_click(change_epoch: bool) {
    let (press, release) = (
        InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
    );
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut handoff = PointerFocusHandoffState::default();
    let (sender, receiver) = sync_channel(8);
    let mut next = 1;
    route_with_lease_on(
        vec![event(1, press, 50.0), event(2, release, 50.0)],
        &mut state,
        &mut pointer,
        &mut next,
        &sender,
        Some(&mut handoff),
        false,
    );
    assert_eq!(
        receiver.try_iter().count(),
        0,
        "held until the focus applies"
    );
    assert_eq!(handoff.target(), Some(SurfaceId::new(201, 1)));
    if change_epoch {
        let (acks, _acks) = sync_channel(crate::session_control::SESSION_CONTROL_CAPACITY);
        let (deliveries, _receipts) = std::sync::mpsc::channel();
        let broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
            std::num::NonZeroUsize::new(4).unwrap(),
            acks,
            deliveries,
        );
        let (releases, _releases) = sync_channel(1);
        advance_application_input_security_epoch(
            &mut state,
            &mut handoff,
            &FrontendInput::new(broker.routed_input_sender()),
            &AuthorityClientSurfaceRoutes::default(),
            &releases,
        )
        .unwrap();
    }
    let removed = InputEventPacket {
        global_position: None,
        ..event(3, InputEventKind::DeviceRemoved, 0.0)
    };
    route_with_lease_on(
        vec![removed],
        &mut state,
        &mut pointer,
        &mut next,
        &sender,
        Some(&mut handoff),
        true,
    );
    let kinds: Vec<_> = receiver
        .try_iter()
        .map(|input| input.request.kind)
        .collect();
    if change_epoch {
        assert!(
            kinds.is_empty(),
            "old click replayed after epoch change: {kinds:?}"
        );
    } else {
        assert_eq!(kinds, vec![press, release]);
    }
}

/// Between Engine's focus and the client's, pointer events reach no client.
/// Those that follow a press held for that focus wait behind it, in order; if
/// the press is withdrawn instead, its release goes with it.
#[test]
fn what_follows_a_held_press_shares_its_fate() {
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    // An X client's window and a native one.
    for owner in [admission(1, 4), admission(1 << 62, 4)] {
        let target = SurfaceId::new(201, 1);
        let mut layout = PersistentLiveLayout::default();
        let layer = add_surface(&mut layout, target, owner, 0);
        let role = sophia_protocol::SurfacePresentationRole::PolicyManaged;
        layout.presentation_roles.insert(target, role);
        let scene = projection(vec![layer]);
        let mut pointer = SessionPointerPlacement::default();
        pointer.center_on_primary_output(Size {
            width: 100,
            height: 100,
        });
        let mut state = ApplicationRouteLeaseState::default();
        let mut handoff = PointerFocusHandoffState::default();
        let (sender, receiver) = sync_channel(8);
        let (releases, _releases) = sync_channel(8);
        let mut next = 1;
        let mut route = |events, focus, mode, handoff: &mut PointerFocusHandoffState| {
            route_on_scene(
                events,
                &mut state,
                &mut pointer,
                &mut next,
                &sender,
                &releases,
                Some(handoff),
                focus,
                mode,
                (&layout, &scene),
            );
            let sent = receiver.try_iter().map(|input| input.request.serial);
            sent.collect::<Vec<_>>()
        };
        let (full, waiting) = (
            PhysicalInputRoutingMode::Full,
            PhysicalInputRoutingMode::ControlPlaneOnly,
        );
        let nothing = Vec::<u64>::new();

        let press = |serial| vec![event(serial, button(true), 50.0)];
        let release = |serial| event(serial, button(false), 0.0);
        // The focus never comes to the client.
        assert_eq!(route(press(1), None, full, &mut handoff), nothing);
        handoff.clear();
        let late = vec![release(2)];
        assert_eq!(route(late, Some(target), full, &mut handoff), nothing);

        // The next click of the same button gets its focus.
        assert_eq!(route(press(3), None, full, &mut handoff), nothing);
        let motion = event(4, InputEventKind::PointerMotion, 5.0);
        let rest = vec![motion, release(5)];
        assert_eq!(route(rest, None, waiting, &mut handoff), nothing);
        assert_eq!(route(vec![], Some(target), full, &mut handoff), [3, 4, 5]);
    }
}
