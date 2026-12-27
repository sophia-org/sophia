// Who hears the release of a key that a passive grab took, over real sockets
// on the XTEST fixture (t467). Every expected answer is Xvfb's.

#[cfg(unix)]
mod passive_key_grab_socket {
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::io::Write;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Grab {
        Core,
        Xi2,
    }

    #[derive(Debug, Eq, PartialEq)]
    enum Heard {
        Core(u8),
        Xi2(u16),
    }

    const PRESS: u8 = 2;
    const RELEASE: u8 = 3;
    const KEY: u8 = 38;

    /// Everything queued for the client ahead of a round trip's reply.
    fn heard(client: &mut XtestClient) -> Vec<Heard> {
        let mut request = vec![43, 0];
        push_u16(&mut request, client.order, 1);
        client.stream.write_all(&request).unwrap();
        let mut events = Vec::new();
        loop {
            let record = read_x_reply(&mut client.stream, client.order);
            match record[0] & 0x7f {
                1 => return events,
                35 => events.push(Heard::Xi2(u16::from_le_bytes([record[8], record[9]]))),
                code => events.push(Heard::Core(code)),
            }
        }
    }

    /// Both clients select core keys on the owner's window, one of them has a
    /// passive grab on the key, and the key goes down and up.
    fn key_under_a_passive_grab(kind: Grab, owner_grabs: bool, ended_before_release: bool) {
        let case = format!("{kind:?} owner_grabs={owner_grabs} ended={ended_before_release}");
        let mut fixture = XtestFixture::sharing_a_namespace();
        let mut owner = fixture.connect();
        let mut peer = fixture.connect();
        let window = owner.next;
        owner.next += 2;
        let order = owner.order;
        for request in [
            create_window_request(order, window, 20, 0, 16, 16),
            change_window_event_mask_request(order, window, 3),
            map_window_request(order, window),
        ] {
            owner.stream.write_all(&request).unwrap();
        }
        owner.settle();
        peer.stream.write_all(&change_window_event_mask_request(order, window, 3)).unwrap();
        peer.settle();
        owner.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 25, 5);
        owner.settle();
        let (grabber, other) = if owner_grabs { (&mut owner, &mut peer) } else { (&mut peer, &mut owner) };

        match kind {
            Grab::Core => {
                let mut grab = vec![33, 0];
                push_u16(&mut grab, order, 4);
                push_u32(&mut grab, order, window);
                push_u16(&mut grab, order, 1 << 15); // AnyModifier
                grab.extend_from_slice(&[KEY, 1, 1, 0, 0, 0]);
                grabber.stream.write_all(&grab).unwrap();
            }
            Grab::Xi2 => {
                let grab = passive_grab_request(
                    order,
                    (window, u32::from(KEY), 3, 1),
                    (1, 1, 0),
                    &[(1 << PRESS) | (1 << RELEASE)],
                    &[1 << 31],
                );
                grabber.stream.write_all(&grab).unwrap();
                let reply = read_x_reply(&mut grabber.stream, order);
                assert_eq!((reply[0], &reply[8..10]), (1, &[0, 0][..]), "{case}: no modifier refused");
            }
        }
        assert_eq!(heard(grabber), [], "{case}: the grab was accepted");
        let under_grab = |code: u8| match kind {
            Grab::Core => Heard::Core(code),
            Grab::Xi2 => Heard::Xi2(u16::from(code)),
        };

        grabber.fake_input(PRESS, KEY);
        assert_eq!(heard(grabber), [under_grab(PRESS)], "{case}: the press, to the grab");
        assert_eq!(heard(other), [], "{case}: the press, to the other client");
        if ended_before_release {
            let ungrab = match kind {
                Grab::Core => {
                    let mut request = vec![32, 0];
                    push_u16(&mut request, order, 2);
                    push_u32(&mut request, order, 0);
                    request
                }
                Grab::Xi2 => ungrab_device_request(order, 3),
            };
            grabber.stream.write_all(&ungrab).unwrap();
            assert_eq!(heard(grabber), [], "{case}: ending the grab says nothing");
        }
        grabber.fake_input(RELEASE, KEY);
        if ended_before_release {
            // No grab holds the release any more: it goes where selections say.
            assert_eq!(heard(grabber), [Heard::Core(RELEASE)], "{case}: the release, to the grabbing client");
            assert_eq!(heard(other), [Heard::Core(RELEASE)], "{case}: the release, to the other client");
        } else {
            assert_eq!(heard(grabber), [under_grab(RELEASE)], "{case}: the release, to the grab");
            assert_eq!(heard(other), [], "{case}: the release, to the other client");
        }

        // The grab is over either way, and an ungrabbed key reaches both.
        grabber.fake_input(PRESS, KEY + 1);
        grabber.fake_input(RELEASE, KEY + 1);
        for client in [grabber, other] {
            assert_eq!(heard(client), [Heard::Core(PRESS), Heard::Core(RELEASE)], "{case}: another key");
        }
    }

    #[test]
    fn the_owners_core_grab_keeps_the_release_from_a_peer() {
        key_under_a_passive_grab(Grab::Core, true, false);
    }

    #[test]
    fn a_peers_core_grab_keeps_the_release_from_the_owner() {
        key_under_a_passive_grab(Grab::Core, false, false);
    }

    #[test]
    fn the_owners_xi2_grab_keeps_the_release_from_a_peer() {
        key_under_a_passive_grab(Grab::Xi2, true, false);
    }

    #[test]
    fn a_peers_xi2_grab_keeps_the_release_from_the_owner() {
        key_under_a_passive_grab(Grab::Xi2, false, false);
    }

    #[test]
    fn a_grab_ended_before_the_release_leaves_it_to_the_selections() {
        for kind in [Grab::Core, Grab::Xi2] {
            for owner_grabs in [true, false] {
                key_under_a_passive_grab(kind, owner_grabs, true);
            }
        }
    }
}
