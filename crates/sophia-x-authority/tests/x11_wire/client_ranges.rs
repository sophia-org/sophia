// Resource id ranges: the ids XC-MISC gives, and ranges given out again
// after their client left (t428).

#[cfg(unix)]
mod client_ranges {
    use super::client_lifetime::{connected, request};
    use super::*;
    use std::collections::BTreeSet;
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    const ORDER: XByteOrder = XByteOrder::LittleEndian;
    const RANGES: usize = 2047;
    const RANGE_SIZE: u32 = 0x20_0000;

    /// Every surface the service said was drawn or removed.
    #[derive(Default)]
    struct Surfaces {
        drawn: BTreeSet<SurfaceId>,
        removed: BTreeSet<SurfaceId>,
    }

    fn with_service<T>(name: &str, act: impl FnOnce(&Path) -> T) -> (T, Surfaces) {
        let path = std::env::temp_dir().join(format!("sophia-x-ranges-{name}-{}.sock", std::process::id()));
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(429)).unwrap();
        let (transactions, observed) = sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
        let (stop, commands) = sync_channel(1);
        let broker = XServerFrontendRouteBroker::new(std::num::NonZeroUsize::new(512).unwrap());
        let server = std::thread::spawn(move || run_x_server_frontend_routed_until_stopped(config, transactions, broker, commands));
        let session = std::thread::spawn(move || {
            let mut surfaces = Surfaces::default();
            for batch in observed {
                surfaces.drawn.extend(batch.transactions.iter().map(|transaction| transaction.surface));
                surfaces.removed.extend(batch.removed_surfaces);
            }
            surfaces
        });
        wait_for_socket(&path);
        let acted = act(&path);
        let _ = stop.send(XServerFrontendServiceCommand::StopAndDisconnect);
        server.join().unwrap().unwrap();
        let _ = std::fs::remove_file(&path);
        (acted, session.join().unwrap())
    }

    /// The new client's base, or None when it was refused a setup.
    fn base_or_refusal(path: &Path) -> Option<(UnixStream, u32)> {
        let mut client = connect_x_socket(path);
        client.set_read_timeout(Some(X_RECORD_READ_TIMEOUT)).unwrap();
        client.write_all(&setup_request(ORDER, 11, 0, b"", b"")).unwrap();
        let mut head = [0u8; 8];
        fill_from_socket(&mut client, &mut head);
        let mut rest = vec![0u8; usize::from(read_u16(ORDER, &head[6..8])) * 4];
        fill_from_socket(&mut client, &mut rest);
        (head[0] == 1).then(|| (client, read_u32(ORDER, &rest[4..8])))
    }

    /// Connects and leaves until a new client gets `base`.
    fn given_again(path: &Path, base: u32) -> UnixStream {
        for _ in 0..RANGES * 2 {
            let (client, given) = base_or_refusal(path).expect("a range was free");
            if given == base {
                return client;
            }
        }
        panic!("range {base:#x} was never given out again");
    }

    /// Waits for the reply to a request that has one, passing over events.
    fn reply(client: &mut UnixStream, bytes: &[u8]) -> Result<[u8; 32], u8> {
        client.write_all(bytes).unwrap();
        loop {
            let record = read_x_record(client);
            match record[0] {
                0 => return Err(record[1]),
                1 => return Ok(record),
                _ => {}
            }
        }
    }

    /// Whether everything sent so far was accepted.
    fn accepted(client: &mut UnixStream) -> Result<(), u8> {
        reply(client, &request(ORDER, 43, 0, &[])).map(|_| ())
    }

    fn xid_range(client: &mut UnixStream) -> (u32, u32) {
        let record = reply(client, &request(ORDER, X_XC_MISC_MAJOR_OPCODE, 1, &[])).unwrap();
        (read_u32(ORDER, &record[8..12]), read_u32(ORDER, &record[12..16]))
    }

    fn xid_list(client: &mut UnixStream, count: u32) -> Vec<u32> {
        let record = reply(client, &request(ORDER, X_XC_MISC_MAJOR_OPCODE, 2, &[count])).unwrap();
        let mut ids = vec![0u8; read_u32(ORDER, &record[8..12]) as usize * 4];
        fill_from_socket(client, &mut ids);
        ids.as_chunks::<4>().0.iter().map(|id| read_u32(ORDER, id)).collect()
    }

    fn window(client: &mut UnixStream, id: u32) -> Result<(), u8> {
        client.write_all(&create_window_request(ORDER, id, 0, 0, 16, 16)).unwrap();
        accepted(client)
    }

    #[test]
    fn ids_from_xc_misc_are_unused_and_accepted() {
        with_service("misc-used", |path| {
            let (mut client, base) = connected(path, ORDER);
            window(&mut client, base).unwrap();
            window(&mut client, base + 2).unwrap();
            let (start, count) = xid_range(&mut client);
            assert_eq!((start, count), (base + 3, RANGE_SIZE - 3), "the longest unused run");
            assert_eq!(window(&mut client, start), Ok(()));
            assert_eq!(window(&mut client, start + count - 1), Ok(()));
            let ids = xid_list(&mut client, 3);
            assert_eq!(ids, [base + 1, base + 4, base + 5]);
            for id in ids {
                assert_eq!(window(&mut client, id), Ok(()));
            }
        });
    }

    #[test]
    fn asking_xc_misc_again_and_again_takes_no_other_clients_range() {
        with_service("misc-repeat", |path| {
            let (mut client, base) = connected(path, ORDER);
            for _ in 0..RANGES {
                assert_eq!(xid_range(&mut client), (base, RANGE_SIZE));
                assert_eq!(xid_list(&mut client, 1), [base]);
            }
            assert_eq!(base_or_refusal(path).map(|(_, base)| base), Some(base + RANGE_SIZE));
        });
    }

    #[test]
    fn a_range_is_given_out_again_after_its_client_left() {
        with_service("again", |path| {
            let (_stays, staying) = connected(path, ORDER);
            let bases = (0..RANGES + 100)
                .map(|_| base_or_refusal(path).expect("a range was free").1)
                .collect::<Vec<_>>();
            assert!(!bases.contains(&staying), "a connected client's range");
            let (unused, again) = bases.split_at(RANGES - 1);
            assert_eq!(unused.iter().collect::<BTreeSet<_>>().len(), RANGES - 1, "unused ranges first");
            let longest_free = again.iter().filter(|base| unused[..200].contains(base)).count();
            assert_eq!(longest_free, again.len(), "then those free longest");
        });
    }

    #[test]
    fn a_client_that_leaves_during_setup_gives_its_range_back() {
        with_service("setup", |path| {
            for _ in 0..RANGES + 50 {
                let mut client = connect_x_socket(path);
                client.write_all(&setup_request(ORDER, 11, 0, b"", b"")).unwrap();
            }
            std::thread::sleep(Duration::from_millis(500));
            assert!(base_or_refusal(path).is_some());
        });
    }

    #[test]
    fn a_kept_range_is_given_out_again_only_after_kill_client() {
        with_service("kept", |path| {
            let (mut killer, _) = connected(path, ORDER);
            let mut kept = Vec::new();
            while let Some((mut client, base)) = base_or_refusal(path) {
                client.write_all(&create_window_request(ORDER, base, 0, 0, 16, 16)).unwrap();
                client.write_all(&request(ORDER, 112, 1, &[])).unwrap();
                accepted(&mut client).unwrap();
                kept.push(base);
                assert!(kept.len() < RANGES, "a kept range was given out again");
            }
            assert_eq!(kept.len(), RANGES - 1, "every other range is kept");
            assert_eq!(accepted(&mut killer), Ok(()), "only the newcomer is refused");
            std::thread::sleep(Duration::from_millis(100));
            killer.write_all(&resource_request(ORDER, 113, kept[7])).unwrap();
            assert_eq!(accepted(&mut killer), Ok(()));
            let newcomer = base_or_refusal(path);
            assert_eq!(newcomer.as_ref().map(|(_, base)| *base), Some(kept[7]));
            assert!(base_or_refusal(path).is_none(), "and it was the only one");
        });
    }

    #[test]
    fn a_window_in_a_range_used_before_is_a_new_surface() {
        let draw = |client: &mut UnixStream, base: u32| {
            client.write_all(&create_window_request(ORDER, base, 0, 0, 16, 16)).unwrap();
            client.write_all(&map_window_request(ORDER, base)).unwrap();
            client.write_all(&create_gc_request(ORDER, base + 1, base)).unwrap();
            client.write_all(&poly_fill_rectangle_request(ORDER, base, base + 1, &[(0, 0, 16, 16)])).unwrap();
            accepted(client).unwrap();
        };
        let (index, surfaces) = with_service("surface", |path| {
            let (mut old, base) = connected(path, ORDER);
            // The highest generation in the range counts, not this id's own.
            draw(&mut old, base);
            for _ in 0..2 {
                window(&mut old, base + 9).unwrap();
                old.write_all(&resource_request(ORDER, 4, base + 9)).unwrap();
            }
            accepted(&mut old).unwrap();
            drop(old);
            let mut new = given_again(path, base);
            draw(&mut new, base);
            drop(new);
            std::thread::sleep(Duration::from_millis(300));
            base
        });
        let of = |set: &BTreeSet<SurfaceId>| {
            set.iter().filter(|surface| surface.index() == index).map(|surface| surface.generation()).collect::<Vec<_>>()
        };
        assert_eq!(of(&surfaces.drawn), [1, 3]);
        assert_eq!(of(&surfaces.removed), [1, 3]);
    }

    #[test]
    fn what_a_peer_left_on_an_old_window_does_not_reach_the_new_one() {
        with_service("peer", |path| {
            let (mut peer, _) = connected(path, ORDER);
            let (mut old, base) = connected(path, ORDER);
            window(&mut old, base).unwrap();
            old.write_all(&create_pixmap_request(ORDER, 24, base + 1, base, 32, 32)).unwrap();
            accepted(&mut old).unwrap();
            // ChangeSaveSet insert, a button grab, and PropertyChange.
            peer.write_all(&request(ORDER, 6, 0, &[base])).unwrap();
            peer.write_all(&grab_button_request(ORDER, base, 4, 1, 0)).unwrap();
            peer.write_all(&request(ORDER, 2, 0, &[base, 1 << 11, 1 << 22])).unwrap();
            accepted(&mut peer).unwrap();
            drop(old);
            let mut new = given_again(path, base);
            window(&mut new, base).unwrap();
            new.write_all(&create_pixmap_request(ORDER, 24, base + 1, base, 8, 8)).unwrap();
            accepted(&mut new).unwrap();
            let geometry = reply(&mut new, &resource_request(ORDER, 14, base + 1)).unwrap();
            assert_eq!(read_u16(ORDER, &geometry[16..18]), 8, "the new pixmap");
            // A second grab of one button is refused while the first stands.
            new.write_all(&grab_button_request(ORDER, base, 4, 1, 0)).unwrap();
            assert_eq!(accepted(&mut new), Ok(()), "the peer's grab is gone");
            new.write_all(&change_property_request(ORDER, XPropertyMode::Replace, base, 39, 31, 8, b"new")).unwrap();
            accepted(&mut new).unwrap();
            peer.write_all(&request(ORDER, 43, 0, &[])).unwrap();
            assert_eq!(read_x_record(&mut peer)[0], 1, "no PropertyNotify came first");
            drop(peer);
            std::thread::sleep(Duration::from_millis(200));
            let attributes = reply(&mut new, &resource_request(ORDER, 3, base)).unwrap();
            assert_eq!(attributes[26], 0, "still unmapped: the peer had saved the old window");
        });
    }
}
