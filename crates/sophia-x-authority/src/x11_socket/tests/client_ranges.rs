// What no connection can bring about in reasonable time (t428).

mod client_range_tests {
    use super::*;

    const RANGE: crate::XWireClientResourceRange = crate::XWireClientResourceRange { base: 0x40, mask: 0x7 };

    #[test]
    fn the_longest_unused_run_is_found_and_a_full_range_reads_as_none() {
        let longest = |ids: &[u32]| longest_unused_x11_ids(RANGE, &ids.iter().copied().collect());
        assert_eq!(longest(&[]), (0x40, 8));
        assert_eq!(longest(&[0x40]), (0x41, 7));
        assert_eq!(longest(&[0x47]), (0x40, 7));
        assert_eq!(longest(&[0x41, 0x45]), (0x42, 3));
        assert_eq!(longest(&(0x40..0x48).collect::<Vec<_>>()), (0, 1));
    }

    #[test]
    fn a_range_out_of_surface_generations_is_not_given_out_again() {
        let mut ranges = XClientRanges::default();
        let (spent, _) = ranges.take().unwrap();
        let (fresh, _) = ranges.take().unwrap();
        while ranges.take().is_some() {}
        ranges.surface_generations.insert(spent.base, u32::MAX);
        ranges.give_back(spent);
        ranges.give_back(fresh);
        assert_eq!(ranges.take(), Some((fresh, true)));
        assert_eq!(ranges.take(), None);
    }

    /// Connects a client to `state`. Its first setup byte is 1 when it got a
    /// range, given with it, and the thread ends with what serving it said.
    fn connect(state: &X11CoreSocketServerState) -> (UnixStream, u8, u32, std::thread::JoinHandle<Result<(), X11SetupSocketError>>) {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let state = state.clone();
        let served = std::thread::spawn(move || {
            serve_x11_core_socket_client_with_state(&mut server, NamespaceId::from_raw(7), &state)
        });
        client.write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut head = [0; 8];
        client.read_exact(&mut head).unwrap();
        let mut rest = vec![0; usize::from(u16::from_le_bytes([head[6], head[7]])) * 4];
        client.read_exact(&mut rest).unwrap();
        (client, head[0], u32::from_le_bytes(rest[4..8].try_into().unwrap()), served)
    }

    fn answered(client: &mut UnixStream) -> bool {
        let mut record = [0; 32];
        client.write_all(&[43, 0, 1, 0]).is_ok() && client.read_exact(&mut record).is_ok() && record[0] == 1
    }

    /// Every range has a client that is connected now, most of them still in
    /// setup: a socket for each would pass the usual descriptor limit.
    #[test]
    fn with_every_range_held_by_a_connected_client_only_the_newcomer_is_refused() {
        let state = X11CoreSocketServerState::new();
        let _in_setup = (2..X11_MAX_CLIENT_RESOURCE_RANGES)
            .map(|_| state.next_client_setup_success(None).unwrap().expect("an unused range"))
            .collect::<Vec<_>>();
        let (mut bystander, admitted, _, _served) = connect(&state);
        assert_eq!(admitted, 1);
        let (leaver, admitted, last, leaver_served) = connect(&state);
        assert_eq!(admitted, 1, "the last range");

        let (_, admitted, _, refused) = connect(&state);
        assert_eq!(admitted, 0, "a setup failure");
        assert!(refused.join().unwrap().is_ok(), "a refusal is no fault of the service");
        assert!(answered(&mut bystander));

        drop(leaver);
        let _ = leaver_served.join().unwrap();
        let (mut newcomer, admitted, base, _served) = connect(&state);
        assert_eq!((admitted, base), (1, last), "the one range that came free");
        assert!(answered(&mut newcomer) && answered(&mut bystander));
    }

    /// KillClient asks for a live owner and then for a retained range. While a
    /// client leaves, one of them answers at every moment (t379).
    #[test]
    fn a_leaving_client_is_a_live_owner_until_its_range_is_a_retained_one() {
        let state = X11CoreSocketServerState::new();
        let namespace = NamespaceId::from_raw(7);
        let client = AuthorityClientId::from_raw(1);
        let window = XResourceId::new(0x41, 1);
        let lease = XServerFrontendClientLease {
            client,
            resource_id_range: RANGE,
            close_down_mode: crate::XCloseDownMode::RetainPermanent,
        };
        state.register_client(lease, namespace).unwrap();
        // The close-down stands still where it needs the runtime.
        let held = state.runtime.lock().unwrap();
        let leaving = {
            let state = state.clone();
            std::thread::spawn(move || {
                retain_x11_client_range(&state, namespace, &lease, &[], false, |_| Ok(())).unwrap();
            })
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while !state.runtime.is_waited_for() {
            assert!(Instant::now() < deadline, "the close-down never came");
            std::thread::yield_now();
        }
        assert_eq!(state.client_for_resource(namespace, window).unwrap(), Some(client));
        assert_eq!(state.take_retained_range_for_resource(namespace, window).unwrap(), None);
        drop(held);
        leaving.join().unwrap();
        assert_eq!(state.client_for_resource(namespace, window).unwrap(), None);
        let retained = state.take_retained_range_for_resource(namespace, window).unwrap();
        assert_eq!(retained.map(|retained| (retained.client, retained.range)), Some((client, RANGE)));
    }

    #[test]
    fn a_peers_own_record_of_an_old_window_goes_with_the_range() {
        let [old, other] = [0x41, 0x141].map(|id| XResourceId::new(id, 1));
        let mut selections = XCoreEventSelectionState::default();
        for window in [old, other] {
            selections.observe_mapped(window);
        }
        selections.forget_client_range(RANGE);
        assert!(!selections.mapped.contains(&old) && selections.mapped.contains(&other));

        let namespace = NamespaceId::from_raw(7);
        let mut input = crate::XInputAuthorityState::default();
        for window in [old, other] {
            input.select_xi_events(namespace, 3, window, &[(2, vec![1 << 9])]);
        }
        input.forget_client_range(RANGE);
        assert!(!input.xi_event_selected(namespace, 3, old, 2, 9));
        assert!(input.xi_event_selected(namespace, 3, other, 2, 9));
    }
}
