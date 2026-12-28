// A button pressed again before Session has read the frontend's answers to the
// click before it (t516). Included by application_lease_routing.rs, whose
// fixtures it uses.

/// What the frontend answers: its automatic grab begins with the first held
/// button, takes over the lease of each later press that has one, and ends its
/// own lease with the last button.
#[derive(Default)]
struct FrontendAnswers {
    held: usize,
    grab: Option<sophia_protocol::ApplicationRouteLeaseIdentity>,
}

impl FrontendAnswers {
    fn answer(
        &mut self,
        sent: &[AuthorityRoutedInput],
        updates: &SyncSender<sophia_protocol::AuthorityRouteLeaseUpdate>,
    ) {
        for input in sent {
            let InputEventKind::PointerButton { pressed, .. } = input.request.kind else {
                continue;
            };
            let others = if pressed { self.held } else { self.held - 1 };
            self.held = others + usize::from(pressed);
            let (lease, kind) = if pressed {
                let new = input.route_lease.filter(|_| input.route_lease != self.grab);
                self.grab = new.or(self.grab);
                (
                    new,
                    sophia_protocol::AuthorityRouteLeaseUpdateKind::Confirmed,
                )
            } else {
                (
                    self.grab.take_if(|_| others == 0),
                    sophia_protocol::AuthorityRouteLeaseUpdateKind::Released,
                )
            };
            let Some(identity) = lease else {
                continue;
            };
            updates
                .send(sophia_protocol::AuthorityRouteLeaseUpdate {
                    identity,
                    target_surface: input.request.target_surface,
                    admission: admission(1, 4),
                    kind,
                })
                .unwrap();
        }
    }
}

/// Routes `(button, pressed)` in batches of `batch` events. Session reads the
/// frontend's answers after each batch, never within one. Returns the lease each
/// event was sent under, and the state.
fn press_in_batches(
    buttons: &[(u32, bool)],
    batch: usize,
) -> (
    Vec<Option<sophia_protocol::ApplicationRouteLeaseIdentity>>,
    ApplicationRouteLeaseState,
) {
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut frontend = FrontendAnswers::default();
    let (updates, answers) = sync_channel(8);
    let (mut next, mut serial, mut leases) = (1, 0, Vec::new());
    for events in buttons.chunks(batch) {
        let events = events
            .iter()
            .map(|&(button, pressed)| {
                serial += 1;
                event(
                    serial,
                    InputEventKind::PointerButton { button, pressed },
                    0.0,
                )
            })
            .collect();
        let sent = route_with_lease(events, &mut state, &mut pointer, &mut next);
        leases.extend(sent.iter().map(|input| input.route_lease));
        frontend.answer(&sent, &updates);
        drain_application_route_lease_updates(&answers, &mut state);
    }
    assert_eq!(
        leases.len(),
        buttons.len(),
        "every event reached the frontend"
    );
    (leases, state)
}

/// The button is down again, so its client holds the seat, whether Session read
/// the answers between the clicks or only after them.
fn check_second_press(batch: usize) {
    let click_and_press = [(272, true), (272, false), (272, true)];
    let (leases, state) = press_in_batches(&click_and_press, batch);
    let held = state.lease(SeatId::from_raw(1));
    assert!(held.is_some(), "the button is down and no lease holds it");
    assert_eq!(held.map(|lease| lease.identity), leases[2]);
    assert_eq!(
        state.routing_readiness(SeatId::from_raw(1)),
        Some(ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
    );
}

#[test]
fn a_second_press_keeps_a_lease_when_the_first_click_was_answered() {
    check_second_press(1);
}

#[test]
fn a_second_press_keeps_a_lease_when_the_first_click_is_unanswered() {
    check_second_press(3);
}

/// With another button down all the while, the frontend's grab never ends. It
/// takes over the lease of the second press.
#[test]
fn a_second_press_beside_a_held_button_gets_a_lease_of_its_own() {
    let buttons = [(272, true), (273, true), (272, false), (272, true)];
    for batch in [1, buttons.len()] {
        let (leases, state) = press_in_batches(&buttons, batch);
        assert!(leases[0].is_some());
        assert_eq!(leases[..3], [leases[0], None, leases[0]]);
        assert!(leases[3].is_some() && leases[3] != leases[0]);
        let held = state.lease(SeatId::from_raw(1));
        assert_eq!(held.map(|lease| lease.identity), leases[3]);
        assert_eq!(
            state.routing_readiness(SeatId::from_raw(1)),
            Some(ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
        );
    }
}

/// Another button is the last to come up. The frontend's grab ends with it, so
/// the lease of the first button may not stay behind.
#[test]
fn the_last_release_ends_the_lease_when_it_is_another_buttons() {
    let buttons = [(272, true), (273, true), (272, false), (273, false)];
    for batch in [1, buttons.len()] {
        let (_, state) = press_in_batches(&buttons, batch);
        assert_eq!(
            state.lease(SeatId::from_raw(1)),
            None,
            "no button is down and a lease is left"
        );
    }
}

/// The press after the click is another button's.
#[test]
fn a_press_of_another_button_after_a_click_keeps_a_lease() {
    for batch in [1, 3] {
        let (leases, state) = press_in_batches(&[(272, true), (272, false), (273, true)], batch);
        assert!(leases[2].is_some() && leases[2] != leases[0]);
        let held = state.lease(SeatId::from_raw(1)).unwrap();
        assert_eq!(Some(held.identity), leases[2]);
        assert_eq!(held.initiating_button, Some(273));
    }
}

/// A click and a press that waited for the focus go out in one turn.
#[test]
fn a_press_after_a_click_keeps_a_lease_through_the_focus_wait() {
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut handoff = PointerFocusHandoffState::default();
    let (sender, receiver) = sync_channel(8);
    let mut next = 1;
    let clicks = [true, false, true];
    let events = (1..)
        .zip(clicks)
        .map(|(serial, pressed)| event(serial, button(pressed), 0.0));
    for (events, focused) in [
        (events.collect(), false),
        (vec![event(4, InputEventKind::PointerMotion, 1.0)], true),
    ] {
        route_with_lease_on(
            events,
            &mut state,
            &mut pointer,
            &mut next,
            &sender,
            Some(&mut handoff),
            focused,
        );
    }
    let sent: Vec<_> = receiver
        .try_iter()
        .filter(|input| matches!(input.request.kind, InputEventKind::PointerButton { .. }))
        .collect();
    let kinds: Vec<_> = sent.iter().map(|input| input.request.kind).collect();
    assert_eq!(kinds, clicks.map(button));
    let (updates, answers) = sync_channel(8);
    FrontendAnswers::default().answer(&sent, &updates);
    drain_application_route_lease_updates(&answers, &mut state);
    let held = state.lease(SeatId::from_raw(1)).unwrap();
    assert_eq!(Some(held.identity), sent[2].route_lease);
}

/// The frontend's queue is full at the second press: the first click is the
/// seat's again, and its late notices still end it.
#[test]
fn a_refused_second_press_leaves_the_first_click_as_it_was() {
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut next = 1;
    let button = |serial, pressed| {
        let kind = InputEventKind::PointerButton {
            button: 272,
            pressed,
        };
        event(serial, kind, 0.0)
    };
    let sent = route_with_lease(
        vec![button(1, true), button(2, false)],
        &mut state,
        &mut pointer,
        &mut next,
    );
    let click = state.lease(SeatId::from_raw(1)).unwrap();
    let (full, _receiver) = sync_channel(1);
    full.try_send(sent[1].clone()).unwrap();
    route_with_lease_on(
        vec![button(3, true)],
        &mut state,
        &mut pointer,
        &mut next,
        &full,
        None,
        true,
    );
    assert_eq!(state.finished_click(SeatId::from_raw(1)), Some(click));
    let (updates, answers) = sync_channel(8);
    FrontendAnswers::default().answer(&sent, &updates);
    drain_application_route_lease_updates(&answers, &mut state);
    assert_eq!(state.lease(SeatId::from_raw(1)), None);
}

/// The device leaves during the second press: the release that it owes goes out
/// under the lease of that press (t390).
#[test]
fn a_device_that_leaves_during_the_second_press_releases_that_press() {
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut next = 1;
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let removed = InputEventPacket {
        global_position: None,
        ..event(4, InputEventKind::DeviceRemoved, 0.0)
    };
    let sent = route_with_lease(
        vec![
            event(1, button(true), 0.0),
            event(2, button(false), 0.0),
            event(3, button(true), 0.0),
            removed,
        ],
        &mut state,
        &mut pointer,
        &mut next,
    );
    assert_eq!(sent.len(), 4, "one release for each press");
    assert_eq!(sent[3].request.kind, button(false));
    assert_eq!(sent[3].route_lease, sent[2].route_lease);
    assert_ne!(sent[3].route_lease, sent[0].route_lease);
}

/// A client's grab request names the click that the frontend holds, while
/// Session is at the next press already.
#[test]
fn a_grab_request_may_name_the_click_before_the_current_press() {
    let mut fixture = GrabFixture::new();
    let click = |fixture: &GrabFixture| ApplicationRouteLeaseCandidate {
        seat: SeatId::from_raw(1),
        origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
        target_surface: fixture.surface,
        admission: fixture.admission.client_id,
        scope: ApplicationRouteScope {
            profile: fixture.admission.namespace.profile,
            authority: fixture.admission.namespace.id,
        },
        authority_session_epoch: 1,
        binding: ApplicationRouteLeaseBinding::Bound {
            output: OutputId::from_raw(1),
            revision: 1,
        },
        initiating_device: Some(sophia_protocol::DeviceId::from_raw(1)),
        initiating_button: Some(272),
    };
    let candidate = click(&fixture);
    let first = fixture.state.begin_provisional(candidate).unwrap();
    fixture.state.settle_boundary(first.identity, false);
    let second = fixture.state.follow_finished_click(candidate).unwrap();
    let request = Control::Prepare {
        anchor: Anchor::Surface(fixture.surface),
        replaces: Some(first.identity),
        after_observation: None,
        control_epoch: fixture.state.control_epoch(),
    };

    // Another client may not name it.
    let own = std::mem::replace(&mut fixture.admission, admission(2, 5));
    assert!(matches!(fixture.issue(request), Response::Rejected(_)));
    assert_eq!(fixture.state.lease(first.identity.seat), Some(second));
    fixture.admission = own;

    let Response::Prepared(grab) = fixture.issue(request) else {
        panic!("the client's own click was refused")
    };
    let held = fixture.state.lease(grab.seat).unwrap();
    assert_eq!(held.identity, grab);
    assert_eq!(
        held.origin,
        sophia_engine::ApplicationRouteLeaseOrigin::ExplicitPointer
    );
}

/// The frontend has stopped waiting when Session reads the request: a grab not
/// yet prepared gets no lease, and a prepared one is released.
#[test]
fn a_grab_request_read_too_late_leaves_no_lease() {
    let seat = SeatId::from_raw(1);
    let mut fixture = GrabFixture::new();
    let prepare = fixture.prepare(None);
    assert!(fixture.client.request(fixture.admission, prepare).is_err());
    assert_eq!(fixture.service().cancelled, 1);
    assert!(fixture.state.lease(seat).is_none());

    let Response::Prepared(identity) = fixture.issue(prepare) else {
        panic!("the grab was refused")
    };
    let activate = Control::Activate { identity };
    assert!(fixture.client.request(fixture.admission, activate).is_err());
    assert_eq!(fixture.service().cancelled, 1);
    let release = fixture._releases.try_recv().unwrap();
    assert_eq!(release.identity, identity);
    fixture
        .state
        .acknowledge_release(identity, release.admission.client_id)
        .unwrap();
    assert!(fixture.state.lease(seat).is_none());
}

/// The frontend refuses a press that no client gets, such as that of a button
/// unknown to X (t520). The next press is another client's.
#[test]
fn a_refused_press_leaves_the_seat_to_another_client() {
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut state = ApplicationRouteLeaseState::default();
    let mut layout = PersistentLiveLayout::default();
    let (first, second) = (SurfaceId::new(201, 1), SurfaceId::new(202, 1));
    let scene = projection(vec![
        add_surface(&mut layout, first, admission(1, 4), -50),
        add_surface(&mut layout, second, admission(2, 5), 50),
    ]);
    let (releases, _releases) = sync_channel(8);
    let (updates, answers) = sync_channel(8);
    let (mut next, mut leases) = (1, Vec::new());
    for (serial, button, x, target) in [(1, 277, -25.0, first), (3, 272, 25.0, second)] {
        let (sender, receiver) = sync_channel(8);
        let click =
            |serial, pressed| event(serial, InputEventKind::PointerButton { button, pressed }, x);
        route_on_scene(
            vec![click(serial, true), click(serial + 1, false)],
            &mut state,
            &mut pointer,
            &mut next,
            &sender,
            &releases,
            None,
            Some(target),
            PhysicalInputRoutingMode::Full,
            (&layout, &scene),
        );
        let sent: Vec<_> = receiver.try_iter().collect();
        assert_eq!(sent.len(), 2);
        assert!(
            sent.iter()
                .all(|input| input.request.target_surface == target)
        );
        let identity = sent[0]
            .route_lease
            .expect("the press has no lease of its own");
        leases.push(identity);
        if target == first {
            updates
                .send(sophia_protocol::AuthorityRouteLeaseUpdate {
                    identity,
                    target_surface: target,
                    admission: admission(1, 4),
                    kind: sophia_protocol::AuthorityRouteLeaseUpdateKind::Rejected,
                })
                .unwrap();
            drain_application_route_lease_updates(&answers, &mut state);
            assert_eq!(state.lease(SeatId::from_raw(1)), None);
        }
    }
    assert_ne!(leases[0], leases[1]);
}
