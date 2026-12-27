// The keyboard worker is waited for, however late it answers: a busy machine
// is no fault, and one late key must not end the service (t379).

/// Answers each key with its own code, after `late`.
fn late_keyboard_worker(late: Duration) -> XkbKeyboardWorker {
    let (commands, asked) = sync_channel(1);
    let (answer, replies) = sync_channel(1);
    std::thread::spawn(move || {
        while let Ok(command) = asked.recv() {
            std::thread::sleep(late);
            let code = match command {
                XkbWorkerCommand::Key { keycode, .. } => keycode as u16,
                XkbWorkerCommand::Modifiers { .. } => 0,
            };
            if answer.send(Some((9, 0, code))).is_err() {
                break;
            }
        }
    });
    XkbKeyboardWorker(Arc::new(Mutex::new((commands, replies))))
}

fn key_command(keycode: u32) -> XkbWorkerCommand {
    XkbWorkerCommand::Key { seat: SeatId::from_raw(1), keycode, pressed: true, layout: None }
}

#[test]
fn a_late_keyboard_answer_is_waited_for_and_belongs_to_its_own_key() {
    // Longer than the 250 ms after which this once gave up.
    let worker = late_keyboard_worker(Duration::from_millis(400));
    for keycode in [30, 31] {
        assert_eq!(worker.request(key_command(keycode)).unwrap(), Some((9, 0, keycode as u16)));
    }
}

#[test]
fn two_callers_of_the_keyboard_worker_never_get_each_others_answer() {
    let worker = late_keyboard_worker(Duration::ZERO);
    let callers = [1000, 2000].map(|first| {
        let worker = worker.clone();
        std::thread::spawn(move || {
            for keycode in first..first + 1000 {
                assert_eq!(worker.request(key_command(keycode)).unwrap(), Some((9, 0, keycode as u16)));
            }
        })
    });
    for caller in callers {
        caller.join().expect("each its own answers");
    }
}

#[test]
fn a_keyboard_worker_that_has_stopped_is_told_from_a_late_one() {
    let (commands, asked) = sync_channel(1);
    let (_, replies) = sync_channel(1);
    drop(asked);
    let worker = XkbKeyboardWorker(Arc::new(Mutex::new((commands, replies))));
    assert!(matches!(worker.request(key_command(30)), Err(XServerFrontendRouteError::XkbWorkerUnavailable)));
}

#[test]
fn a_late_keyboard_answer_does_not_end_the_routing() {
    let (acks, _ack_receiver) = sync_channel(4);
    let (delivery, _receipts) = channel();
    let mut broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
        std::num::NonZeroUsize::new(4).unwrap(),
        acks,
        delivery,
    );
    broker.registry.xkb_worker = late_keyboard_worker(Duration::from_millis(400));
    let (client, surface) = (AuthorityClientId::from_raw(1), SurfaceId::new(11, 3));
    let (_registration, channels) = broker.registry.register_client(client).unwrap();
    broker
        .registry
        .register_surface(client, NamespaceId::from_raw(1), surface, XResourceId::new(0x200001, 1))
        .unwrap();
    let request = super::input_recovery_tests::route(1, surface);
    assert!(matches!(request.request.kind, InputEventKind::Key { .. }));
    broker.routed_input_sender().send(request).unwrap();
    broker.route_pending().expect("the service goes on");
    assert!(channels.input.try_recv().is_ok(), "and the key arrives");
}
