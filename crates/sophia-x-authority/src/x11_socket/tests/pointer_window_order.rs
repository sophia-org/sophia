// A press right behind the motion that brought the pointer into its window
// (t485). No writer runs here, so none has handled that motion yet. The window
// that the pointer was in before is on record, as it is once its client's
// writer has caught up: a press must not be given to that one.

mod pointer_window_order {
    use super::*;
    use std::num::NonZeroUsize;

    const HERE: NamespaceId = NamespaceId::from_raw(1);
    const THERE: NamespaceId = NamespaceId::from_raw(2);
    const ROOT: XResourceId = XResourceId::new(X_SETUP_DEFAULT_ROOT as u64, 1);
    const MOTION: InputEventKind = InputEventKind::PointerMotion;
    const PRESS: InputEventKind = InputEventKind::PointerButton { button: 0x110, pressed: true };
    const RELEASE: InputEventKind = InputEventKind::PointerButton { button: 0x110, pressed: false };

    /// The client's toplevel, and the child in it that selected the buttons.
    fn windows(client: u64) -> [XResourceId; 2] {
        [1, 2].map(|window| XResourceId::new(0x20_0000 * client + window, 1))
    }

    /// Clients 1 and 2 in one namespace and 3 in another, one surface each.
    struct Desk {
        broker: XServerFrontendRouteBroker,
        clients: Vec<(XServerFrontendClientRouteRegistration, XServerFrontendClientRouteChannels)>,
        serial: u64,
    }

    impl Desk {
        fn new() -> Self {
            let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(16).unwrap());
            let registry = &broker.registry;
            let clients = [(1, HERE), (2, HERE), (3, THERE)].map(|(number, namespace)| {
                let client = AuthorityClientId::from_raw(number);
                let (registration, channels) = registry
                    .register_client_in_namespace(client, None, Some(namespace))
                    .unwrap();
                let [toplevel, child] = windows(number);
                let mut table = XCoreEventSelectionState::default();
                for (window, parent, at, size) in [(toplevel, ROOT, 0, 100), (child, toplevel, 10, 50)] {
                    table.register(window, parent, Rect { x: at, y: at, width: size, height: size });
                    table.observe_mapped(window);
                    registry.register_window_parent(client, window, parent).unwrap();
                }
                // ButtonPress and ButtonRelease.
                table.update(child, Some(12), None);
                registry.select_core_events(namespace, client, child, 12).unwrap();
                let focus = Arc::new(AtomicU64::new(ROOT.local.raw()));
                registry
                    .attach_connection_state(&registration, namespace, Arc::new(Mutex::new(table)), focus)
                    .unwrap();
                registry.register_surface(client, namespace, SurfaceId::new(number as u32, 1), toplevel).unwrap();
                (registration, channels)
            });
            Self { broker, clients: clients.into(), serial: 0 }
        }

        /// Session names the surface of `client` for an event at `at` in it.
        fn event(&mut self, client: u32, at: f64, kind: InputEventKind) {
            self.serial += 1;
            self.broker
                .routed_input_sender()
                .send(AuthorityRoutedInput {
                    request: RoutedInputRequest {
                        serial: self.serial,
                        seat: SeatId::from_raw(1),
                        device: DeviceId::from_raw(2),
                        time_msec: self.serial,
                        target_surface: SurfaceId::new(client, 1),
                        global_position: Point { x: at, y: at },
                        local_position: Point { x: at, y: at },
                        kind,
                    },
                    route_lease: None,
                    delivery: None,
                    mode: AuthorityRoutedInputMode::Deliver,
                    origin: AuthorityRoutedInputOrigin::Physical,
                    seat_layout: None,
                })
                .unwrap();
            self.broker.route_pending().unwrap();
        }

        /// The buttons that each client was told of since the last call:
        /// pressed or not, and the window named for it.
        fn heard(&mut self) -> [Vec<(bool, Option<XResourceId>)>; 3] {
            [0, 1, 2].map(|client| {
                std::iter::from_fn(|| self.clients[client].1.input.try_recv().ok())
                    .filter_map(|told| match told.event {
                        XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                            kind: XAuthorityPointerEventKind::Button { pressed, .. },
                            ..
                        }) => Some((pressed, told.target_window)),
                        _ => None,
                    })
                    .collect()
            })
        }

        /// The pointer rests in the child of `client`, and all know it.
        fn rest_in(&mut self, client: u32) {
            self.event(client, 20.0, MOTION);
            let child = windows(u64::from(client))[1];
            self.broker.registry.input_authority.lock().unwrap().observe_pointer_window(HERE, child);
        }

        fn pointer_window(&self, namespace: NamespaceId) -> Option<XResourceId> {
            self.broker.registry.input_authority.lock().unwrap().pointer_window(namespace)
        }

        fn grab(owner: u64, window: XResourceId) -> crate::XPassiveInputGrab {
            crate::XPassiveInputGrab {
                owner,
                window,
                detail: 0,
                modifiers: 0x8000,
                owner_events: false,
                pointer_mode: 1,
                keyboard_mode: 1,
                event_mask: 12,
                xi_event_mask: [0; 8],
                xi_event_mask_words: 0,
            }
        }
    }

    #[test]
    fn a_click_right_after_the_motion_goes_whole_to_the_window_under_the_pointer() {
        let mut desk = Desk::new();
        desk.rest_in(1);
        desk.event(2, 20.0, MOTION);
        desk.event(2, 20.0, PRESS);
        desk.event(2, 20.0, RELEASE);
        let [first, second, stranger] = desk.heard();
        assert_eq!((first, stranger), (vec![], vec![]));
        assert_eq!(second.iter().map(|(pressed, _)| *pressed).collect::<Vec<_>>(), [true, false]);
        // And back, without a motion of its own.
        desk.event(1, 20.0, PRESS);
        desk.event(1, 20.0, RELEASE);
        let [first, second, _] = desk.heard();
        assert_eq!((first.len(), second), (2, vec![]));
    }

    /// The stale window is one of the same namespace at most, and it is not
    /// taken there either when the pointer comes back from another.
    #[test]
    fn a_click_never_goes_to_another_namespace_nor_to_the_window_left_there() {
        let mut desk = Desk::new();
        desk.rest_in(1);
        for (client, told) in [(3, [0, 0, 2]), (2, [0, 2, 0])] {
            desk.event(client, 20.0, MOTION);
            desk.event(client, 20.0, PRESS);
            desk.event(client, 20.0, RELEASE);
            assert_eq!(desk.heard().map(|heard| heard.len()), told);
        }
    }

    #[test]
    fn a_passive_button_grab_is_searched_from_the_window_under_the_pointer() {
        for grabbed in [1, 2] {
            let mut desk = Desk::new();
            let toplevel = windows(grabbed)[0];
            // Another client of the namespace holds the grab.
            let owner = 3 - grabbed;
            let grab = Desk::grab(owner, toplevel);
            desk.broker.registry.input_authority.lock().unwrap().grab_button(HERE, grab).unwrap();
            desk.rest_in(1);
            desk.event(2, 20.0, MOTION);
            desk.event(2, 20.0, PRESS);
            let active = desk.broker.registry.input_authority.lock().unwrap().pointer_grab(HERE).unwrap();
            // The grab on the window that the pointer left does not start.
            let expected = if grabbed == 2 { (owner, toplevel) } else { (2, windows(2)[1]) };
            assert_eq!((active.owner, active.window), expected);
        }
    }

    #[test]
    fn a_passive_key_grab_is_searched_from_the_window_under_the_pointer() {
        let mut desk = Desk::new();
        desk.rest_in(1);
        desk.event(2, 20.0, MOTION);
        let registry = &desk.broker.registry;
        let path = registry
            .input_authority
            .lock()
            .unwrap()
            .key_grab_path(HERE, ROOT, |window| registry.window_ancestors(window))
            .unwrap();
        let [toplevel, child] = windows(2);
        assert_eq!(path, [ROOT, toplevel, child]);
    }

    #[test]
    fn the_pointer_window_is_the_innermost_one_and_the_root_outside_the_surface() {
        let mut desk = Desk::new();
        let [toplevel, child] = windows(1);
        for (at, window) in [(20.0, child), (80.0, toplevel), (150.0, ROOT), (20.0, child)] {
            desk.event(1, at, MOTION);
            assert_eq!(desk.pointer_window(HERE), Some(window), "at {at}");
        }
        assert_eq!(desk.pointer_window(THERE), None);
    }

    impl Desk {
        /// The moves away that client 1 was told of since the last call: what
        /// the pointer left for, and the point.
        fn departures(&mut self) -> Vec<(XResourceId, i16, i16)> {
            std::iter::from_fn(|| self.clients[0].1.input.try_recv().ok())
                .filter_map(|told| match (told.pointer_left_for, told.event) {
                    (Some(to), XAuthorityInputEvent::Pointer(at)) => Some((to, at.root_x, at.root_y)),
                    _ => None,
                })
                .collect()
        }

        /// The pointer is at 20 in client 1, which selected LeaveWindow.
        fn in_the_first() -> Self {
            let mut desk = Self::new();
            let client = AuthorityClientId::from_raw(1);
            desk.broker.registry.select_core_events(HERE, client, windows(1)[0], 1 << 5).unwrap();
            desk.event(1, 20.0, MOTION);
            assert!(desk.departures().is_empty());
            desk
        }
    }

    /// As of the bare root, once, at the last point the namespace knew: not
    /// where in the other namespace the pointer is (t487).
    #[test]
    fn a_namespace_is_told_once_and_without_a_place_that_the_pointer_left_for_another() {
        let mut desk = Desk::in_the_first();
        desk.event(3, 70.0, MOTION);
        assert_eq!(desk.departures(), [(ROOT, 20, 20)]);
        assert_eq!(desk.pointer_window(HERE), Some(ROOT));
        desk.event(3, 75.0, MOTION);
        assert!(desk.departures().is_empty());
        // And again after it came back.
        desk.event(1, 30.0, MOTION);
        desk.event(3, 70.0, MOTION);
        assert_eq!(desk.departures(), [(ROOT, 30, 30)]);
    }

    #[test]
    fn a_namespace_is_told_once_that_the_pointer_is_over_no_x_window() {
        let mut desk = Desk::in_the_first();
        for told in [vec![(ROOT, 20, 20)], vec![]] {
            assert!(desk.broker.routed_input_sender().pointer_left(SeatId::from_raw(1)));
            desk.broker.route_pending().unwrap();
            assert_eq!(desk.departures(), told);
        }
        assert_eq!(desk.pointer_window(HERE), Some(ROOT));
    }
}
