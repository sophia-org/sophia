// The release of a key that a program sent, while there is no room for it.

mod synthetic_held {
    use super::*;
    use std::num::NonZeroUsize;

    const ROOM: usize = 4;
    const A: u32 = 30;
    const FILL: u32 = 48;
    const HERE: NamespaceId = NamespaceId::from_raw(1);

    fn key(origin: AuthorityRoutedInputOrigin, surface: u32, keycode: u32, pressed: bool) -> AuthorityRoutedInput {
        AuthorityRoutedInput {
            request: RoutedInputRequest {
                serial: 1,
                seat: SeatId::from_raw(1),
                device: DeviceId::from_raw(2),
                time_msec: 1,
                target_surface: SurfaceId::new(surface, 1),
                global_position: Point::default(),
                local_position: Point::default(),
                kind: InputEventKind::Key { keycode, pressed },
            },
            route_lease: None,
            delivery: None,
            mode: AuthorityRoutedInputMode::Deliver,
            origin,
            seat_layout: None,
        }
    }

    /// Each way that ends the hold, while a grab holds the keyboard back and
    /// nothing more fits into what waits for it.
    #[test]
    fn the_release_comes_when_there_was_no_room_for_it() {
        type End = fn(&XAuthorityRoutedInputSender);
        const DOWN: AuthorityRoutedInputOrigin = AuthorityRoutedInputOrigin::Synthetic;
        let ways: [(&str, bool, End); 4] = [
            ("the program's own release", false, |input| input.send(key(DOWN, 1, A, false)).unwrap()),
            ("the program goes", false, |input| input.release_synthetic(&key(DOWN, 1, A, true))),
            ("a lock", true, |input| {
                input.set_synthetic_admitted(false);
                assert!(input.advance_control_epoch(2));
            }),
            ("another change of the epoch", true, |input| assert!(input.advance_control_epoch(2))),
        ];
        for (name, ends_grabs, end) in ways {
            let mut broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(ROOM).unwrap());
            let [mine, _other] = [1, 2].map(|number| {
                let client = AuthorityClientId::from_raw(number);
                let window = XResourceId::new(0x20_0000 * number + 1, 1);
                let registry = &broker.registry;
                let client_of = registry.register_client_in_namespace(client, None, Some(HERE)).unwrap();
                registry.register_surface(client, HERE, SurfaceId::new(number as u32, 1), window).unwrap();
                client_of
            });
            let input = broker.routed_input_sender();
            let keys = || {
                std::iter::from_fn(|| mine.1.input.try_recv().ok())
                    .filter_map(|told| match told.event {
                        XAuthorityInputEvent::Key(key) => Some(key.pressed),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            input.send(key(DOWN, 1, A, true)).unwrap();
            broker.route_pending().unwrap();
            assert_eq!(keys(), [true], "{name}");
            let grab = crate::XActiveInputGrab {
                owner: 1,
                window: XResourceId::new(0x20_0001, 1),
                owner_events: true,
                pointer_mode: 1,
                keyboard_mode: 0,
                event_mask: 0,
                xi_event_mask: [0; 8],
                xi_event_mask_words: 0,
                route_lease: None,
            };
            let authority = broker.registry.input_authority.clone();
            authority.lock().unwrap().grab_keyboard(HERE, grab).unwrap();
            // The person types into the other client's window.
            for pressed in [true, false, true, false] {
                input.send(key(AuthorityRoutedInputOrigin::Physical, 2, FILL, pressed)).unwrap();
            }
            broker.route_pending().unwrap();
            assert_eq!(broker.registry.frozen_input.lock().unwrap().len(), ROOM);
            end(&input);
            broker.route_pending().unwrap();
            if !ends_grabs {
                assert!(keys().is_empty(), "{name}: there was no room");
                authority.lock().unwrap().ungrab_keyboard(HERE, 1);
                broker.route_pending().unwrap();
            }
            assert_eq!(keys(), [false], "{name}");
            input.release_synthetic(&key(DOWN, 1, A, true));
            broker.route_pending().unwrap();
            assert!(keys().is_empty(), "{name}: only once");
        }
    }
}
