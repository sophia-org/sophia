use super::*;

const BOUND: Duration = Duration::from_secs(2);

fn finished(thread: &std::thread::JoinHandle<Result<(), X11SetupSocketError>>) -> bool {
    let deadline = Instant::now() + BOUND;
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    thread.is_finished()
}

#[test]
fn empty_output_drain_stops_without_socket_activity() {
    let (socket, _peer) = UnixStream::pair().unwrap();
    let output = X11ClientOutput::shared(socket, 1);
    let mut drain = spawn_x11_output_drain(output, 1).unwrap();
    // Let the empty drain enter its untimed wait. The bound below also covers
    // a stop before that wait; neither interleaving may require socket data.
    std::thread::sleep(Duration::from_millis(20));
    drain.stop();
    let stopped = finished(drain.thread.as_ref().unwrap());
    drain.wake.notify(); // rescue a missing-stop-notify mutant before join
    drain.thread.take().unwrap().join().unwrap().unwrap();
    assert!(
        stopped,
        "an empty drain must observe stop without a timeout"
    );
}

#[test]
fn blocked_output_drain_stops_before_its_six_second_silence_deadline() {
    let (socket, _peer) = UnixStream::pair().unwrap();
    let output = X11ClientOutput::shared(socket, 2);
    output
        .lock()
        .unwrap()
        .admit(vec![0; 2 << 20], Vec::new())
        .unwrap();
    assert!(output.lock().unwrap().outstanding > 0);
    let mut drain = spawn_x11_output_drain(output, 2).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    drain.stop();
    let stopped = finished(drain.thread.as_ref().unwrap());
    drain.wake.notify();
    drain.thread.take().unwrap().join().unwrap().unwrap();
    assert!(stopped, "stop must interrupt socket-writability polling");
}

#[test]
fn protocol_writer_stops_while_the_route_producer_is_still_alive() {
    let client = AuthorityClientId::from_raw(41);
    let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(4).unwrap());
    let (_registration, channels) = broker.registry.register_client(client).unwrap();
    let (socket, _peer) = UnixStream::pair().unwrap();
    let writer = spawn_x11_protocol_event_writer(
        X11ClientOutput::shared(socket, client.raw()),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(X11WirePermission::open()),
        XByteOrder::LittleEndian,
        Arc::new(AtomicU16::new(0)),
        client,
        channels.protocol,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    writer.stop.store(true, Ordering::Release);
    writer.wake.as_ref().unwrap().notify();
    assert!(finished(&writer.thread));
    writer.thread.join().unwrap().unwrap();
}

#[test]
fn idle_frontend_accepts_a_connection_and_observes_notified_shutdown() {
    let path = private_service_socket("notified-public");
    let slot = sophia_wake::WakeSlot::default();
    let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(145))
        .unwrap()
        .with_service_wake(slot.clone());
    let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
    let (transactions, _receiver) = sync_channel(8);
    let (commands, inbox) = sync_channel(8);
    let commands = sophia_wake::SignalSender::new(commands, slot.clone());
    let worker = std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(config, transactions, broker, inbox)
    });
    assert!(waited_for(|| slot.attached()));
    let mut client = connect_private_client(&path);
    handshake(&mut client);
    commands
        .send(XServerFrontendServiceCommand::StopAndDisconnect)
        .unwrap();
    assert!(
        finished(&worker),
        "command wake must end an idle frontend wait"
    );
    worker.join().unwrap().unwrap();
    let _ = std::fs::remove_file(path);
}

#[test]
fn idle_frontend_observes_last_command_producer_disconnecting() {
    let path = private_service_socket("notified-disconnect");
    let slot = sophia_wake::WakeSlot::default();
    let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(146))
        .unwrap()
        .with_service_wake(slot.clone());
    let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
    let (transactions, _receiver) = sync_channel(8);
    let (commands, inbox) = sync_channel(8);
    let commands = sophia_wake::SignalSender::new(commands, slot.clone());
    let worker = std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(config, transactions, broker, inbox)
    });
    assert!(waited_for(|| slot.attached()));
    drop(commands);
    assert!(finished(&worker));
    worker.join().unwrap().unwrap();
    let _ = std::fs::remove_file(path);
}

/// A range destruction that fails part of the way ends the routed owner.
///
/// The failure is injected after the first of the departing client's two
/// windows is destroyed. Nothing can say what the runtime then holds, so the
/// owner is not allowed to go on serving it: the runner returns the error,
/// the other client's worker is shut down and collected, and the listener is
/// gone. Both ways a range is destroyed are driven: the client's own
/// disconnect, and KillClient on its retained range.
fn indeterminate_destruction_ends_the_routed_owner(tag: &str, namespace: u64, retained: bool) {
    use std::io::{Read, Write};
    let path = private_service_socket(tag);
    let slot = sophia_wake::WakeSlot::default();
    let namespace = NamespaceId::from_raw(namespace);
    let config = XServerFrontendConfig::new(&path, namespace)
        .unwrap()
        .with_service_wake(slot.clone());
    let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
    let registry = broker.registry.clone();
    let (transactions, _receiver) = sync_channel(64);
    let (_commands, inbox) = sync_channel(8);
    let worker = std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(config, transactions, broker, inbox)
    });
    assert!(waited_for(|| slot.attached()));
    let connected = || {
        let mut client = connect_private_client(&path);
        client
            .write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let mut prefix = [0u8; 8];
        client.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix[0], 1, "setup accepted");
        let mut rest = vec![0u8; usize::from(u16::from_le_bytes([prefix[6], prefix[7]])) * 4];
        client.read_exact(&mut rest).unwrap();
        let base = u32::from_le_bytes(rest[4..8].try_into().unwrap());
        (client, base)
    };
    let request = |opcode: u8, detail: u8, words: &[u32]| {
        let mut out = vec![opcode, detail];
        out.extend_from_slice(&(1 + words.len() as u16).to_le_bytes());
        for word in words {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out
    };
    let (mut departing, base) = connected();
    let (mut other, _) = connected();
    if retained {
        departing.write_all(&request(112, 1, &[])).unwrap();
    }
    for window in [base + 1, base + 2] {
        // parent, x|y, width|height, border|class, visual, value mask
        let words = [
            window,
            crate::X_SETUP_DEFAULT_ROOT,
            0,
            0x0010_0010,
            0x0001_0000,
            0,
            0,
        ];
        departing.write_all(&request(1, 24, &words)).unwrap();
    }
    departing.write_all(&request(43, 0, &[])).unwrap();
    let mut reply = [0u8; 32];
    departing.read_exact(&mut reply).unwrap();
    assert_eq!(reply[0], 1, "both windows were created: {reply:?}");
    let runtime = registry.runtime.get().unwrap().upgrade().unwrap();
    let exists = |window: u32| {
        runtime
            .lock()
            .unwrap()
            .validate_window_access(namespace, XResourceId::new(u64::from(window), 1))
            .is_ok()
    };
    assert!(exists(base + 1) && exists(base + 2));
    let fail_at_the_second_record = || {
        crate::runtime::FAIL_RANGE_RELEASE_AT
            .lock()
            .unwrap()
            .insert(namespace, 1);
    };
    if retained {
        // The range is kept after the client's route has gone and before its
        // window tree has: a kill sent on the route alone may find a client
        // that is still ending, and does nothing.
        let known = || !registry.window_parents.lock().unwrap().is_empty();
        assert!(known());
        drop(departing);
        assert!(waited_for(|| !known()));
        assert!(
            exists(base + 1) && exists(base + 2),
            "the range is retained"
        );
        fail_at_the_second_record();
        other.write_all(&request(113, 0, &[base + 1])).unwrap();
    } else {
        fail_at_the_second_record();
        drop(departing);
    }

    assert!(finished(&worker), "the runner must end, not serve on");
    let error = worker
        .join()
        .unwrap()
        .expect_err("the runner returns the failure");
    crate::runtime::FAIL_RANGE_RELEASE_AT
        .lock()
        .unwrap()
        .remove(&namespace);
    // A disconnect reports the release itself. A KillClient failed inside a
    // request that had already changed the runtime, and that request's
    // unpublished effects are what end the owner.
    let expected = if retained {
        "X11 dispatch ended with unpublished authority effects"
    } else {
        "failed to release X11 client resources"
    };
    assert!(error.to_string().contains(expected), "{error}");
    assert!(!error.client_disconnect && !error.client_failure && !error.service_shutdown);
    // Part of the way: the first window went and the second did not.
    assert!(!exists(base + 1) && exists(base + 2));
    // The other client's worker was shut down and collected with the owner.
    let mut rest = Vec::new();
    other.set_read_timeout(Some(BOUND)).unwrap();
    assert!(
        other.read_to_end(&mut rest).is_ok(),
        "the other client's connection is ended, not left open"
    );
    // And nothing listens for a new one: this owner serves no more.
    assert!(std::os::unix::net::UnixStream::connect(&path).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_disconnect_whose_destruction_fails_part_way_ends_the_routed_owner() {
    indeterminate_destruction_ends_the_routed_owner("partial-disconnect", 149, false);
}

#[test]
fn a_kill_of_a_retained_range_whose_destruction_fails_part_way_ends_the_routed_owner() {
    indeterminate_destruction_ends_the_routed_owner("partial-kill", 150, true);
}

/// The pointer does not move after the Session says where it is. What the
/// client then does to the cursor there, and each pointer grab it takes or
/// gives up, reaches the Session through the running service all the same.
#[test]
fn a_still_pointer_is_answered_through_the_service_as_its_cursor_and_grab_change() {
    use std::io::{Read, Write};
    let path = private_service_socket("still-cursor");
    let slot = sophia_wake::WakeSlot::default();
    let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(151))
        .unwrap()
        .with_service_wake(slot.clone());
    let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
    let registry = broker.registry.clone();
    let input = broker.routed_input_sender();
    let (transactions, receiver) = sync_channel(64);
    let (commands, inbox) = sync_channel(8);
    let commands = sophia_wake::SignalSender::new(commands, slot.clone());
    let worker = std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(config, transactions, broker, inbox)
    });
    assert!(waited_for(|| slot.attached()));
    let mut client = connect_private_client(&path);
    client
        .write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        .unwrap();
    let mut prefix = [0u8; 8];
    client.read_exact(&mut prefix).unwrap();
    assert_eq!(prefix[0], 1);
    let mut rest = vec![0u8; usize::from(u16::from_le_bytes([prefix[6], prefix[7]])) * 4];
    client.read_exact(&mut rest).unwrap();
    let base = u32::from_le_bytes(rest[4..8].try_into().unwrap());
    let request = |opcode: u8, detail: u8, words: &[u32]| {
        let mut out = vec![opcode, detail];
        out.extend_from_slice(&(1 + words.len() as u16).to_le_bytes());
        for word in words {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out
    };
    let (window, font, hand, other) = (base + 1, base + 2, base + 3, base + 4);
    let mut setup = request(
        1,
        24,
        &[
            window,
            crate::X_SETUP_DEFAULT_ROOT,
            0,
            0x0040_0040,
            0x0001_0000,
            0,
            0,
        ],
    );
    setup.extend(request(8, 0, &[window]));
    setup.extend(request(
        45,
        0,
        &[
            font,
            6,
            u32::from_le_bytes(*b"curs"),
            u32::from_le_bytes(*b"or\0\0"),
        ],
    ));
    for (cursor, glyph) in [(hand, 60u32), (other, 34)] {
        let words = [
            cursor,
            font,
            font,
            glyph | (glyph + 1) << 16,
            0,
            0xffff_0000,
            0xffff_ffff,
        ];
        setup.extend(request(94, 0, &words));
    }
    setup.extend(request(2, 0, &[window, 0x4000, hand]));
    client.write_all(&setup).unwrap();
    let replied = |client: &mut UnixStream, bytes: Vec<u8>| {
        client.write_all(&bytes).unwrap();
        let mut reply = [0u8; 32];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0], 1, "a reply, not an error: {reply:?}");
        reply[1]
    };
    replied(&mut client, request(43, 0, &[]));
    let surface = waited_for_value(|| {
        registry
            .surfaces
            .lock()
            .unwrap()
            .iter()
            .find(|(_, route)| route.window.local.raw() == u64::from(window))
            .map(|(surface, _)| *surface)
    })
    .expect("the window has a surface route");
    let shown = || loop {
        let batch: AuthorityObservedTransactionBatch =
            receiver.recv_timeout(BOUND).expect("a cursor answer");
        if let Some(cursor) = batch.pointer_cursor {
            break (
                cursor.context.generation,
                cursor.identity != 0,
                cursor.appearance,
            );
        }
    };
    use sophia_protocol::AuthorityCursorAppearance::{Named, Unresolved};
    let point = Point { x: 5.0, y: 5.0 };
    input
        .send(AuthorityRoutedInput {
            request: RoutedInputRequest {
                serial: 1,
                seat: SeatId::from_raw(1),
                device: DeviceId::from_raw(1),
                time_msec: 0,
                target_surface: surface,
                global_position: point,
                local_position: point,
                kind: InputEventKind::PointerMotion,
            },
            route_lease: None,
            delivery: None,
            mode: AuthorityRoutedInputMode::PointerCursorContext { generation: 7 },
            origin: AuthorityRoutedInputOrigin::Physical,
            seat_layout: None,
        })
        .unwrap();
    assert_eq!(shown(), (7, true, Named("hand2")));
    // No motion from here on.
    client
        .write_all(&request(2, 0, &[window, 0x4000, other]))
        .unwrap();
    assert_eq!(shown(), (7, true, Named("crosshair")));
    // A grab naming a cursor of its own: the Session's, not the crosshair.
    let grab = [window, 0x0101_0000, 0, hand, 0];
    assert_eq!(
        replied(&mut client, request(26, 0, &grab)),
        0,
        "GrabSuccess"
    );
    assert_eq!(shown(), (7, false, Unresolved));
    client.write_all(&request(27, 0, &[0])).unwrap();
    assert_eq!(shown(), (7, true, Named("crosshair")));

    commands
        .send(XServerFrontendServiceCommand::StopAndDisconnect)
        .unwrap();
    assert!(finished(&worker));
    worker.join().unwrap().unwrap();
    let _ = std::fs::remove_file(path);
}
