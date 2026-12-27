// A key for a client that has selected no keys (t489).
//
// The first such key waits a moment for a client that is still starting. A
// client that never selects keys must lose nothing else by it: not its pointer
// events, and not its connection.
#[cfg(unix)]
mod key_startup_wait {
    use super::key_focus_subtree::{next_key_window, press};
    use super::pointer_queries::{Client, Fixture};
    use super::*;
    use std::io::Write;
    use std::time::{Duration, Instant};

    const BUTTONS: u32 = 4 | 8;
    const KEYS: u32 = 1 | 2;
    const PRESS: InputEventKind = InputEventKind::Key {
        keycode: 38,
        pressed: true,
    };
    const RELEASE: InputEventKind = InputEventKind::Key {
        keycode: 38,
        pressed: false,
    };

    fn select(client: &mut Client, window: u32, mask: u32) {
        client
            .stream
            .write_all(&change_window_event_mask_request(
                client.order,
                window,
                mask,
            ))
            .unwrap();
    }

    fn keyless(f: &mut Fixture, client: &mut Client) -> (u32, SurfaceId) {
        let window = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
        select(client, window, BUTTONS);
        let surface = f.surface(client, window);
        (window, surface)
    }

    fn send(f: &mut Fixture, surface: SurfaceId, kind: InputEventKind) {
        f.send(surface, kind, (143.0, 259.0), (43.0, 59.0));
    }

    fn flushed(f: &Fixture, count: usize) {
        for _ in 0..count {
            let delivered = f.deliveries.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(delivered.outcome, AuthorityInputDeliveryOutcome::Flushed);
        }
    }

    #[test]
    fn a_client_without_key_selection_keeps_its_pointer_and_its_connection() {
        let mut f = Fixture::new(false);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let (first, surface) = keyless(&mut f, &mut client);
        let (_, second) = keyless(&mut f, &mut client);

        let started = Instant::now();
        // Another key and another window do not wait again.
        for (surface, kind) in [
            (surface, PRESS),
            (surface, RELEASE),
            (second, PRESS),
            (second, RELEASE),
        ] {
            send(&mut f, surface, kind);
        }
        send(
            &mut f,
            surface,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
        );
        send(
            &mut f,
            surface,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: false,
            },
        );
        flushed(&f, 6);
        let waited = started.elapsed();
        assert!(
            waited >= Duration::from_millis(500),
            "the first key waited: {waited:?}"
        );
        assert!(
            waited < Duration::from_millis(1000),
            "only the first key waited: {waited:?}"
        );

        for kind in [4, 5] {
            let record = loop {
                let record = read_x_record(&mut client.stream);
                assert!(!matches!(record[0], 2 | 3), "nobody selected the key");
                if record[0] == kind {
                    break record;
                }
            };
            assert_eq!(first, read_u32(client.order, &record[12..16]));
        }
        client.barrier();
    }

    #[test]
    fn a_wait_for_a_selection_does_not_fill_the_clients_queue() {
        let mut f = Fixture::new(false);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let (_, surface) = keyless(&mut f, &mut client);

        // The fixture's queue holds 16.
        send(&mut f, surface, PRESS);
        for _ in 0..60 {
            send(&mut f, surface, InputEventKind::PointerMotion);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            f.deliveries.try_recv().is_err(),
            "all of them stand behind the key"
        );
        send(
            &mut f,
            surface,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
        );
        flushed(&f, 62);
        while read_x_record(&mut client.stream)[0] != 4 {}
        client.barrier();
    }

    #[test]
    fn a_client_that_selects_keys_while_the_first_one_waits_gets_it() {
        let mut f = Fixture::new(false);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let (window, surface) = keyless(&mut f, &mut client);

        let started = Instant::now();
        send(&mut f, surface, PRESS);
        std::thread::sleep(Duration::from_millis(300));
        select(&mut client, window, KEYS);
        flushed(&f, 1);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "the selection ended the wait"
        );
        assert_eq!(Some(window), next_key_window(&mut client));
    }

    #[test]
    fn a_client_that_selects_keys_after_the_wait_gets_the_next_one() {
        let mut f = Fixture::new(false);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let (window, surface) = keyless(&mut f, &mut client);

        send(&mut f, surface, PRESS);
        std::thread::sleep(Duration::from_millis(800));
        flushed(&f, 1);
        select(&mut client, window, KEYS);
        assert_eq!(None, next_key_window(&mut client), "the first key is gone");
        press(&mut f, surface);
        assert_eq!(Some(window), next_key_window(&mut client));
    }
}
