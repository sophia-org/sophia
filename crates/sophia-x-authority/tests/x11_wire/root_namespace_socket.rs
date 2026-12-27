// The root has one XID in every namespace. A client that selects on it hears
// its own namespace and no other (t468). Every case runs twice: with the
// listening client in the same namespace, where it must hear the events, and
// in another Confined one, where it must hear nothing.

#[cfg(unix)]
mod root_namespace_socket {
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::{io::Write, time::Duration};

    const STRUCTURE: u32 = 1 << 19;
    const REDIRECT: u32 = 1 << 20;
    const VIEWABLE: u8 = 2;

    fn send(client: &mut XtestClient, request: &[u8]) {
        client.stream.write_all(request).unwrap();
    }

    /// A request of 32-bit words behind its opcode and data byte.
    fn words(opcode: u8, data: u8, body: &[u32]) -> Vec<u8> {
        let order = XByteOrder::LittleEndian;
        let mut out = vec![opcode, data];
        push_u16(&mut out, order, u16::try_from(1 + body.len()).unwrap());
        for word in body {
            push_u32(&mut out, order, *word);
        }
        out
    }

    /// The event codes queued ahead of a round trip's reply.
    fn heard(client: &mut XtestClient) -> Vec<u8> {
        send(client, &words(43, 0, &[]));
        let mut codes = Vec::new();
        loop {
            match read_x_reply(&mut client.stream, client.order)[0] & 0x7f {
                1 => return codes,
                code => codes.push(code),
            }
        }
    }

    fn create(actor: &mut XtestClient, window: u32) {
        send(actor, &create_window_request(actor.order, window, 20, 0, 16, 16));
    }

    fn map(actor: &mut XtestClient, window: u32) {
        send(actor, &map_window_request(actor.order, window));
    }

    fn create_mapped_under_pointer(actor: &mut XtestClient, window: u32) {
        create(actor, window);
        map(actor, window);
        actor.settle();
        actor.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 25, 5);
    }

    fn move_to(actor: &mut XtestClient, window: u32, x: u32) {
        send(actor, &words(12, 0, &[window, 1, x]));
    }

    fn map_state(client: &mut XtestClient, window: u32) -> u8 {
        send(client, &words(3, 0, &[window]));
        read_x_reply(&mut client.stream, client.order)[26]
    }

    /// `prepare` runs before the second client selects `mask` on the root,
    /// `act` after it. Returns what the second client heard, then the window's
    /// map state as the first client reads it.
    fn root_listener(
        apart: bool,
        mask: u32,
        prepare: fn(&mut XtestClient, u32),
        act: fn(&mut XtestClient, u32),
    ) -> (Vec<u8>, u8) {
        let mut fixture = XtestFixture::second_client_apart(apart);
        let mut actor = fixture.connect();
        let mut listener = fixture.connect();
        let window = actor.next;
        prepare(&mut actor, window);
        actor.settle();
        let select = change_window_event_mask_request(listener.order, X_SETUP_DEFAULT_ROOT, mask);
        send(&mut listener, &select);
        listener.settle();
        act(&mut actor, window);
        actor.settle();
        let codes = heard(&mut listener);
        (codes, map_state(&mut actor, window))
    }

    /// Heard in one namespace as `expected`, and not at all from another.
    fn stays_in_its_namespace(
        expected: &[u8],
        mask: u32,
        prepare: fn(&mut XtestClient, u32),
        act: fn(&mut XtestClient, u32),
    ) {
        assert_eq!(root_listener(false, mask, prepare, act).0, expected, "one namespace");
        assert_eq!(root_listener(true, mask, prepare, act).0, Vec::<u8>::new(), "another namespace");
    }

    #[test]
    fn keys() {
        stays_in_its_namespace(&[2, 3], 3, create_mapped_under_pointer, |actor, _| {
            actor.fake_input(2, 38);
            actor.fake_input(3, 38);
        });
    }

    #[test]
    fn buttons() {
        stays_in_its_namespace(&[4, 5], (1 << 2) | (1 << 3), create_mapped_under_pointer, |actor, _| {
            actor.fake_input(4, 1);
            actor.fake_input(5, 1);
        });
    }

    #[test]
    fn pointer_motion() {
        stays_in_its_namespace(&[6], 1 << 6, create_mapped_under_pointer, |actor, _| {
            actor.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 27, 7);
        });
    }

    #[test]
    fn window_structure() {
        stays_in_its_namespace(&[16, 19, 22, 18, 17, 16], STRUCTURE, |_, _| {}, |actor, window| {
            create(actor, window);
            map(actor, window);
            move_to(actor, window, 30);
            send(actor, &words(10, 0, &[window]));
            send(actor, &words(4, 0, &[window]));
            // The map state read at the end needs a window.
            create(actor, window + 1);
        });
    }

    #[test]
    fn root_property_changes() {
        stays_in_its_namespace(&[28], 1 << 22, create, |actor, _| {
            // WM_NAME as STRING, one byte, padded.
            send(actor, &words(18, 0, &[X_SETUP_DEFAULT_ROOT, 39, 31, 8, 1, u32::from(b'x')]));
        });
    }

    #[test]
    fn messages_sent_to_the_root() {
        stays_in_its_namespace(&[33], STRUCTURE, create, |actor, window| {
            let mut request = words(25, 0, &[X_SETUP_DEFAULT_ROOT, STRUCTURE]);
            request[2..4].copy_from_slice(&11_u16.to_le_bytes());
            request.extend_from_slice(&[33, 32, 0, 0]);
            for word in [window, 39, 1, 2, 3, 4, 5] {
                request.extend_from_slice(&word.to_le_bytes());
            }
            send(actor, &request);
        });
    }

    #[test]
    fn focus_changes_and_the_keymap_that_follows() {
        let prepare = |actor: &mut XtestClient, window| {
            create(actor, window);
            map(actor, window);
            send(actor, &words(42, 1, &[window, 0]));
        };
        // Back to the root: FocusIn, and the keys that are down.
        stays_in_its_namespace(&[9, 11], (1 << 21) | (1 << 14), prepare, |actor, _| {
            send(actor, &words(42, 1, &[X_SETUP_DEFAULT_ROOT, 0]));
        });
    }

    #[test]
    fn windows_of_a_departed_client() {
        for (apart, expected) in [(false, vec![17]), (true, vec![])] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let mut actor = fixture.connect();
            let mut listener = fixture.connect();
            let mut witness = fixture.connect();
            let window = actor.next;
            create(&mut actor, window);
            actor.settle();
            for client in [&mut listener, &mut witness] {
                send(client, &change_window_event_mask_request(client.order, X_SETUP_DEFAULT_ROOT, STRUCTURE));
                client.settle();
            }
            drop(actor);
            // The witness shares the namespace, so its notice says the
            // departure has been told to whoever is told.
            assert_eq!(read_x_record(&mut witness.stream)[0], 17, "apart={apart}");
            witness.settle();
            assert_eq!(heard(&mut listener), expected, "apart={apart}");
        }
    }

    #[test]
    fn a_redirect_does_not_withhold_a_map() {
        let redirected = root_listener(false, REDIRECT, create, map);
        assert_eq!(redirected, (vec![20], 0), "one namespace: the manager decides");
        let own = root_listener(true, REDIRECT, create, map);
        assert_eq!(own, (vec![], VIEWABLE), "another namespace: the window maps");
    }

    #[test]
    fn a_redirect_does_not_withhold_map_subwindows() {
        let act = |actor: &mut XtestClient, _| send(actor, &words(9, 0, &[X_SETUP_DEFAULT_ROOT]));
        assert_eq!(root_listener(false, REDIRECT, create, act), (vec![20], 0), "one namespace");
        assert_eq!(root_listener(true, REDIRECT, create, act), (vec![], VIEWABLE), "another namespace");
    }

    #[test]
    fn a_redirect_does_not_withhold_a_configure() {
        stays_in_its_namespace(&[23], REDIRECT, create, |actor, window| move_to(actor, window, 40));
    }

    #[test]
    fn a_redirect_does_not_withhold_a_circulate() {
        let prepare = |actor: &mut XtestClient, window| {
            for window in [window, window + 1] {
                create(actor, window);
                map(actor, window);
            }
        };
        stays_in_its_namespace(&[27], REDIRECT, prepare, |actor, _| {
            send(actor, &words(13, 0, &[X_SETUP_DEFAULT_ROOT]));
        });
    }

    /// The second client asks to end the first. Returns what it was answered
    /// and whether the first is still served.
    fn kill_by_the_second_client(apart: bool) -> (Vec<u8>, bool) {
        let mut fixture = XtestFixture::second_client_apart(apart);
        let mut target = fixture.connect();
        let mut killer = fixture.connect();
        let window = target.next;
        create(&mut target, window);
        target.settle();
        send(&mut killer, &words(113, 0, &[window]));
        let answer = heard(&mut killer);
        // An ended client reads the end of its stream, a served one a reply.
        let _ = target.stream.write_all(&words(43, 0, &[]));
        let mut record = [0; 32];
        let served = std::io::Read::read_exact(&mut target.stream, &mut record).is_ok();
        (answer, served)
    }

    #[test]
    fn kill_client_ends_no_client_of_another_namespace() {
        assert_eq!(kill_by_the_second_client(false), (vec![], false), "one namespace");
        assert_eq!(kill_by_the_second_client(true), (vec![0], true), "another namespace: BadValue");
    }

    /// The first client leaves its window behind; the second names it, or
    /// all temporary ranges. The third, in the first's namespace, looks.
    fn retained_window_survives(apart: bool, mode: u8, by_window: bool) -> bool {
        let mut fixture = XtestFixture::second_client_apart(apart);
        let mut departing = fixture.connect();
        let mut killer = fixture.connect();
        let mut witness = fixture.connect();
        let window = departing.next;
        create(&mut departing, window);
        send(&mut departing, &words(112, mode, &[]));
        departing.settle();
        drop(departing);
        // Until the departure is worked off, the range has no retained owner.
        // KillClient then finds a live one or none, so ask again.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            send(&mut killer, &words(113, 0, &[if by_window { window } else { 0 }]));
            killer.settle();
            send(&mut witness, &words(3, 0, &[window]));
            let survives = read_x_reply(&mut witness.stream, witness.order)[0] == 1;
            if !survives || std::time::Instant::now() >= deadline {
                return survives;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn kill_client_frees_no_retained_range_of_another_namespace() {
        for (mode, by_window) in [(1, true), (2, false)] {
            assert!(!retained_window_survives(false, mode, by_window), "one namespace, mode {mode}");
            assert!(retained_window_survives(true, mode, by_window), "another namespace, mode {mode}");
        }
    }

    #[test]
    fn present_notices_on_the_root() {
        for (apart, expected) in [(false, vec![35]), (true, vec![])] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let mut actor = fixture.connect();
            let mut listener = fixture.connect();
            let select = |client: &XtestClient| {
                present_select_input_request(client.order, client.next + 0x100, X_SETUP_DEFAULT_ROOT, 2)
            };
            for client in [&mut actor, &mut listener] {
                let request = select(client);
                send(client, &request);
                client.settle();
            }
            // PresentNotifyMSC on the root, due at once: serial 7, all else 0.
            let notify = words(X_PRESENT_MAJOR_OPCODE, X_PRESENT_NOTIFY_MSC_MINOR_OPCODE, &[X_SETUP_DEFAULT_ROOT, 7, 0, 0, 0, 0, 0, 0, 0]);
            send(&mut actor, &notify);
            assert_eq!(heard(&mut actor), [35], "apart={apart}: the requester's own notice");
            // A peer's notice follows the requester's own, through another
            // connection's writer.
            actor.settle();
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(heard(&mut listener), expected, "apart={apart}");
        }
    }
}
