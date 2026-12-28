// A key that Session keeps in the window it chose, beside the same key as it
// is otherwise: a focus or a grab elsewhere takes only the second one there.

#[cfg(unix)]
mod kept_key {
    use super::held_keyboard::{hold_core, hold_xi};
    use super::key_grab_focus::{focus, request};
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::xtest_root_key::{ROOT, grab_key, heard};
    use super::*;
    use std::time::Duration;
    use AuthorityRoutedInputOrigin::{Physical, PhysicalKept};

    const A: u32 = 30;

    /// A mapped window that selects keys.
    fn window(client: &mut XtestClient, parent: u32) -> u32 {
        let window = client.next;
        client.next += 1;
        request(client, 1, 0, &[window, parent, 0, 16 | (16 << 16), 0, 0, 1 << 11, 3]);
        request(client, 8, 0, &[window]);
        client.settle();
        window
    }

    /// What both clients hear, once `count` events are there.
    fn hear(clients: [&mut XtestClient; 2], count: usize) -> [Vec<(u8, u32)>; 2] {
        let mut all = [Vec::new(), Vec::new()];
        let until = std::time::Instant::now() + Duration::from_secs(5);
        let [one, two] = clients;
        while all[0].len() + all[1].len() < count {
            assert!(std::time::Instant::now() < until, "only {all:?}");
            all[0].extend(heard(one));
            all[1].extend(heard(two));
        }
        all
    }

    /// Where a key goes that Session sends to the first window, after `way`
    /// was done with a window inside it, another of the same client, and one
    /// of the second client.
    fn goes(way: fn(&mut XtestClient, &mut XtestClient, [u32; 3]), origin: AuthorityRoutedInputOrigin) -> usize {
        let mut fixture = XtestFixture::sharing_a_namespace();
        let (mut one, mut two) = (fixture.connect(), fixture.connect());
        let (here, surface) = fixture.focused_surface(&mut one);
        let windows = [window(&mut one, here), window(&mut one, ROOT), window(&mut two, ROOT)];
        way(&mut one, &mut two, windows);
        fixture.session_key(surface, A, true, origin);
        fixture.session_key(surface, A, false, origin);
        let [mut keys, others] = hear([&mut one, &mut two], 2);
        keys.extend(others);
        let [(2, press), (3, release)] = keys[..] else {
            panic!("not one press and its release: {keys:?}");
        };
        assert_eq!(press, release);
        let all = [here, windows[0], windows[1], windows[2], ROOT];
        all.iter().position(|window| *window == press).unwrap()
    }

    #[test]
    fn it_stays_there_whatever_a_client_does() {
        const HERE: usize = 0;
        const INSIDE: usize = 1;
        const SECOND: usize = 2;
        const OTHER: usize = 3;
        const AT_ROOT: usize = 4;
        type Way = (&'static str, fn(&mut XtestClient, &mut XtestClient, [u32; 3]), usize, usize);
        let ways: [Way; 8] = [
            ("nothing", |_, _, _| {}, HERE, HERE),
            ("a focus inside", |one, _, at| focus(one, at[0], 2), INSIDE, INSIDE),
            ("a focus elsewhere", |one, _, at| focus(one, at[1], 2), SECOND, HERE),
            ("the keyboard held inside", |one, _, at| assert_eq!(hold_core(one, at[0]), 0), INSIDE, INSIDE),
            ("the keyboard held elsewhere", |one, _, at| assert_eq!(hold_core(one, at[1]), 0), SECOND, HERE),
            ("the keyboard held by another client", |_, two, at| assert_eq!(hold_core(two, at[2]), 0), OTHER, HERE),
            ("a key of the root", |_, two, _| grab_key(two, ROOT, 1), AT_ROOT, HERE),
            ("a key of the window, by another client", |_, two, at| grab_key(two, at[2], 1), HERE, HERE),
        ];
        for (name, way, before, kept) in ways {
            assert_eq!(goes(way, Physical), before, "{name}, as otherwise");
            assert_eq!(goes(way, PhysicalKept), kept, "{name}, kept");
        }
    }

    /// The chord that is refused to a client's own keys passes as the seat's.
    #[test]
    fn it_is_a_key_of_the_seat_in_the_reserved_chord() {
        for origin in [Physical, PhysicalKept] {
            let mut fixture = XtestFixture::sharing_a_namespace();
            let (mut one, mut two) = (fixture.connect(), fixture.connect());
            let (here, surface) = fixture.focused_surface(&mut one);
            for keycode in [29, 56, 14] {
                fixture.session_key(surface, keycode, true, origin);
            }
            assert_eq!(hear([&mut one, &mut two], 3)[0], [(2, here); 3], "{origin:?}");
        }
    }

    /// A prompt that holds the keyboard takes what a program sends to a window
    /// of its own group. From a window of another group it gets nothing.
    #[test]
    fn a_keyboard_grab_takes_no_programs_key_from_another_group() {
        for hold in [hold_core, hold_xi] {
            for apart in [true, false] {
                let mut fixture = XtestFixture::second_client_apart(apart);
                let (mut terminal, mut prompt) = (fixture.connect(), fixture.connect());
                let (_, surface) = fixture.focused_surface(&mut terminal);
                let field = window(&mut prompt, ROOT);
                assert_eq!(hold(&mut prompt, field), 0);
                for pressed in [true, false] {
                    fixture.session_key(surface, A, pressed, AuthorityRoutedInputOrigin::Synthetic);
                }
                let [typed, taken] = hear([&mut terminal, &mut prompt], 2).map(|keys| keys.len());
                std::thread::sleep(Duration::from_millis(50));
                assert!(heard(&mut terminal).is_empty() && heard(&mut prompt).is_empty());
                assert_eq!([typed, taken], if apart { [2, 0] } else { [0, 2] });
            }
        }
    }
}
