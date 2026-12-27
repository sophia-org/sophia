// KillClient, SetCloseDownMode and ChangeSaveSet over real sockets, on the
// routed service where more than one client lives.
//
// WHAT THESE PROVE. KillClient by a peer's window id ends that peer (its
// socket reads EOF, its window answers BadWindow to a third client) while
// the killer's round trip completes, and an id nobody holds is BadValue. A
// client that set RetainPermanent leaves its window answering after it
// departs, until a KillClient names it; RetainTemporary is freed by
// KillClient AllTemporary. A window-manager-like client that reparents a
// peer's window under its frame and saves it departs, and the peer's window
// is back under the root and mapped, with UnmapNotify, ReparentNotify and
// MapNotify to whoever selected on it. Before t166 all three were
// BadRequest, and a desktop without KillClient cannot force a window closed.

#[cfg(unix)]
mod client_lifetime {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const BAD_VALUE: u8 = 2;
    const BAD_WINDOW: u8 = 3;
    const BAD_MATCH: u8 = 8;
    const UNMAP_NOTIFY: u8 = 18;
    const MAP_NOTIFY: u8 = 19;
    const REPARENT_NOTIFY: u8 = 21;

    fn routed_service(name: &str, clients: usize) -> (std::path::PathBuf, thread::JoinHandle<Result<(), X11SetupSocketError>>) {
        let socket_path = std::env::temp_dir().join(format!(
            "sophia-x-lifetime-{name}-{}-{}.sock",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let namespace = NamespaceContext::new(
            NamespaceId::from_raw(1366),
            NamespaceProfile::ClassicShared,
            NamespaceCapabilities::NONE,
        )
        .unwrap();
        let policy = Arc::new(TestXAdmissionPolicy::new(namespace, false));
        let config = XServerFrontendConfig::new_with_namespace_context(&socket_path, namespace)
            .unwrap()
            .with_admission_policy(policy)
            .with_max_concurrent_clients(std::num::NonZeroUsize::new(4).unwrap());
        let broker = XServerFrontendRouteBroker::new(std::num::NonZeroUsize::new(8).unwrap());
        let server = thread::spawn(move || -> Result<(), X11SetupSocketError> {
            let mut frontend = XServerFrontend::bind(config).unwrap();
            for _ in 0..clients {
                frontend.serve_next_concurrently_routed(&broker)?;
            }
            frontend.wait_for_clients()
        });
        wait_for_socket(&socket_path);
        (socket_path, server)
    }

    pub(super) fn connected(socket_path: &std::path::Path, byte_order: XByteOrder) -> (std::os::unix::net::UnixStream, u32) {
        let mut client = connect_x_socket(socket_path);
        client
            .write_all(&setup_request(byte_order, 11, 0, b"", b""))
            .unwrap();
        let base = read_setup_resource_id_base(&mut client, byte_order);
        client
            .set_read_timeout(Some(X_RECORD_READ_TIMEOUT))
            .unwrap();
        (client, base)
    }

    pub(super) fn request(byte_order: XByteOrder, opcode: u8, detail: u8, words: &[u32]) -> Vec<u8> {
        let mut out = vec![opcode, detail];
        push_u16(&mut out, byte_order, 1 + words.len() as u16);
        for word in words {
            push_u32(&mut out, byte_order, *word);
        }
        out
    }

    pub(super) fn get_input_focus(byte_order: XByteOrder) -> Vec<u8> {
        request(byte_order, 43, 0, &[])
    }

    fn reads_eof(client: &mut std::os::unix::net::UnixStream) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut buffer = [0u8; 4096];
        loop {
            assert!(std::time::Instant::now() < deadline, "the peer was never ended");
            match client.read(&mut buffer) {
                Ok(0) => return true,
                Ok(_) => continue,
                Err(error) if matches!(error.kind(), std::io::ErrorKind::ConnectionReset) => return true,
                Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
                Err(error) => panic!("reading the ended peer: {error}"),
            }
        }
    }

    /// GetWindowAttributes: a reply, or the error's code.
    fn attributes(byte_order: XByteOrder, client: &mut std::os::unix::net::UnixStream, window: u32) -> Result<(), u8> {
        client.write_all(&resource_request(byte_order, 3, window)).unwrap();
        let record = read_x_record(client);
        match record[0] {
            1 => {
                let mut rest = [0u8; 12];
                fill_from_socket(client, &mut rest);
                Ok(())
            }
            0 => Err(record[1]),
            other => panic!("{byte_order:?}: unexpected record {other} for GetWindowAttributes"),
        }
    }

    #[test]
    fn kill_client_ends_the_owner_and_names_an_id_nobody_holds() {
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("kill", 3);
            let (mut victim, victim_base) = connected(&socket_path, byte_order);
            let (mut killer, _) = connected(&socket_path, byte_order);
            let (mut witness, _) = connected(&socket_path, byte_order);
            let window = victim_base + 1;
            victim.write_all(&create_window_request(byte_order, window, 0, 0, 32, 32)).unwrap();
            victim.write_all(&map_window_request(byte_order, window)).unwrap();
            victim.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut victim)[0] == 1 {
                    break;
                }
            }
            assert_eq!(attributes(byte_order, &mut witness, window), Ok(()), "{byte_order:?}: the window exists");
            // An id nobody holds is BadValue carrying it.
            killer.write_all(&request(byte_order, 113, 0, &[0x7ff0_0001])).unwrap();
            let record = read_x_record(&mut killer);
            assert_eq!((record[0], record[1], record[10]), (0, BAD_VALUE, 113), "{byte_order:?}: {record:?}");
            assert_eq!(read_u32(byte_order, &record[4..8]), 0x7ff0_0001);
            // The victim's window names the victim: it is ended, and the
            // killer's round trip completes.
            killer.write_all(&request(byte_order, 113, 0, &[window])).unwrap();
            killer.write_all(&get_input_focus(byte_order)).unwrap();
            let record = read_x_record(&mut killer);
            assert_eq!(record[0], 1, "{byte_order:?}: the killer is served: {record:?}");
            assert!(reads_eof(&mut victim), "{byte_order:?}: the victim reads EOF");
            let gone = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                match attributes(byte_order, &mut witness, window) {
                    Err(code) => {
                        assert_eq!(code, BAD_WINDOW, "{byte_order:?}: the victim's window is gone");
                        break;
                    }
                    Ok(()) => {
                        assert!(std::time::Instant::now() < gone, "{byte_order:?}: the victim's window outlived it");
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            }
            drop(victim);
            drop(killer);
            drop(witness);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }

    /// KillClient of `named`, until `window` is gone. A client that is still
    /// leaving cannot be told from one that has left, and what it retains is
    /// freed only after it has.
    fn kill_until_gone(byte_order: XByteOrder, witness: &mut std::os::unix::net::UnixStream, named: u32, window: u32) {
        let deadline = std::time::Instant::now() + X_RECORD_READ_TIMEOUT;
        loop {
            witness.write_all(&request(byte_order, 113, 0, &[named])).unwrap();
            witness.write_all(&get_input_focus(byte_order)).unwrap();
            // Between the two it is held by nobody, which is BadValue.
            let record = read_x_record(witness);
            if record[0] == 0 {
                assert_eq!((record[1], record[10]), (BAD_VALUE, 113), "{byte_order:?}: {record:?}");
                assert_eq!(read_x_record(witness)[0], 1);
            }
            if attributes(byte_order, witness, window) == Err(BAD_WINDOW) {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "{byte_order:?}: {window:#x} was never freed");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_retained_range_outlives_its_client_until_killed() {
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("retain", 3);
            let (mut permanent, permanent_base) = connected(&socket_path, byte_order);
            let (mut temporary, temporary_base) = connected(&socket_path, byte_order);
            let (mut witness, _) = connected(&socket_path, byte_order);
            let kept = permanent_base + 1;
            let fleeting = temporary_base + 1;
            // Mode 3 is BadValue; then RetainPermanent and RetainTemporary.
            permanent.write_all(&request(byte_order, 112, 3, &[])).unwrap();
            let record = read_x_record(&mut permanent);
            assert_eq!((record[0], record[1], record[10]), (0, BAD_VALUE, 112), "{byte_order:?}: {record:?}");
            permanent.write_all(&request(byte_order, 112, 1, &[])).unwrap();
            permanent.write_all(&create_window_request(byte_order, kept, 0, 0, 32, 32)).unwrap();
            permanent.write_all(&get_input_focus(byte_order)).unwrap();
            assert_eq!(read_x_record(&mut permanent)[0], 1);
            temporary.write_all(&request(byte_order, 112, 2, &[])).unwrap();
            temporary.write_all(&create_window_request(byte_order, fleeting, 0, 0, 32, 32)).unwrap();
            temporary.write_all(&get_input_focus(byte_order)).unwrap();
            assert_eq!(read_x_record(&mut temporary)[0], 1);
            drop(permanent);
            drop(temporary);
            // Both windows answer after their clients departed.
            std::thread::sleep(Duration::from_millis(200));
            assert_eq!(attributes(byte_order, &mut witness, kept), Ok(()), "{byte_order:?}: the permanent window is retained");
            assert_eq!(attributes(byte_order, &mut witness, fleeting), Ok(()), "{byte_order:?}: the temporary window is retained");
            // AllTemporary frees the temporary range only.
            kill_until_gone(byte_order, &mut witness, 0, fleeting);
            assert_eq!(attributes(byte_order, &mut witness, kept), Ok(()), "{byte_order:?}: the permanent one stays");
            // Naming a resource in the permanent range frees it.
            kill_until_gone(byte_order, &mut witness, kept, kept);
            drop(witness);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }

    /// A watcher that departed before the window's owner does not fail the
    /// owner's teardown: the DestroyNotify it was owed goes to a recipient
    /// that has gone, or is going, and the service carries on (t090).
    #[test]
    fn a_departed_watcher_does_not_fail_the_owners_teardown() {
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("departed-watcher", 3);
            let (mut owner, owner_base) = connected(&socket_path, byte_order);
            let window = owner_base + 1;
            owner.write_all(&create_window_request(byte_order, window, 0, 0, 40, 40)).unwrap();
            owner.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut owner)[0] == 1 {
                    break;
                }
            }
            let (mut watcher, _) = connected(&socket_path, byte_order);
            watcher.write_all(&change_window_event_mask_request(byte_order, window, 1 << 17)).unwrap();
            watcher.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut watcher)[0] == 1 {
                    break;
                }
            }
            drop(watcher);
            drop(owner);
            // The owner's teardown runs on its own thread: wait for the
            // window to be gone rather than assume it already is.
            let (mut newcomer, _) = connected(&socket_path, byte_order);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                match attributes(byte_order, &mut newcomer, window) {
                    Err(BAD_WINDOW) => break,
                    other => assert!(
                        std::time::Instant::now() < deadline,
                        "{byte_order:?}: the window outlived its owner: {other:?}"
                    ),
                }
                thread::sleep(Duration::from_millis(20));
            }
            drop(newcomer);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }

    #[test]
    fn a_departing_managers_save_set_returns_a_peers_window_to_the_root_mapped() {
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("saveset", 2);
            let (mut manager, manager_base) = connected(&socket_path, byte_order);
            let (mut peer, peer_base) = connected(&socket_path, byte_order);
            let frame = manager_base + 1;
            let window = peer_base + 1;
            manager.write_all(&create_window_request(byte_order, frame, 0, 0, 100, 100)).unwrap();
            manager.write_all(&map_window_request(byte_order, frame)).unwrap();
            manager.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut manager)[0] == 1 {
                    break;
                }
            }
            // The peer's window, selecting StructureNotify, reparented into
            // the frame by the manager and mapped.
            peer.write_all(&create_window_request(byte_order, window, 0, 0, 40, 40)).unwrap();
            peer.write_all(&change_window_event_mask_request(byte_order, window, 1 << 17)).unwrap();
            peer.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut peer)[0] == 1 {
                    break;
                }
            }
            manager.write_all(&request(byte_order, 7, 0, &[window, frame, 0])).unwrap();
            manager.write_all(&map_window_request(byte_order, window)).unwrap();
            // Refusals first: the manager's own frame is BadMatch, an unknown
            // window BadWindow, mode 2 BadValue.
            manager.write_all(&request(byte_order, 6, 0, &[frame])).unwrap();
            let record = read_x_record(&mut manager);
            assert_eq!((record[0], record[1], record[10]), (0, BAD_MATCH, 6), "{byte_order:?}: {record:?}");
            manager.write_all(&request(byte_order, 6, 0, &[0x7ff0_0001])).unwrap();
            let record = read_x_record(&mut manager);
            assert_eq!((record[0], record[1], record[10]), (0, BAD_WINDOW, 6), "{byte_order:?}: {record:?}");
            manager.write_all(&request(byte_order, 6, 2, &[window])).unwrap();
            let record = read_x_record(&mut manager);
            assert_eq!((record[0], record[1], record[10]), (0, BAD_VALUE, 6), "{byte_order:?}: {record:?}");
            // Saved, then the manager departs.
            manager.write_all(&request(byte_order, 6, 0, &[window])).unwrap();
            manager.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut manager)[0] == 1 {
                    break;
                }
            }
            // The peer is owed the MapNotify of its window inside the frame.
            // A routed event is queued behind the peer's own writer, so a
            // round trip does not drain it: wait for the notice itself, or
            // it lands among the save-set events below.
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                assert!(std::time::Instant::now() < deadline, "{byte_order:?}: the map inside the frame was never reported");
                if read_x_record(&mut peer)[0] & 0x7f == MAP_NOTIFY {
                    break;
                }
            }
            drop(manager);
            // Unmap, reparent to the root, map: in that order, to the peer.
            let mut seen = Vec::new();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while seen.len() < 3 {
                assert!(std::time::Instant::now() < deadline, "{byte_order:?}: save-set events never came: {seen:?}");
                let record = read_x_record(&mut peer);
                if record[0] >= 2 {
                    seen.push(record);
                }
            }
            let kinds = seen.iter().map(|e| e[0] & 0x7f).collect::<Vec<_>>();
            assert_eq!(kinds, vec![UNMAP_NOTIFY, REPARENT_NOTIFY, MAP_NOTIFY], "{byte_order:?}: {seen:?}");
            assert_eq!(read_u32(byte_order, &seen[1][12..16]), X_SETUP_DEFAULT_ROOT, "{byte_order:?}: back under the root");
            peer.write_all(&resource_request(byte_order, 15, window)).unwrap();
            let reply = read_x_reply(&mut peer, byte_order);
            assert_eq!(read_u32(byte_order, &reply[12..16]), X_SETUP_DEFAULT_ROOT, "{byte_order:?}: QueryTree agrees");
            assert_eq!(attributes(byte_order, &mut peer, window), Ok(()), "{byte_order:?}: the window lives");
            drop(peer);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }

    /// "When the owner's client terminates ... the selection reverts to
    /// having no owner." A client that took PRIMARY and departed leaves the
    /// selection unowned for whoever asks next, and that holds when the
    /// window it named is another client's and survives it: ownership is
    /// the requester's, not the window's (XTS Xlib5 XSetSelectionOwner 6,
    /// which takes the selection from a second connection with the first
    /// connection's window; t226). Red before the fix on the second
    /// window: the departure cleared only ownerships held by the departing
    /// client's own windows.
    #[test]
    fn a_selection_reverts_to_no_owner_when_its_owners_client_departs() {
        for (byte_order, peers_window) in [
            (XByteOrder::LittleEndian, false),
            (XByteOrder::BigEndian, false),
            (XByteOrder::LittleEndian, true),
            (XByteOrder::BigEndian, true),
        ] {
            let (socket_path, server) = routed_service("selection-departs", 2);
            let (mut owner, owner_base) = connected(&socket_path, byte_order);
            let (mut peer, peer_base) = connected(&socket_path, byte_order);
            let window = if peers_window { peer_base + 1 } else { owner_base + 1 };
            if peers_window {
                peer.write_all(&create_window_request(byte_order, window, 0, 0, 40, 40)).unwrap();
                peer.write_all(&get_input_focus(byte_order)).unwrap();
                loop {
                    if read_x_record(&mut peer)[0] == 1 {
                        break;
                    }
                }
            } else {
                owner.write_all(&create_window_request(byte_order, window, 0, 0, 40, 40)).unwrap();
            }
            owner.write_all(&set_selection_owner_request(byte_order, window, X_ATOM_PRIMARY, 0)).unwrap();
            owner.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut owner)[0] == 1 {
                    break;
                }
            }
            peer.write_all(&resource_request(byte_order, 23, X_ATOM_PRIMARY)).unwrap();
            let reply = read_x_reply(&mut peer, byte_order);
            assert_eq!(read_u32(byte_order, &reply[8..12]), window, "{byte_order:?}: owned while the owner lives");
            let departed = std::time::Instant::now();
            drop(owner);
            let deadline = departed + Duration::from_secs(10);
            loop {
                peer.write_all(&resource_request(byte_order, 23, X_ATOM_PRIMARY)).unwrap();
                let reply = read_x_reply(&mut peer, byte_order);
                let holder = read_u32(byte_order, &reply[8..12]);
                if holder == 0 {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "{byte_order:?} peers_window={peers_window}: the selection still names {holder:#x} after its taker departed"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(departed.elapsed() < Duration::from_secs(2), "{byte_order:?}: cleared within a departure, not a timeout: {:?}", departed.elapsed());
            drop(peer);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }

    /// Save-set processing maps a saved window that is unmapped, "even if it
    /// was not an inferior of a window created by the client": a peer's
    /// unmapped window under the root, saved by a manager that departs, is
    /// mapped and its StructureNotify selector told. Red before the fix: the
    /// walk skipped a window it had no reason to reparent, and mapped again
    /// only what had been mapped (XTS Xlib11 MapNotify 1).
    #[test]
    fn a_departing_managers_save_set_maps_a_peers_unmapped_window() {
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("saveset-map", 2);
            let (mut manager, _manager_base) = connected(&socket_path, byte_order);
            let (mut peer, peer_base) = connected(&socket_path, byte_order);
            let window = peer_base + 1;
            peer.write_all(&create_window_request(byte_order, window, 0, 0, 40, 40)).unwrap();
            peer.write_all(&change_window_event_mask_request(byte_order, window, 1 << 17)).unwrap();
            peer.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut peer)[0] == 1 {
                    break;
                }
            }
            manager.write_all(&request(byte_order, 6, 0, &[window])).unwrap();
            manager.write_all(&get_input_focus(byte_order)).unwrap();
            loop {
                if read_x_record(&mut manager)[0] == 1 {
                    break;
                }
            }
            drop(manager);
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            let record = loop {
                assert!(std::time::Instant::now() < deadline, "{byte_order:?}: the save-set map was never reported");
                let record = read_x_record(&mut peer);
                if record[0] >= 2 {
                    break record;
                }
            };
            assert_eq!(record[0] & 0x7f, MAP_NOTIFY, "{byte_order:?}: mapped, and not reparented first: {record:?}");
            assert_eq!(read_u32(byte_order, &record[8..12]), window, "{byte_order:?}: the saved window");
            peer.write_all(&resource_request(byte_order, 3, window)).unwrap();
            let reply = read_x_reply(&mut peer, byte_order);
            assert_eq!(reply[26], 2, "{byte_order:?}: GetWindowAttributes reports IsViewable");
            drop(peer);
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }
}
