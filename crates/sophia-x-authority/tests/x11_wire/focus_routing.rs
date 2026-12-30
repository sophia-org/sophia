#[cfg(unix)]
#[test]
fn routed_focus_notifies_both_clients_across_repeated_transitions() {
    use std::io::Write;
    use std::num::NonZeroUsize;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    let socket_path = std::env::temp_dir().join(format!(
        "sophia-x11-focus-routing-test-{}-{}.sock",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (transaction_sender, transaction_receiver) =
        std::sync::mpsc::sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
    let (acknowledgement_sender, acknowledgement_receiver) = std::sync::mpsc::sync_channel(4);
    let broker = XServerFrontendRouteBroker::with_control_ack_sender(
        NonZeroUsize::new(4).unwrap(),
        acknowledgement_sender,
    );
    let control_sender = broker.control_sender();
    let (service_sender, service_receiver) = std::sync::mpsc::sync_channel(1);
    let config = XServerFrontendConfig::new(&socket_path, NamespaceId::from_raw(856))
        .unwrap()
        .with_private_present_request()
        .with_max_concurrent_clients(NonZeroUsize::new(2).unwrap());
    let server = thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(
            config,
            transaction_sender,
            broker,
            service_receiver,
        )
        .unwrap();
    });

    wait_for_socket(&socket_path);
    let mut first = connect_x_socket(&socket_path);
    first
        .write_all(&setup_request(XByteOrder::LittleEndian, 11, 0, b"", b""))
        .unwrap();
    read_setup_success(&mut first, XByteOrder::LittleEndian);
    let first_window = 0x0020_0a01;
    first
        .write_all(&create_window_request(
            XByteOrder::LittleEndian,
            first_window,
            0,
            0,
            320,
            240,
        ))
        .unwrap();
    first
        .write_all(&map_window_request(XByteOrder::LittleEndian, first_window))
        .unwrap();
    first
        .write_all(&change_window_event_mask_request(
            XByteOrder::LittleEndian,
            first_window,
            1 << 21,
        ))
        .unwrap();
    first
        .write_all(&xi_select_focus_request(
            XByteOrder::LittleEndian,
            first_window,
        ))
        .unwrap();
    first
        .write_all(&sophia_present_pixmap_request(
            XByteOrder::LittleEndian,
            first_window,
            0xa01,
            (0, 0, 16, 16),
            1,
            1,
        ))
        .unwrap();

    let mut second = connect_x_socket(&socket_path);
    second
        .write_all(&setup_request(XByteOrder::LittleEndian, 11, 0, b"", b""))
        .unwrap();
    read_setup_success(&mut second, XByteOrder::LittleEndian);
    let second_window = 0x0040_0a01;
    second
        .write_all(&create_window_request(
            XByteOrder::LittleEndian,
            second_window,
            0,
            0,
            320,
            240,
        ))
        .unwrap();
    second
        .write_all(&map_window_request(XByteOrder::LittleEndian, second_window))
        .unwrap();
    second
        .write_all(&change_window_event_mask_request(
            XByteOrder::LittleEndian,
            second_window,
            1 << 21,
        ))
        .unwrap();
    second
        .write_all(&sophia_present_pixmap_request(
            XByteOrder::LittleEndian,
            second_window,
            0xa02,
            (0, 0, 16, 16),
            1,
            1,
        ))
        .unwrap();

    let mut routes = Vec::new();
    while routes.len() < 2 {
        let batch = transaction_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
        if let (Some(client), Some(transaction)) = (batch.client, batch.transactions.first()) {
            routes.push((client, transaction.surface));
        }
    }
    routes.sort_by_key(|(client, _)| client.raw());

    let focus = |index: usize, transaction: u64| {
        let (client, surface) = routes[index];
        control_sender
            .send(AuthorityClientControlCommand {
                client,
                command: AuthorityControlCommand::FocusSurface {
                    transaction: TransactionId::from_raw(transaction),
                    surface,
                },
            })
            .unwrap();
        let acknowledgement = acknowledgement_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
        assert_eq!(acknowledgement.client, client);
        assert_eq!(
            acknowledgement.acknowledgement.outcome,
            AuthorityControlOutcome::Delivered
        );
    };

    focus(0, 100);
    assert_core_focus_event(&mut first, true, first_window, X_FOCUS_DETAIL_ANCESTOR);
    assert_xi_focus_event(&mut first, true, first_window, X_FOCUS_DETAIL_ANCESTOR);
    focus(0, 101);
    first.write_all(&[43, 0, 1, 0]).unwrap();
    assert_eq!(read_x_record(&mut first)[0], 1);

    control_sender
        .send(AuthorityClientControlCommand {
            client: routes[1].0,
            command: AuthorityControlCommand::FocusSurface {
                transaction: TransactionId::from_raw(102),
                surface: routes[1].1,
            },
        })
        .unwrap();
    assert_core_focus_event(&mut first, false, first_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_xi_focus_event(&mut first, false, first_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_core_focus_event(&mut second, true, second_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_eq!(
        acknowledgement_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .acknowledgement
            .outcome,
        AuthorityControlOutcome::Delivered
    );

    second
        .write_all(&xi_select_focus_request(
            XByteOrder::LittleEndian,
            second_window,
        ))
        .unwrap();
    second.write_all(&[43, 0, 1, 0]).unwrap();
    assert_eq!(read_x_record(&mut second)[0], 1);

    control_sender
        .send(AuthorityClientControlCommand {
            client: routes[0].0,
            command: AuthorityControlCommand::FocusSurface {
                transaction: TransactionId::from_raw(103),
                surface: routes[0].1,
            },
        })
        .unwrap();
    assert_core_focus_event(&mut second, false, second_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_xi_focus_event(&mut second, false, second_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_core_focus_event(&mut first, true, first_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_xi_focus_event(&mut first, true, first_window, X_FOCUS_DETAIL_NONLINEAR);
    assert_eq!(
        acknowledgement_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .acknowledgement
            .outcome,
        AuthorityControlOutcome::Delivered
    );

    drop(first);
    drop(second);
    service_sender
        .send(XServerFrontendServiceCommand::StopAccepting)
        .unwrap();
    drop(service_sender);
    drop(control_sender);
    server.join().unwrap();
    std::fs::remove_file(&socket_path).unwrap();
}

#[cfg(unix)]
/// `detail` says which shape of transition this event belongs to, because
/// the protocol's detail is not a constant: a move between two toplevels is
/// NotifyNonlinear, while a move from the root into one of its children is
/// NotifyAncestor on the way in and NotifyInferior on the way out.
fn assert_core_focus_event(
    stream: &mut std::os::unix::net::UnixStream,
    focused: bool,
    window: u32,
    detail: u8,
) {
    let event = read_x_record(stream);
    assert_eq!(event[0], if focused { 9 } else { 10 });
    assert_eq!(event[1], detail);
    assert_eq!(
        read_u32(XByteOrder::LittleEndian, &event[4..8]),
        window
    );
    assert_eq!(event[8], 0);
}

#[cfg(unix)]
fn assert_xi_focus_event(
    stream: &mut std::os::unix::net::UnixStream,
    focused: bool,
    window: u32,
    detail: u8,
) {
    let mut event = vec![0; 32];
    fill_from_socket(stream, &mut event);
    assert_eq!(event[0], 35);
    assert_eq!(event[1], X_INPUT_MAJOR_OPCODE);
    let body_len = usize::try_from(read_u32(XByteOrder::LittleEndian, &event[4..8])).unwrap() * 4;
    event.resize(32 + body_len, 0);
    fill_from_socket(stream, &mut event[32..]);
    assert_eq!(read_u16(XByteOrder::LittleEndian, &event[8..10]), if focused { 9 } else { 10 });
    assert_eq!(read_u16(XByteOrder::LittleEndian, &event[10..12]), 3);
    assert_ne!(read_u32(XByteOrder::LittleEndian, &event[12..16]), 0);
    assert_eq!(read_u16(XByteOrder::LittleEndian, &event[16..18]), 3);
    assert_eq!(event[18], 0);
    assert_eq!(event[19], detail);
    assert_eq!(read_u32(XByteOrder::LittleEndian, &event[24..28]), window);
    assert_eq!(event[48], 1);
    assert_eq!(event[49], 1);
    assert_eq!(read_u16(XByteOrder::LittleEndian, &event[50..52]), 1);
}

#[cfg(unix)]
fn xi_select_focus_request(byte_order: XByteOrder, window: u32) -> Vec<u8> {
    let mut request = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_SELECT_EVENTS_MINOR_OPCODE];
    push_u16(&mut request, byte_order, 5);
    push_u32(&mut request, byte_order, window);
    push_u16(&mut request, byte_order, 1);
    push_u16(&mut request, byte_order, 0);
    push_u16(&mut request, byte_order, 3);
    push_u16(&mut request, byte_order, 1);
    push_u32(&mut request, byte_order, (1 << 9) | (1 << 10));
    request
}

/// A program that is not told of its focus drops its keys, as winit does. The
/// namespace of the other window makes no difference to what it is told, and
/// it learns nothing of that window.
#[cfg(unix)]
mod focus_between_namespaces {
    use super::active_window_socket::{active_window, intern};
    use super::xtest_admission_socket::{XtestClient, XtestFixture};
    use super::*;
    use std::io::Write;

    /// The focus events up to the reply of a GetInputFocus sent once `awaited`
    /// of them are here: the core code or the XI2 event plus 100, and the
    /// window. Session's acknowledgement is for the window that gains the focus.
    /// The one that loses it is told through its own queue, maybe later.
    fn focus(client: &mut XtestClient, awaited: usize) -> (Vec<(u16, u32)>, u32) {
        let mut events = Vec::new();
        let mut asked = false;
        loop {
            if !asked && events.len() >= awaited {
                client.stream.write_all(&[43, 0, 1, 0]).unwrap();
                asked = true;
            }
            let record = read_x_reply(&mut client.stream, client.order);
            let long = |at: usize| read_u32(client.order, &record[at..at + 4]);
            match record[0] & 0x7f {
                1 => return (events, long(8)),
                35 => events.push((100 + read_u16(client.order, &record[8..10]), long(24))),
                code => events.push((code.into(), long(4))),
            }
        }
    }

    fn told_in(window: u32) -> Vec<(u16, u32)> {
        vec![(9, window), (109, window)]
    }

    fn told_out(window: u32) -> Vec<(u16, u32)> {
        vec![(10, window), (110, window)]
    }

    /// A client's window with core and XI2 focus events.
    fn window(fixture: &mut XtestFixture, client: &mut XtestClient) -> (u32, SurfaceId) {
        let (window, surface) = fixture.surface(client);
        client.stream.write_all(&xi_select_focus_request(client.order, window)).unwrap();
        client.barrier();
        (window, surface)
    }

    #[test]
    fn a_window_is_told_once_when_the_focus_goes_and_when_it_comes_back() {
        for apart in [false, true] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let (mut one, mut two) = (fixture.connect(), fixture.connect());
            let (a, a_surface) = window(&mut fixture, &mut one);
            let (b, b_surface) = window(&mut fixture, &mut two);
            fixture.focus(a_surface);
            assert_eq!(focus(&mut one, 2), (told_in(a), a));
            for turn in 0..2 {
                fixture.focus(b_surface);
                let (events, holder) = focus(&mut one, 2);
                assert_eq!(events, told_out(a), "apart {apart}, turn {turn}");
                assert_eq!(holder, if apart { a } else { b }, "nothing of another namespace");
                assert_eq!(focus(&mut two, 2), (told_in(b), b), "apart {apart}, turn {turn}");
                fixture.focus(a_surface);
                assert_eq!(focus(&mut one, 2), (told_in(a), a), "apart {apart}, turn {turn}");
                assert_eq!(focus(&mut two, 2).0, told_out(b), "apart {apart}, turn {turn}");
            }
        }
    }

    #[test]
    fn a_window_is_told_when_the_focus_comes_back_from_nowhere() {
        for apart in [false, true] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let (mut one, mut two) = (fixture.connect(), fixture.connect());
            let (a, a_surface) = window(&mut fixture, &mut one);
            let (b, b_surface) = window(&mut fixture, &mut two);
            fixture.focus(a_surface);
            assert_eq!(focus(&mut one, 2).0, told_in(a));
            fixture.clear_focus(a_surface);
            assert_eq!(focus(&mut one, 2), (told_out(a), X_SETUP_DEFAULT_ROOT));
            fixture.focus(a_surface);
            assert_eq!(focus(&mut one, 2), (told_in(a), a));
            // The other client's window has it when it goes.
            fixture.focus(b_surface);
            assert_eq!(focus(&mut two, 2).0, told_in(b));
            fixture.clear_focus(b_surface);
            assert_eq!(focus(&mut two, 2).0, told_out(b));
            assert_eq!(focus(&mut one, 2).0, told_out(a));
            fixture.focus(a_surface);
            assert_eq!(focus(&mut one, 2), (told_in(a), a), "apart {apart}");
        }
    }

    #[test]
    fn the_window_that_lost_the_focus_is_not_told_again_when_a_sibling_gets_it() {
        for apart in [false, true] {
            let mut fixture = XtestFixture::second_client_apart(apart);
            let (mut one, mut two) = (fixture.connect(), fixture.connect());
            let (a, a_surface) = window(&mut fixture, &mut one);
            let (sibling, sibling_surface) = window(&mut fixture, &mut one);
            let (_, b_surface) = window(&mut fixture, &mut two);
            fixture.focus(a_surface);
            fixture.focus(b_surface);
            focus(&mut one, 4);
            fixture.focus(sibling_surface);
            assert_eq!(focus(&mut one, 2), (told_in(sibling), sibling), "apart {apart}, not {a}");
        }
    }

    #[test]
    fn each_root_names_only_a_window_of_its_own_namespace() {
        let mut fixture = XtestFixture::second_client_apart(true);
        let (mut one, mut two) = (fixture.connect(), fixture.connect());
        let (a, a_surface) = fixture.focused_surface(&mut one);
        let (b, b_surface) = fixture.surface(&mut two);
        let property = [&mut one, &mut two].map(|client| intern(client, "_NET_ACTIVE_WINDOW"));
        assert_eq!(active_window(&mut two, property[1]), Some(0));
        fixture.focus(b_surface);
        focus(&mut one, 1);
        focus(&mut two, 1);
        // The first keeps its own last window: that another has it is not said.
        assert_eq!(active_window(&mut one, property[0]), Some(a));
        assert_eq!(active_window(&mut two, property[1]), Some(b));
        fixture.focus(a_surface);
        focus(&mut one, 1);
        focus(&mut two, 1);
        assert_eq!(active_window(&mut one, property[0]), Some(a));
        assert_eq!(active_window(&mut two, property[1]), Some(b));
        fixture.clear_focus(a_surface);
        focus(&mut one, 1);
        assert_eq!(active_window(&mut one, property[0]), Some(0));
        assert_eq!(active_window(&mut two, property[1]), Some(b));
    }
}
