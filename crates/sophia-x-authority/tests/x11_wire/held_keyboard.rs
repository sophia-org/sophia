// Whoever holds the keyboard hears every key: no passive grab of another
// client starts meanwhile (t464). The expectations are Xvfb's.

#[cfg(unix)]
mod held_keyboard {
    use super::key_grab_focus::{focus, request};
    use super::xtest_admission_socket::XtestClient;
    use super::xtest_root_key::{ROOT, grab_key, heard, scene};
    use super::*;

    const ASYNC_BOTH: u32 = u32::from_le_bytes([1, 1, 0, 0]);
    const GRANTED: u8 = 0;
    const ALREADY_GRABBED: u8 = 1;

    /// GrabKeyboard, as a password prompt does it: the status.
    pub(super) fn hold_core(client: &mut XtestClient, window: u32) -> u8 {
        request(client, 31, 0, &[window, 0, ASYNC_BOTH]);
        read_x_reply(&mut client.stream, client.order)[1]
    }

    /// XIGrabDevice of the master keyboard for KeyPress and KeyRelease.
    pub(super) fn hold_xi(client: &mut XtestClient, window: u32) -> u8 {
        let body = [window, 0, 0, 3 | (1 << 16) | (1 << 24), 1 << 16, (1 << 2) | (1 << 3)];
        request(client, X_INPUT_MAJOR_OPCODE, X_INPUT_GRAB_DEVICE_MINOR_OPCODE, &body);
        read_x_reply(&mut client.stream, client.order)[8]
    }

    fn let_go_core(client: &mut XtestClient) {
        request(client, 32, 0, &[0]);
        client.settle();
    }

    fn let_go_xi(client: &mut XtestClient) {
        request(client, X_INPUT_MAJOR_OPCODE, X_INPUT_UNGRAB_DEVICE_MINOR_OPCODE, &[0, 3]);
        client.settle();
    }

    type Hold = (&'static str, fn(&mut XtestClient, u32) -> u8, fn(&mut XtestClient), u8);
    const HOLDS: [Hold; 2] = [
        ("GrabKeyboard", hold_core, let_go_core, 0),
        ("XIGrabDevice", hold_xi, let_go_xi, 100),
    ];

    #[test]
    fn a_shortcut_of_another_client_takes_no_key_from_a_prompt() {
        for (name, hold, let_go, kind) in HOLDS {
            for shortcut_on_root in [false, true] {
                let case = format!("{name}, shortcut on the root: {shortcut_on_root}");
                let (_fixture, mut prompt, mut other) = scene(false);
                let window = prompt.next - 1;
                focus(&mut prompt, window, 2);
                let shortcut = if shortcut_on_root { ROOT } else { window };
                grab_key(&mut other, shortcut, 1);
                assert_eq!(hold(&mut prompt, window), GRANTED, "{case}");
                prompt.fake_input(2, 38);
                prompt.fake_input(3, 38);
                assert_eq!(heard(&mut prompt), [(kind + 2, window), (kind + 3, window)], "{case}");
                assert_eq!(heard(&mut other), [], "{case}");

                // Let go while the key is down: its release starts nothing.
                prompt.fake_input(2, 38);
                assert_eq!(heard(&mut prompt), [(kind + 2, window)], "{case}");
                let_go(&mut prompt);
                prompt.fake_input(3, 38);
                // The prompt asks first: its keys are through by then.
                heard(&mut prompt);
                assert_eq!(heard(&mut other), [], "the rest of that key, {case}");

                prompt.fake_input(2, 38);
                prompt.fake_input(3, 38);
                assert_eq!(heard(&mut prompt), [], "{case}");
                assert_eq!(heard(&mut other), [(2, shortcut), (3, shortcut)], "after it, {case}");
            }
        }
    }

    /// The other direction: a shortcut that took the key keeps it to the
    /// release, and a prompt is told so.
    #[test]
    fn a_prompt_waits_for_a_shortcut_that_has_the_key() {
        for (name, hold, _, kind) in HOLDS {
            let (_fixture, mut prompt, mut other) = scene(false);
            let window = prompt.next - 1;
            focus(&mut prompt, window, 2);
            grab_key(&mut other, window, 1);
            prompt.fake_input(2, 38);
            assert_eq!(hold(&mut prompt, window), ALREADY_GRABBED, "{name}");
            prompt.fake_input(3, 38);
            assert_eq!(heard(&mut prompt), [], "{name}");
            assert_eq!(heard(&mut other), [(2, window), (3, window)], "{name}");
            assert_eq!(hold(&mut prompt, window), GRANTED, "{name}");
            prompt.fake_input(2, 38);
            assert_eq!(heard(&mut prompt), [(kind + 2, window)], "{name}");
            assert_eq!(heard(&mut other), [], "{name}");
        }
    }
}
