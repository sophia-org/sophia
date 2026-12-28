// A key or a button that is down in a window when synthetic input ends.

#[cfg(unix)]
mod lock_key_release {
    use super::key_grab_focus::request;
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::io::Write;
    use std::time::{Duration, Instant};
    use AuthorityRoutedInputOrigin::{Physical, Synthetic};

    const A: u32 = 30;
    /// The same key as the X server names it.
    const X_A: u8 = 38;
    const KEY: [u8; 2] = [2, 3];
    const BUTTON: [u8; 2] = [4, 5];

    /// The keys and buttons ahead of a round trip's reply.
    fn heard(client: &mut XtestClient) -> Vec<u8> {
        request(client, 43, 0, &[]);
        let mut events = Vec::new();
        loop {
            match read_x_reply(&mut client.stream, client.order)[0] & 0x7f {
                0 => panic!("a request was refused"),
                1 => return events,
                code @ 2..=5 => events.push(code),
                _ => {}
            }
        }
    }

    /// Everything that comes until `count` events are there, and shortly after.
    fn hear(client: &mut XtestClient, count: usize) -> Vec<u8> {
        let mut all = Vec::new();
        let until = Instant::now() + Duration::from_secs(2);
        while all.len() < count && Instant::now() < until {
            all.extend(heard(client));
        }
        std::thread::sleep(Duration::from_millis(50));
        all.extend(heard(client));
        all
    }

    /// The first client's window has the focus and selects keys and buttons.
    fn scene() -> (XtestFixture, XtestClient, SurfaceId, u32) {
        let mut fixture = XtestFixture::sharing_a_namespace();
        let mut client = fixture.connect();
        let (window, surface) = fixture.focused_surface(&mut client);
        let mask = change_window_event_mask_request(client.order, window, 15 | (1 << 21));
        client.stream.write_all(&mask).unwrap();
        client.barrier();
        (fixture, client, surface, window)
    }

    /// Session sends this one itself after the change.
    #[test]
    fn a_key_of_the_person_comes_up() {
        let (mut fixture, mut client, surface, _) = scene();
        fixture.session_key(surface, A, true, Physical);
        assert_eq!(hear(&mut client, 1), [2]);
        fixture.lock_input();
        assert!(hear(&mut client, 0).is_empty(), "nobody else releases it");
        fixture.session_key(surface, A, false, Physical);
        assert_eq!(hear(&mut client, 1), [3]);
    }

    /// The program can neither release it a second time nor press another.
    #[test]
    fn what_a_program_holds_comes_up_once_and_the_program_stays_out() {
        for (name, [press, release], detail) in [("a key", KEY, X_A), ("a button", BUTTON, 1)] {
            let (fixture, mut client, _, _) = scene();
            client.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 5, 7);
            client.fake_input(press, detail);
            assert_eq!(hear(&mut client, 1), [press], "{name}");
            fixture.lock_input();
            assert_eq!(hear(&mut client, 1), [release], "{name}");
        }
        let (mut fixture, mut client, surface, _) = scene();
        fixture.session_key(surface, A, true, Synthetic);
        assert_eq!(hear(&mut client, 1), [2]);
        fixture.lock_input();
        fixture.session_key(surface, A, false, Synthetic);
        fixture.session_key(surface, A, true, Synthetic);
        assert_eq!(hear(&mut client, 1), [3], "one release and no press");
    }

    #[test]
    fn what_is_up_already_is_not_released_again() {
        let (fixture, mut client, _, _) = scene();
        client.fake_input(2, X_A);
        client.fake_input(3, X_A);
        assert_eq!(hear(&mut client, 2), [2, 3]);
        fixture.lock_input();
        assert!(hear(&mut client, 0).is_empty());
    }

    /// The window's own grab holds the keyboard back when the change comes. The
    /// release comes if the press was heard, whether the program sent its own or
    /// not, and none comes for a press that was never heard.
    #[test]
    fn a_frozen_keyboard_does_not_swallow_the_release() {
        let ways: [(&[u8], &[u8], &[u8]); 4] =
            [(&[2], &[], &[3]), (&[2], &[3], &[3]), (&[2], &[3, 2], &[3]), (&[], &[2], &[])];
        for (before, during, after) in ways {
            let (fixture, mut client, _, window) = scene();
            for event in before {
                client.fake_input(*event, X_A);
            }
            assert_eq!(hear(&mut client, before.len()), before);
            // GrabKeyboard, the keyboard synchronous.
            request(&mut client, 31, 0, &[window, 0, 1]);
            assert_eq!(read_x_reply(&mut client.stream, client.order)[..2], [1, 0]);
            for event in during {
                client.fake_input(*event, X_A);
            }
            assert!(hear(&mut client, 0).is_empty(), "{during:?} waits");
            fixture.lock_input();
            assert_eq!(hear(&mut client, after.len()), after, "{before:?}, then {during:?}");
        }
    }

    /// The window is the first client's, and the program that sent the key goes.
    #[test]
    fn it_comes_up_when_the_program_goes() {
        for (name, [press, release], detail) in [("a key", KEY, X_A), ("a button", BUTTON, 1)] {
            let (mut fixture, mut client, _, _) = scene();
            let mut program = fixture.connect();
            program.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 5, 7);
            program.fake_input(press, detail);
            assert_eq!(hear(&mut client, 1), [press], "{name}");
            program.stream.shutdown(std::net::Shutdown::Both).unwrap();
            assert_eq!(hear(&mut client, 1), [release], "{name}");
        }
    }
}
