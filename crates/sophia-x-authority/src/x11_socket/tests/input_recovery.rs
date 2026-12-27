#![cfg(all(test, unix))]
use super::*;
use sophia_protocol::{DeviceId, Point, RoutedInputRequest};

pub(super) fn route(id: u64, surface: SurfaceId) -> AuthorityRoutedInput {
    AuthorityRoutedInput {
        request: RoutedInputRequest {
            serial: id,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: 0,
            target_surface: surface,
            global_position: Point::default(),
            local_position: Point::default(),
            kind: InputEventKind::Key {
                keycode: 30,
                pressed: false,
            },
        },
        route_lease: None,
        delivery: Some(AuthorityInputDeliveryId::from_raw(id)),
        mode: AuthorityRoutedInputMode::Deliver,
        origin: AuthorityRoutedInputOrigin::Physical,
        seat_layout: None,
    }
}

fn ledger(capacity: usize) -> (InputRecovery, Receiver<AuthorityClientInputDelivery>) {
    let (sender, receiver) = channel();
    (
        InputRecovery::new(capacity, Some(sender), Arc::default()),
        receiver,
    )
}

#[test]
fn input_recovery_keeps_absolute_deadline_and_five_second_startup_grace() {
    let (recovery, receipts) = ledger(3);
    let now = Instant::now();
    let client = AuthorityClientId::from_raw(1);
    let old = route(1, SurfaceId::new(11, 3));
    recovery.register(client, None).unwrap();
    assert!(recovery.admit(&old, 7, now));
    recovery.bind(old.delivery, client).unwrap();
    assert!(
        recovery
            .recover(now + Duration::from_millis(5999), false)
            .unwrap()
            .is_empty()
    );
    assert!(recovery.admit(
        &route(2, old.request.target_surface),
        7,
        now + Duration::from_secs(5)
    ));
    let expired = recovery
        .recover(now + Duration::from_secs(6), false)
        .unwrap();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].surface, SurfaceId::new(11, 3));
    let receipt = receipts.try_recv().unwrap();
    assert_eq!(receipt.outcome, AuthorityInputDeliveryOutcome::TimedOut);
    assert!(recovery.observe(receipt));
    assert!(!recovery.observe(receipt));
    recovery
        .finish(client, old.delivery, AuthorityInputDeliveryOutcome::Flushed)
        .unwrap();
    assert!(receipts.try_recv().is_err());
}

#[test]
fn input_recovery_cancel_before_routing_cannot_resurrect_or_release_capacity_early() {
    let (recovery, receipts) = ledger(1);
    let now = Instant::now();
    let old = route(1, SurfaceId::new(11, 3));
    assert!(recovery.admit(&old, 1, now));
    recovery.recover(now, true).unwrap();
    let receipt = receipts.try_recv().unwrap();
    assert_eq!(receipt.outcome, AuthorityInputDeliveryOutcome::EpochRevoked);
    assert!(recovery.observe(receipt));
    assert!(!recovery.admit(&route(2, old.request.target_surface), 2, now));
    assert!(!recovery.begin_routing(old.delivery));
    assert!(recovery.admit(&route(2, old.request.target_surface), 2, now));
}

#[test]
fn input_recovery_wrong_client_duplicate_and_late_receipts_cannot_settle() {
    let (recovery, receipts) = ledger(2);
    let client = AuthorityClientId::from_raw(1);
    let request = route(1, SurfaceId::new(11, 3));
    recovery.register(client, None).unwrap();
    assert!(recovery.admit(&request, 1, Instant::now()));
    recovery.bind(request.delivery, client).unwrap();
    recovery
        .finish(
            AuthorityClientId::from_raw(2),
            request.delivery,
            AuthorityInputDeliveryOutcome::Flushed,
        )
        .unwrap();
    assert!(receipts.try_recv().is_err());
    recovery
        .finish(
            client,
            request.delivery,
            AuthorityInputDeliveryOutcome::Flushed,
        )
        .unwrap();
    let receipt = receipts.try_recv().unwrap();
    assert!(!recovery.observe(AuthorityClientInputDelivery {
        client: AuthorityClientId::from_raw(2),
        ..receipt
    }));
    assert!(recovery.observe(receipt));
    assert!(!recovery.observe(receipt));
    assert!(
        recovery
            .recover(Instant::now() + Duration::from_secs(8), false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn input_recovery_disconnect_interrupts_a_blocked_writer_without_its_mutex() {
    let (recovery, receipts) = ledger(3);
    let now = Instant::now();
    let client = AuthorityClientId::from_raw(1);
    let healthy = AuthorityClientId::from_raw(2);
    recovery.register(client, None).unwrap();
    recovery.register(healthy, None).unwrap();
    let (mut socket, _nonreading_peer) = UnixStream::pair().unwrap();
    let (mut good_socket, mut good_peer) = UnixStream::pair().unwrap();
    recovery
        .attach(client, socket.try_clone().unwrap())
        .unwrap();
    recovery
        .attach(healthy, good_socket.try_clone().unwrap())
        .unwrap();
    // Fill the actual kernel send queue, then write through the same
    // serialization mutex the frontend uses. The writer used to block here
    // and be interrupted by the disconnect; since t165 it never blocks -- the
    // refused bytes are owed in the connection's spill -- and the disconnect
    // still ends the connection without needing that mutex. No display or
    // client secret.
    socket.set_nonblocking(true).unwrap();
    loop {
        match socket.write(&[0; 8192]) {
            Ok(_) => (),
            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
            Err(error) => panic!("filling test socket: {error}"),
        }
    }
    socket.set_nonblocking(false).unwrap();
    let socket = X11ClientOutput::shared(socket, 0);
    let writer_socket = socket.clone();
    let (locked, ready) = channel();
    let (done, finished) = channel();
    let writer = std::thread::spawn(move || {
        let mut stream = writer_socket.lock().unwrap();
        locked.send(()).unwrap();
        done.send(stream.write_all(&[0; 8192]).is_ok()).unwrap();
    });
    ready.recv_timeout(Duration::from_secs(1)).unwrap();
    // The write returns at once with the kernel full: owed, not waited for.
    assert!(
        finished.recv_timeout(Duration::from_secs(1)).unwrap(),
        "a writer facing a full kernel buffer spills rather than blocks"
    );
    writer.join().unwrap();
    let request = route(1, SurfaceId::new(11, 3));
    recovery.admit(&request, 1, now);
    recovery.bind(request.delivery, client).unwrap();
    recovery
        .recover(now + Duration::from_secs(6), false)
        .unwrap();
    // The disconnect reached the socket: what was owed can no longer go.
    assert!(
        socket.lock().unwrap().write_all(&[0; 8]).is_err(),
        "the ended connection refuses further output"
    );
    good_socket.write_all(b"healthy").unwrap();
    let mut bytes = [0; 7];
    good_peer.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"healthy");
    assert_eq!(
        receipts.try_recv().unwrap().outcome,
        AuthorityInputDeliveryOutcome::TimedOut
    );
    assert!(receipts.try_recv().is_err());
}

#[test]
fn input_recovery_routing_binds_the_grab_receiver_and_revokes_only_its_grab() {
    let namespace = NamespaceId::from_raw(1);
    let owner = AuthorityClientId::from_raw(1);
    let grabber = AuthorityClientId::from_raw(2);
    let surface = SurfaceId::new(11, 3);
    let window = XResourceId::new(0x200001, 1);
    let (ack, _acks) = sync_channel(4);
    let (delivery, receipts) = channel();
    let mut broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
        NonZeroUsize::new(4).unwrap(),
        ack,
        delivery,
    );
    let (_owner, owner_channels) = broker.registry.register_client(owner).unwrap();
    let (_grabber, grab_channels) = broker.registry.register_client(grabber).unwrap();
    broker
        .registry
        .register_surface(owner, namespace, surface, window)
        .unwrap();
    broker
        .registry
        .input_authority
        .lock()
        .unwrap()
        .grab_keyboard(
            namespace,
            crate::XActiveInputGrab {
                owner: grabber.raw(),
                window,
                owner_events: false,
                pointer_mode: 1,
                keyboard_mode: 1,
                event_mask: 0,
                xi_event_mask: [0; 8],
                xi_event_mask_words: 0,
                route_lease: None,
            },
        )
        .unwrap();
    let sender = broker.routed_input_sender();
    let request = route(1, surface);
    sender.send(request.clone()).unwrap();
    broker.route_pending().unwrap();
    assert!(owner_channels.input.try_recv().is_err());
    assert_eq!(grab_channels.input.try_recv().unwrap().client, grabber);
    let ticket = sender.delivery_ticket(request.delivery.unwrap()).unwrap();
    assert_eq!(ticket.client, Some(grabber));
    sender
        .recover_input_deliveries(ticket.admitted_at + Duration::from_secs(6), false)
        .unwrap();
    assert_eq!(receipts.try_recv().unwrap().client, grabber);
    assert!(
        broker
            .registry
            .input_authority
            .lock()
            .unwrap()
            .keyboard_grab(namespace)
            .is_none()
    );
    assert!(broker.registry.input_recovery.active(None, owner));
    assert!(!broker.registry.input_recovery.active(None, grabber));
    sender.send(route(2, surface)).unwrap();
    broker.route_pending().unwrap();
    let next = owner_channels.input.try_recv().unwrap();
    assert_eq!(next.client, owner);
    assert_eq!(next.delivery, Some(AuthorityInputDeliveryId::from_raw(2)));
    assert!(grab_channels.input.try_recv().is_err());
}

#[test]
fn input_recovery_writer_exit_settles_current_and_queued_deliveries() {
    let (recovery, receipts) = ledger(3);
    let client = AuthorityClientId::from_raw(1);
    recovery.register(client, None).unwrap();
    for id in 1..=2 {
        let request = route(id, SurfaceId::new(11, 3));
        recovery.admit(&request, 1, Instant::now());
        recovery.bind(request.delivery, client).unwrap();
    }
    let (_sender, receiver) = sync_channel(2);
    let receiver = X11InputEventReceiver::Routed {
        receiver: receiver.into(),
        deliveries: None,
        recovery: Some(recovery.clone()),
    };
    {
        let _worker = X11InputWriterRecoveryGuard {
            receiver: &receiver,
            client,
        };
        let _current = X11InputDeliveryGuard {
            receiver: &receiver,
            client,
            delivery: Some(AuthorityInputDeliveryId::from_raw(1)),
            settled: std::cell::Cell::new(false),
        };
        // Unwinding any writer error settles the current event, then revokes
        // and settles its queued successor. Neither is reported as flushed.
    }
    let results: Vec<_> = receipts.try_iter().collect();
    assert_eq!(results.len(), 2);
    assert_eq!(
        results[0].outcome,
        AuthorityInputDeliveryOutcome::WriteFailed
    );
    assert_eq!(
        results[1].outcome,
        AuthorityInputDeliveryOutcome::ClientDisconnected
    );
}

#[test]
fn input_recovery_expiration_and_completion_have_one_winner() {
    for completion_first in [true, false] {
        let (recovery, receipts) = ledger(2);
        let client = AuthorityClientId::from_raw(1);
        let request = route(1, SurfaceId::new(11, 3));
        let now = Instant::now();
        recovery.register(client, None).unwrap();
        recovery.admit(&request, 1, now);
        recovery.bind(request.delivery, client).unwrap();
        if completion_first {
            recovery
                .finish(
                    client,
                    request.delivery,
                    AuthorityInputDeliveryOutcome::Flushed,
                )
                .unwrap();
        }
        recovery
            .recover(now + Duration::from_secs(6), false)
            .unwrap();
        if !completion_first {
            recovery
                .finish(
                    client,
                    request.delivery,
                    AuthorityInputDeliveryOutcome::Flushed,
                )
                .unwrap();
        }
        let results: Vec<_> = receipts.try_iter().collect();
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].outcome,
            if completion_first {
                AuthorityInputDeliveryOutcome::Flushed
            } else {
                AuthorityInputDeliveryOutcome::TimedOut
            }
        );
    }
}

#[test]
fn input_recovery_frozen_cancellation_and_disconnect_release_their_queue_credit() {
    for disconnect in [false, true] {
        let namespace = NamespaceId::from_raw(1);
        let client = AuthorityClientId::from_raw(1);
        let surface = SurfaceId::new(11, 3);
        let window = XResourceId::new(0x200001, 1);
        let (acks, _ack_receiver) = sync_channel(4);
        let (delivery, receipts) = channel();
        let mut broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
            NonZeroUsize::new(4).unwrap(),
            acks,
            delivery,
        );
        let (registration, _channels) = broker.registry.register_client(client).unwrap();
        broker
            .registry
            .register_surface(client, namespace, surface, window)
            .unwrap();
        broker
            .registry
            .input_authority
            .lock()
            .unwrap()
            .grab_keyboard(
                namespace,
                crate::XActiveInputGrab {
                    owner: client.raw(),
                    window,
                    owner_events: false,
                    pointer_mode: 1,
                    keyboard_mode: 0,
                    event_mask: 0,
                    xi_event_mask: [0; 8],
                    xi_event_mask_words: 0,
                    route_lease: None,
                },
            )
            .unwrap();
        let sender = broker.routed_input_sender();
        let request = route(1, surface);
        sender.send(request.clone()).unwrap();
        broker.route_pending().unwrap();
        assert_eq!(broker.registry.frozen_input.lock().unwrap().len(), 1);
        assert_eq!(
            sender
                .delivery_ticket(request.delivery.unwrap())
                .unwrap()
                .client,
            None
        );
        let mut registration = Some(registration);
        if disconnect {
            drop(registration.take());
        } else {
            sender
                .recover_input_deliveries(Instant::now(), true)
                .unwrap();
        }
        let receipt = receipts.try_recv().unwrap();
        assert!(sender.observe_delivery(receipt));
        // A still-frozen grab must not keep the cancelled route or its ticket.
        broker.route_pending().unwrap();
        assert!(broker.registry.frozen_input.lock().unwrap().is_empty());
        assert!(sender.delivery_ticket(request.delivery.unwrap()).is_none());
        assert!(receipts.try_recv().is_err());
    }
}

/// What a consumer that kept every receipt can prove: one terminal receipt
/// for each admission, from the client it was bound to, and nothing else.
fn account(
    admitted: &std::collections::BTreeMap<AuthorityInputDeliveryId, AuthorityClientId>,
    receipts: &[AuthorityClientInputDelivery],
) -> Result<(), String> {
    let mut owed = admitted.clone();
    for receipt in receipts {
        match owed.remove(&receipt.delivery) {
            Some(client) if client == receipt.client => {}
            Some(_) => {
                return Err(format!(
                    "{:?} answered for another client",
                    receipt.delivery
                ));
            }
            None => {
                return Err(format!(
                    "{:?} answered twice or never admitted",
                    receipt.delivery
                ));
            }
        }
    }
    if owed.is_empty() {
        Ok(())
    } else {
        Err(format!("{} admissions have no receipt", owed.len()))
    }
}

#[test]
fn input_recovery_stalled_receipt_consumer_is_bounded_and_owed_nothing_after_resume() {
    const CAPACITY: usize = 6;
    let (recovery, receipts) = ledger(CAPACITY);
    let now = Instant::now();
    let surface = SurfaceId::new(11, 3);
    let clients = [1, 2, 3].map(AuthorityClientId::from_raw);
    for client in clients {
        recovery.register(client, None).unwrap();
    }
    // This producer's writer never reports; recovery has to answer for it.
    let silent = clients[2];
    let tickets = || recovery.state.lock().unwrap().tickets.len();

    // The consumer stops here: nothing reads `receipts` until the resume.
    let mut admitted = std::collections::BTreeMap::new();
    let mut refused = 0;
    for id in 1..=4 * CAPACITY as u64 {
        let client = clients[id as usize % clients.len()];
        let request = route(id, surface);
        match recovery.admit_typed(&request, 1, now) {
            Ok(()) => {
                recovery.bind(request.delivery, client).unwrap();
                admitted.insert(request.delivery.unwrap(), client);
                if client != silent {
                    recovery
                        .finish(
                            client,
                            request.delivery,
                            AuthorityInputDeliveryOutcome::Flushed,
                        )
                        .unwrap();
                    // A repeated writer result must not queue a second receipt.
                    recovery
                        .finish(
                            client,
                            request.delivery,
                            AuthorityInputDeliveryOutcome::WriteFailed,
                        )
                        .unwrap();
                }
            }
            Err(refusal) => {
                assert_eq!(refusal, RecoveryAdmissionRefusal::LedgerFull);
                refused += 1;
            }
        }
    }
    assert_eq!(
        (admitted.len(), refused, tickets()),
        (CAPACITY, 3 * CAPACITY, CAPACITY)
    );
    // Recovery answers the silent producer once. Repeating or forcing the
    // sweep under the same stall queues nothing more and frees nothing.
    let late = now + Duration::from_secs(60);
    assert_eq!(recovery.recover(late, false).unwrap().len(), CAPACITY / 3);
    assert!(recovery.recover(late, false).unwrap().is_empty());
    assert!(recovery.recover(late, true).unwrap().is_empty());
    assert_eq!(
        recovery.admit_typed(&route(999, surface), 1, late),
        Err(RecoveryAdmissionRefusal::LedgerFull)
    );
    assert_eq!(tickets(), CAPACITY);

    // Resume. The queue grew to one receipt per admission and no further.
    let queued: Vec<_> = receipts.try_iter().collect();
    assert_eq!(queued.len(), CAPACITY);
    assert_eq!(account(&admitted, &queued), Ok(()));
    for receipt in &queued {
        let expected = if receipt.client == silent {
            AuthorityInputDeliveryOutcome::TimedOut
        } else {
            AuthorityInputDeliveryOutcome::Flushed
        };
        assert_eq!(receipt.outcome, expected);
    }
    // Negative controls: a dropped receipt and a repeated one both fail it.
    assert!(account(&admitted, &queued[1..]).is_err());
    assert!(account(&admitted, &[queued.as_slice(), &queued[..1]].concat()).is_err());

    // The ledger shows the same loss: every observed receipt returns its
    // credit, and the one nobody observed keeps its own.
    let (dropped, kept) = queued.split_first().unwrap();
    for receipt in kept {
        assert_eq!(
            recovery.observe_typed(*receipt),
            PrivateDeliveryObservation::Observed
        );
    }
    // The silent writer reports after recovery answered: nothing more queues.
    for (delivery, _) in admitted.iter().filter(|(_, client)| **client == silent) {
        recovery
            .finish(
                silent,
                Some(*delivery),
                AuthorityInputDeliveryOutcome::WriteFailed,
            )
            .unwrap();
    }
    assert_eq!(
        tickets(),
        1,
        "only the dropped receipt still holds a credit"
    );
    assert_eq!(
        recovery.observe_typed(*dropped),
        PrivateDeliveryObservation::Observed
    );
    assert_eq!(tickets(), 0);
    assert!(
        receipts.try_recv().is_err(),
        "no discard and no second receipt"
    );
    for id in 1000..1000 + CAPACITY as u64 {
        assert_eq!(recovery.admit_typed(&route(id, surface), 2, late), Ok(()));
    }
}

#[test]
fn input_recovery_queue_rejection_answers_once_across_disconnect_and_resume() {
    for disconnect in [false, true] {
        let (recovery, receipts) = ledger(1);
        let client = AuthorityClientId::from_raw(1);
        let occupant = Arc::default();
        recovery.register(client, Some(&occupant)).unwrap();
        let request = route(1, SurfaceId::new(11, 3));
        assert!(recovery.admit(&request, 1, Instant::now()));
        assert!(recovery.bind(request.delivery, client).unwrap());

        if disconnect {
            assert!(
                recovery
                    .disconnect_exact(
                        client,
                        &occupant,
                        AuthorityInputDeliveryOutcome::ClientDisconnected,
                        request.delivery,
                    )
                    .unwrap()
            );
        } else {
            recovery
                .reject_bound_route(client, request.delivery)
                .unwrap();
        }
        let first = receipts.try_recv().unwrap();
        assert_eq!(first.outcome, AuthorityInputDeliveryOutcome::RouteRejected);
        assert_eq!(
            recovery.observe_typed(first),
            PrivateDeliveryObservation::Observed
        );

        // The route returns after observation, possibly after ID reuse.
        recovery
            .reject_bound_route(client, request.delivery)
            .unwrap();
        assert!(receipts.try_recv().is_err());
        assert!(recovery.admit(&request, 2, Instant::now()));
        recovery
            .reject_bound_route(client, request.delivery)
            .unwrap();
        assert!(receipts.try_recv().is_err());
        assert!(recovery.begin_routing(request.delivery));
    }
}

/// What one child test logs at `level`, run alone in its own process: tracing
/// caches each call site's interest process-wide, so a capture that shares a
/// process with other tests is not reliable. Debug is what `--verbose`
/// selects; info is the normal session.
fn child_log(test: &str, level: &str) -> String {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            test,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SOPHIA_TEST_LOG_LEVEL", level)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

fn log_child_to_stderr() {
    let filter = match std::env::var("SOPHIA_TEST_LOG_LEVEL").as_deref() {
        Ok("debug") => "off,verbose_pointer_route=debug",
        _ => "info",
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .init();
}

#[test]
#[ignore = "parent runs this child alone to capture its log"]
fn pointer_route_log_child() {
    log_child_to_stderr();
    let (recovery, _receipts) = ledger(2);
    let client = AuthorityClientId::from_raw(7);
    recovery.register(client, None).unwrap();
    let mut click = route(1, SurfaceId::new(11, 3));
    click.request.kind = InputEventKind::PointerButton {
        button: 1,
        pressed: true,
    };
    click.request.global_position = Point { x: 40.0, y: 30.0 };
    click.request.local_position = Point { x: 4.0, y: 3.0 };
    assert!(recovery.admit(&click, 1, Instant::now()));
    recovery.bind(click.delivery, client).unwrap();
    // A key is admitted and bound too, and neither line may describe it.
    let key = route(2, SurfaceId::new(11, 3));
    assert!(recovery.admit(&key, 1, Instant::now()));
    recovery.bind(key.delivery, client).unwrap();
}

#[test]
fn pointer_route_and_recipient_are_logged_only_under_verbose() {
    let child = "x11_socket::input_recovery_tests::pointer_route_log_child";
    let verbose = child_log(child, "debug");
    assert!(
        verbose.contains(
            "verbose_x11_pointer_route status=admitted delivery=1 origin=Physical surface=11 global=40.0,30.0 local=4.0,3.0"
        ),
        "{verbose}"
    );
    assert!(verbose.contains("verbose_x11_pointer_recipient delivery=1 client=7 revoked=false"));
    assert_eq!(verbose.matches("verbose_x11_pointer_recipient").count(), 1);
    assert_eq!(verbose.matches("verbose_x11_pointer_route").count(), 1);
    assert!(!child_log(child, "info").contains("verbose_"));
}
