// Where the focus goes when its window is destroyed (t471).
//
// WHAT THESE PROVE. Destruction takes the focus where unmapping does: to
// PointerRoot or None if the client asked for that, and with RevertToParent
// to the nearest viewable ancestor that stays, once, however much of the tree
// goes. The expected values are Xvfb's.

#[cfg(unix)]
mod focus_destruction {
    use super::key_grab_focus::{focus, grab, presses, request};
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::time::{Duration, Instant};

    const TO_NONE: u8 = 0;
    const TO_POINTER_ROOT: u8 = 1;
    const TO_PARENT: u8 = 2;
    const UNMAP: u8 = 10;
    const DESTROY: u8 = 4;
    const DESTROY_SUBWINDOWS: u8 = 5;

    /// A name, the requests, each with the window it names, and who has the
    /// focus then: 0 the toplevel, 1 the window in it, 2 the focus window in
    /// that, `None` the root.
    type Way = (&'static str, &'static [(u8, usize)], Option<usize>);

    fn window(client: &mut XtestClient, parent: u32, size: u32) -> u32 {
        let window = client.next;
        client.next += 1;
        // Selecting key releases, so a press nobody grabs waits for nothing.
        request(client, 1, 0, &[window, parent, 0, size | (size << 16), 0, 0, 1 << 11, 1 << 1]);
        request(client, 8, 0, &[window]);
        client.settle();
        window
    }

    /// GetInputFocus: the window and its revert_to.
    fn focused(client: &mut XtestClient) -> (u32, u8) {
        request(client, 43, 0, &[]);
        loop {
            let record = read_x_reply(&mut client.stream, client.order);
            match record[0] & 0x7f {
                0 => panic!("a request was refused: {record:?}"),
                1 => return (read_u32(client.order, &record[8..12]), record[1]),
                _ => {}
            }
        }
    }

    /// Where RevertToParent leads, and what the other two always give.
    fn cases(parent: u32) -> [(u8, (u32, u8)); 3] {
        [(TO_PARENT, (parent, TO_NONE)), (TO_POINTER_ROOT, (1, TO_POINTER_ROOT)), (TO_NONE, (0, TO_NONE))]
    }

    #[test]
    fn a_destroyed_focus_window_gives_the_focus_to_the_nearest_ancestor_that_stays() {
        let mut fixture = XtestFixture::sharing_a_namespace();
        let mut client = fixture.connect();
        let ways: [Way; 5] = [
            ("the focus window", &[(DESTROY, 2)], Some(1)),
            ("the focus window in an unmapped parent", &[(UNMAP, 1), (DESTROY, 2)], Some(0)),
            ("the parent with it", &[(DESTROY, 1)], Some(0)),
            ("everything in the toplevel", &[(DESTROY_SUBWINDOWS, 0)], Some(0)),
            ("the toplevel with all", &[(DESTROY, 0)], None),
        ];
        for (name, requests, heir) in ways {
            for which in 0..3 {
                let top = window(&mut client, X_SETUP_DEFAULT_ROOT, 60);
                let middle = window(&mut client, top, 40);
                let tree = [top, middle, window(&mut client, middle, 20)];
                let (revert_to, expected) = cases(heir.map_or(X_SETUP_DEFAULT_ROOT, |heir| tree[heir]))[which];
                focus(&mut client, tree[2], revert_to);
                for (opcode, index) in requests {
                    request(&mut client, *opcode, 0, &[tree[*index]]);
                }
                assert_eq!(focused(&mut client), expected, "{name}, revert_to {revert_to}");
            }
        }
    }

    #[test]
    fn a_leaving_client_gives_the_focus_to_the_nearest_ancestor_that_stays() {
        // How many of the three nested windows the leaving client made.
        for own in 1..=3 {
            for which in 0..3 {
                let mut fixture = XtestFixture::sharing_a_namespace();
                let mut staying = fixture.connect();
                let mut leaving = fixture.connect();
                let mut tree = vec![X_SETUP_DEFAULT_ROOT];
                for depth in 0..3u32 {
                    let maker = if depth + own >= 3 { &mut leaving } else { &mut staying };
                    let made = window(maker, tree[tree.len() - 1], 60 - depth * 20);
                    tree.push(made);
                }
                let (revert_to, expected) = cases(tree[3 - own as usize])[which];
                focus(&mut leaving, tree[3], revert_to);
                assert_eq!(focused(&mut staying), (tree[3], revert_to));
                drop(leaving);
                let deadline = Instant::now() + Duration::from_secs(5);
                while focused(&mut staying).0 == tree[3] && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                assert_eq!(focused(&mut staying), expected, "{own} windows leave, revert_to {revert_to}");
            }
        }
    }

    /// With the focus at None no passive grab fires, a global shortcut's on
    /// the root included, so losing the focus this way loses those too.
    #[test]
    fn a_grab_on_the_root_still_fires_after_the_focus_window_is_destroyed() {
        let mut fixture = XtestFixture::sharing_a_namespace();
        let mut client = fixture.connect();
        let mut shortcuts = fixture.connect();
        grab(&mut shortcuts, X_SETUP_DEFAULT_ROOT);
        // A dialog's child in a toplevel that stays, then a whole toplevel.
        for destroyed in [1, 0] {
            let top = window(&mut client, X_SETUP_DEFAULT_ROOT, 60);
            let tree = [top, window(&mut client, top, 40)];
            focus(&mut client, tree[1], TO_PARENT);
            request(&mut client, DESTROY, 0, &[tree[destroyed]]);
            client.settle();
            // XTEST has no target for a key over the bare root yet, so the
            // pointer stays over a window.
            let under = window(&mut client, X_SETUP_DEFAULT_ROOT, 80);
            client.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, 5, 5);
            client.fake_input(2, 38);
            client.fake_input(3, 38);
            client.settle();
            assert_eq!(presses(&mut shortcuts), [X_SETUP_DEFAULT_ROOT], "window {destroyed} destroyed");
            request(&mut client, DESTROY, 0, &[under]);
            client.settle();
        }
    }
}
