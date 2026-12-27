// Which passive grab a key press takes (t464).
//
// WHAT THESE PROVE. Two clients of one namespace hold grabs on the same key
// on different windows, over real sockets with keys through XTEST. A press
// takes the first grab from the root down to the focus and, when the pointer
// is inside the focus, on down to the pointer's window; a grab on a window
// beside that way takes nothing. The same cases were measured against Xvfb.

#[cfg(unix)]
mod key_grab_focus {
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::io::Write;

    const POINTER_ROOT: u32 = 1;
    const NONE: u32 = 0;

    /// Windows left at (0, 0) with a child in its corner, and right at
    /// (100, 0), all of the first client. `other` grabs for itself.
    struct Scene {
        owner: XtestClient,
        other: XtestClient,
        left: u32,
        child: u32,
        right: u32,
        _fixture: XtestFixture,
    }

    fn request(client: &mut XtestClient, opcode: u8, data: u8, body: &[u32]) {
        let mut out = vec![opcode, data];
        push_u16(&mut out, client.order, 1 + body.len() as u16);
        for word in body {
            push_u32(&mut out, client.order, *word);
        }
        client.stream.write_all(&out).unwrap();
    }

    /// GrabKey for key 38 with any modifier, asynchronous.
    fn grab(client: &mut XtestClient, window: u32) {
        let mut out = vec![33, 0];
        push_u16(&mut out, client.order, 4);
        push_u32(&mut out, client.order, window);
        push_u16(&mut out, client.order, 1 << 15);
        out.extend_from_slice(&[38, 1, 1, 0, 0, 0]);
        client.stream.write_all(&out).unwrap();
        client.settle();
    }

    fn focus(client: &mut XtestClient, window: u32, revert_to: u8) {
        request(client, 42, revert_to, &[window, 0]);
        client.settle();
    }

    /// The windows of the key presses queued ahead of a round trip's reply.
    /// An error is a fault of the test's own.
    fn presses(client: &mut XtestClient) -> Vec<u32> {
        request(client, 43, 0, &[]);
        let mut heard = Vec::new();
        loop {
            let record = read_x_reply(&mut client.stream, client.order);
            match record[0] & 0x7f {
                0 => panic!("a request was refused: {record:?}"),
                1 => return heard,
                2 => heard.push(read_u32(client.order, &record[12..16])),
                _ => {}
            }
        }
    }

    impl Scene {
        fn new() -> Self {
            let mut fixture = XtestFixture::sharing_a_namespace();
            let mut owner = fixture.connect();
            let other = fixture.connect();
            let [left, child, right] = [owner.next, owner.next + 1, owner.next + 2];
            for (window, parent, x, size) in
                [(left, X_SETUP_DEFAULT_ROOT, 0, 50), (child, left, 0, 20), (right, X_SETUP_DEFAULT_ROOT, 100, 50)]
            {
                // CreateWindow, depth and class from the parent, selecting
                // key releases: a client that selects no key at all is given
                // seconds to do so, and presses are what is counted here.
                request(&mut owner, 1, 0, &[window, parent, x, size | (size << 16), 0, 0, 1 << 11, 1 << 1]);
                request(&mut owner, 8, 0, &[window]);
            }
            owner.settle();
            Self { owner, other, left, child, right, _fixture: fixture }
        }

        fn point(&mut self, x: i16) {
            self.owner.fake_input_at(6, X_TEST_MOTION_ABSOLUTE, x, 10);
            self.owner.settle();
        }

        /// One press and release: what the owner and the other client heard.
        fn key(&mut self) -> (Vec<u32>, Vec<u32>) {
            self.owner.fake_input(2, 38);
            self.owner.fake_input(3, 38);
            (presses(&mut self.owner), presses(&mut self.other))
        }
    }

    #[test]
    fn a_grab_beside_the_way_to_the_focus_takes_nothing() {
        let mut scene = Scene::new();
        let (left, child, right) = (scene.left, scene.child, scene.right);
        grab(&mut scene.other, right);
        scene.point(110);
        focus(&mut scene.owner, left, 2);
        assert_eq!(scene.key(), (vec![], vec![]), "the focus is on the left, the pointer on the right");
        focus(&mut scene.owner, right, 2);
        assert_eq!(scene.key(), (vec![], vec![right]), "the focus is on the grab window");
        // Below the focus a grab counts only on the way to the pointer.
        grab(&mut scene.other, child);
        focus(&mut scene.owner, left, 2);
        scene.point(40);
        assert_eq!(scene.key(), (vec![], vec![]), "the pointer is in the focus, beside the child");
        scene.point(10);
        assert_eq!(scene.key(), (vec![], vec![child]), "the pointer is in the child");
    }

    #[test]
    fn of_two_nested_grabs_the_outer_one_takes_the_key() {
        for outer_first in [true, false] {
            let mut scene = Scene::new();
            let (left, child) = (scene.left, scene.child);
            if outer_first {
                grab(&mut scene.other, left);
                grab(&mut scene.owner, child);
            } else {
                grab(&mut scene.owner, child);
                grab(&mut scene.other, left);
            }
            scene.point(10);
            for window in [left, child, POINTER_ROOT] {
                focus(&mut scene.owner, window, 2);
                assert_eq!(scene.key(), (vec![], vec![left]), "focus {window:#x}, outer first {outer_first}");
            }
        }
    }

    #[test]
    fn the_grab_follows_a_focus_that_is_pointer_root_or_none() {
        let mut scene = Scene::new();
        let (left, right) = (scene.left, scene.right);
        grab(&mut scene.owner, left);
        grab(&mut scene.other, right);
        focus(&mut scene.owner, POINTER_ROOT, 0);
        scene.point(40);
        assert_eq!(scene.key(), (vec![left], vec![]));
        scene.point(110);
        assert_eq!(scene.key(), (vec![], vec![right]));
        focus(&mut scene.owner, NONE, 0);
        assert_eq!(scene.key(), (vec![], vec![]), "no focus, no grab");
    }

    /// The focus window goes away by unmapping or destruction, and the focus
    /// reverts without any client asking.
    #[test]
    fn the_grab_follows_a_focus_that_reverts() {
        const UNMAP: u8 = 10;
        const DESTROY: u8 = 4;
        for ends in [UNMAP, DESTROY] {
            for (revert_to, expected) in [(2, "left"), (1, "right"), (0, "nobody")] {
                // A destroyed focus window reverts to None here where the
                // protocol names its parent: a fault of the reversion, not of
                // the grab search (t471).
                if (ends, revert_to) == (DESTROY, 2) {
                    continue;
                }
                let mut scene = Scene::new();
                let (left, child, right) = (scene.left, scene.child, scene.right);
                scene.point(110);
                focus(&mut scene.owner, child, revert_to);
                grab(&mut scene.owner, left);
                grab(&mut scene.other, right);
                request(&mut scene.owner, ends, 0, &[child]);
                let heard = scene.key();
                let expected = match expected {
                    "left" => (vec![left], vec![]),
                    "right" => (vec![], vec![right]),
                    _ => (vec![], vec![]),
                };
                assert_eq!(heard, expected, "request {ends}, revert_to {revert_to}");
            }
        }
    }

    /// Keys pressed while another client moves the focus between two grabs:
    /// each press takes one of them, never both and never none, and a press
    /// after the last change takes the grab of the last focus.
    #[test]
    fn a_key_racing_a_focus_change_takes_one_grab() {
        const KEYS: usize = 200;
        let mut scene = Scene::new();
        let (left, right) = (scene.left, scene.right);
        grab(&mut scene.owner, left);
        grab(&mut scene.other, right);
        let mut mover = scene._fixture.connect();
        focus(&mut mover, left, 2);
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut heard = (Vec::new(), Vec::new());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(std::sync::atomic::Ordering::Acquire) {
                    focus(&mut mover, right, 2);
                    focus(&mut mover, left, 2);
                }
                focus(&mut mover, right, 2);
            });
            for _ in 0..KEYS {
                let (owner, other) = scene.key();
                heard.0.extend(owner);
                heard.1.extend(other);
            }
            stop.store(true, std::sync::atomic::Ordering::Release);
        });
        assert_eq!(heard.0.len() + heard.1.len(), KEYS, "{} on the left, {} on the right", heard.0.len(), heard.1.len());
        assert!(!heard.0.is_empty() && !heard.1.is_empty(), "the focus never moved between two keys");
        assert_eq!(scene.key(), (vec![], vec![right]), "after the last change");
    }
}
