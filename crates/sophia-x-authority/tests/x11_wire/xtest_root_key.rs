// An XTEST key with the focus on the root and the pointer over no window
// (t464). It goes to the root window of the injector's own namespace: to the
// client that holds the keyboard, else to a passive grab on the root, else to
// those that selected it there. Each expectation in one namespace is Xvfb's.

#[cfg(unix)]
mod xtest_root_key {
    use super::key_grab_focus::{focus, request};
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::io::Write;

    pub(super) const ROOT: u32 = X_SETUP_DEFAULT_ROOT;
    const POINTER_ROOT: u32 = 1;
    const NONE: u32 = 0;
    const ASYNC: u8 = 1;
    const SYNC: u8 = 0;

    /// The injector, with a window it never focuses, and a second client in
    /// the same namespace or in another. The pointer is over the bare root.
    pub(super) fn scene(apart: bool) -> (XtestFixture, XtestClient, XtestClient) {
        let mut fixture = XtestFixture::second_client_apart(apart);
        let mut injector = fixture.connect();
        let other = fixture.connect();
        let window = injector.next;
        injector.next += 1;
        request(&mut injector, 1, 0, &[window, ROOT, 0, 50 | (50 << 16), 0, 0, 1 << 11, 3]);
        request(&mut injector, 8, 0, &[window]);
        injector.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 10, 10);
        injector.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 200, 120);
        focus(&mut injector, POINTER_ROOT, 0);
        (fixture, injector, other)
    }

    fn select(client: &mut XtestClient, window: u32, mask: u32) {
        client.stream.write_all(&change_window_event_mask_request(client.order, window, mask)).unwrap();
        client.settle();
    }

    /// XISelectEvents for KeyPress and KeyRelease of the master keyboard.
    fn select_xi(client: &mut XtestClient, window: u32) {
        let body = [window, 1, 3 | (1 << 16), (1 << 2) | (1 << 3)];
        request(client, X_INPUT_MAJOR_OPCODE, 46, &body);
        client.settle();
    }

    /// GrabKeyboard, which must succeed.
    fn hold_keyboard(client: &mut XtestClient, window: u32, owner_events: bool) {
        request(client, 31, u8::from(owner_events), &[window, 0, u32::from_le_bytes([ASYNC, ASYNC, 0, 0])]);
        let reply = read_x_reply(&mut client.stream, client.order);
        assert_eq!((reply[0], reply[1]), (1, 0), "the keyboard is grabbed");
    }

    pub(super) fn grab_key(client: &mut XtestClient, window: u32, keyboard_mode: u8) {
        let mut out = vec![33, 0];
        push_u16(&mut out, client.order, 4);
        push_u32(&mut out, client.order, window);
        push_u16(&mut out, client.order, 1 << 15);
        out.extend_from_slice(&[38, ASYNC, keyboard_mode, 0, 0, 0]);
        client.stream.write_all(&out).unwrap();
        client.settle();
    }

    fn key(client: &mut XtestClient) {
        client.fake_input(2, 38);
        client.fake_input(3, 38);
        client.settle();
    }

    /// The keys ahead of a round trip's reply: the event type, XI2 ones plus
    /// a hundred, and the event window.
    pub(super) fn heard(client: &mut XtestClient) -> Vec<(u8, u32)> {
        request(client, 43, 0, &[]);
        let mut keys = Vec::new();
        loop {
            let record = read_x_reply(&mut client.stream, client.order);
            match record[0] & 0x7f {
                0 => panic!("a request was refused: {record:?}"),
                1 => return keys,
                code @ (2 | 3) => keys.push((code, read_u32(client.order, &record[12..16]))),
                35 => keys.push((100 + record[8], read_u32(client.order, &record[24..28]))),
                _ => {}
            }
        }
    }

    const CORE: [(u8, u32); 2] = [(2, ROOT), (3, ROOT)];
    const XI: [(u8, u32); 2] = [(102, ROOT), (103, ROOT)];

    /// Every way to hear it, from the injector's namespace and from another,
    /// where the root has the same id and nothing may arrive.
    #[test]
    fn only_the_injectors_namespace_hears_it() {
        type Way = (&'static str, fn(&mut XtestClient), [(u8, u32); 2]);
        let ways: [Way; 5] = [
            ("a core selection", |client| select(client, ROOT, 3), CORE),
            ("an XI2 selection", |client| select_xi(client, ROOT), XI),
            ("a passive grab", |client| grab_key(client, ROOT, ASYNC), CORE),
            ("the keyboard held", |client| hold_keyboard(client, ROOT, false), CORE),
            ("the same with owner events", |client| hold_keyboard(client, ROOT, true), CORE),
        ];
        for (name, listen, expected) in ways {
            for apart in [false, true] {
                let (_fixture, mut injector, mut other) = scene(apart);
                listen(&mut other);
                key(&mut injector);
                let expected = if apart { vec![] } else { expected.to_vec() };
                assert_eq!(heard(&mut other), expected, "{name}, another namespace: {apart}");
                assert_eq!(heard(&mut injector), [], "{name}: the injector asked for nothing there");
            }
        }
    }

    #[test]
    fn a_grab_comes_before_a_selection_and_xi2_before_core() {
        let (_fixture, mut injector, mut other) = scene(false);
        select(&mut injector, ROOT, 3);
        select(&mut other, ROOT, 3);
        key(&mut injector);
        // The injector's own events lie ahead of the reply it settled on.
        assert_eq!(heard(&mut other), CORE, "both selected core");
        select_xi(&mut other, ROOT);
        injector.fake_input(2, 38);
        injector.fake_input(3, 38);
        assert_eq!(heard(&mut injector), [], "core hears nothing beside XI2");
        assert_eq!(heard(&mut other), XI);
        let window = injector.next - 1;
        hold_keyboard(&mut injector, window, false);
        injector.fake_input(2, 38);
        injector.fake_input(3, 38);
        assert_eq!(heard(&mut injector), [(2, window), (3, window)], "the grab window");
        assert_eq!(heard(&mut other), [], "beside a grab");
        // Owner events: the client's own selection on the root comes first.
        hold_keyboard(&mut injector, window, true);
        injector.fake_input(2, 38);
        injector.fake_input(3, 38);
        assert_eq!(heard(&mut injector), CORE);
    }

    #[test]
    fn with_no_focus_only_a_held_keyboard_hears_it() {
        let (_fixture, mut injector, mut other) = scene(false);
        select(&mut other, ROOT, 3);
        grab_key(&mut other, ROOT, ASYNC);
        focus(&mut injector, NONE, 0);
        key(&mut injector);
        assert_eq!(heard(&mut other), []);
        hold_keyboard(&mut other, ROOT, false);
        key(&mut injector);
        assert_eq!(heard(&mut other), CORE);
    }

    /// A synchronous grab holds the release back until the client allows it,
    /// and it still finds the root then.
    #[test]
    fn a_frozen_key_is_delivered_when_the_grab_lets_go() {
        const ALLOW_EVENTS: u8 = 35;
        const ASYNC_KEYBOARD: u8 = 3;
        let (_fixture, mut injector, mut other) = scene(false);
        grab_key(&mut other, ROOT, SYNC);
        key(&mut injector);
        assert_eq!(heard(&mut other), [(2, ROOT)], "the release is held back");
        request(&mut other, ALLOW_EVENTS, ASYNC_KEYBOARD, &[0]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut released = heard(&mut other);
        while released.is_empty() && std::time::Instant::now() < deadline {
            released = heard(&mut other);
        }
        assert_eq!(released, [(3, ROOT)]);
    }

    #[test]
    fn the_reserved_chord_is_refused_there_too() {
        const CONTROL: u8 = 37;
        const ALT: u8 = 64;
        const BACKSPACE: u8 = 22;
        let (_fixture, mut injector, mut other) = scene(false);
        select(&mut other, ROOT, 1);
        for detail in [CONTROL, ALT, BACKSPACE] {
            injector.fake_input(2, detail);
        }
        injector.settle();
        assert_eq!(heard(&mut other), [(2, ROOT), (2, ROOT)], "the two modifiers and no more");
        for detail in [ALT, CONTROL, BACKSPACE] {
            injector.fake_input(3, detail);
        }
        injector.fake_input(2, BACKSPACE);
        injector.settle();
        assert_eq!(heard(&mut other), [(2, ROOT)], "alone it is a key");
    }

    /// The root's events carry the pointer's position and no child.
    #[test]
    fn the_event_names_the_root_and_the_pointer() {
        let (_fixture, mut injector, mut other) = scene(false);
        select(&mut other, ROOT, 1);
        key(&mut injector);
        let event = other.next_event(2);
        let word = |at: usize| read_u32(XByteOrder::LittleEndian, &event[at..at + 4]);
        let half = |at: usize| i16::from_le_bytes([event[at], event[at + 1]]);
        assert_eq!((event[1], word(8), word(12), word(16)), (38, ROOT, ROOT, 0), "key, root, event, child");
        assert_eq!((half(20), half(22), half(24), half(26)), (200, 120, 200, 120));
    }

    /// The first motion there is goes onto the bare root. It is kept, told to
    /// who selected it on the root, and the next key goes by it, not to the
    /// window at the origin.
    #[test]
    fn a_first_motion_onto_the_root_is_kept() {
        const QUERY_POINTER: u8 = 38;
        for apart in [false, true] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let mut injector = fixture.connect();
            let mut other = fixture.connect();
            let window = injector.next;
            request(&mut injector, 1, 0, &[window, ROOT, 0, 50 | (50 << 16), 0, 0, 1 << 11, 3]);
            request(&mut injector, 8, 0, &[window]);
            select(&mut other, ROOT, 3 | (1 << 6));
            injector.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 200, 120);
            injector.settle();
            request(&mut injector, QUERY_POINTER, 0, &[ROOT]);
            let reply = read_x_reply(&mut injector.stream, injector.order);
            let at = |record: &[u8], at: usize| i16::from_le_bytes([record[at], record[at + 1]]);
            assert_eq!((at(&reply, 16), at(&reply, 18)), (200, 120), "QueryPointer");
            if apart {
                other.assert_quiet("a motion in another namespace");
            } else {
                let motion = read_x_reply(&mut other.stream, other.order);
                assert_eq!((motion[0], read_u32(other.order, &motion[12..16])), (6, ROOT));
                assert_eq!((at(&motion, 20), at(&motion, 22), at(&motion, 24), at(&motion, 26)), (200, 120, 200, 120));
            }
            injector.fake_input(2, 38);
            injector.fake_input(3, 38);
            assert_eq!(heard(&mut injector), [], "the window at the origin");
            assert_eq!(heard(&mut other), if apart { vec![] } else { CORE.to_vec() });
        }
    }

    /// Where the Session places the windows, the last motion says which one
    /// the pointer is over.
    #[test]
    fn a_key_goes_to_the_window_under_the_pointer_that_the_session_placed() {
        let mut fixture = XtestFixture::new();
        let mut client = fixture.connect();
        let window = fixture.focused_window(&mut client);
        client.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 5, 5);
        focus(&mut client, POINTER_ROOT, 0);
        client.fake_input(2, 38);
        client.fake_input(3, 38);
        assert_eq!(heard(&mut client), [(2, window), (3, window)]);
        client.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 200, 120);
        client.fake_input(2, 38);
        client.fake_input(3, 38);
        assert_eq!(heard(&mut client), [], "outside it");
    }
}
