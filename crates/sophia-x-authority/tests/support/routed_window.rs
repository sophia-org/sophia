use super::*;
use InputEventKind::{Key, PointerButton, PointerMotion};
use XWindowRefusal::*;

struct Trial {
    broker: XServerFrontendRouteBroker,
    input: XWindowInput,
    rx: XServerFrontendClientRouteChannels,
    _registration: XServerFrontendClientRouteRegistration,
    focus: Arc<AtomicU64>,
    window: XResourceId,
    surface: SurfaceId,
    client: AuthorityClientId,
}

impl Trial {
    fn new(capacity: usize) -> Self {
        let client = AuthorityClientId::from_raw(710);
        let app = admitted(client);
        let ns = app.namespace.id;
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(capacity).unwrap());
        let registry = &broker.registry;
        let (registration, rx) = registry
            .register_client_in_namespace(client, Some(app), Some(ns))
            .unwrap();
        let surface = SurfaceId::new(101, 1);
        let window = XResourceId::new(0x20_0002, 1);
        let focus = Arc::new(AtomicU64::new(window.local.raw()));
        let mut selected = XCoreEventSelectionState::default();
        selected.register(
            window,
            XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1),
            Rect {
                x: 100,
                y: 0,
                width: 200,
                height: 100,
            },
        );
        selected.observe_mapped(window);
        selected.update(window, Some(15 | (1 << 8)), None);
        registry
            .attach_connection_state(
                &registration,
                ns,
                Arc::new(Mutex::new(selected)),
                focus.clone(),
            )
            .unwrap();
        registry
            .register_surface(client, ns, surface, window)
            .unwrap();
        assert!(matches!(
            broker
                .window_ingress()
                .bind(surface, admitted(AuthorityClientId::from_raw(711))),
            Err(Gone)
        ));
        let input = broker.window_ingress().bind(surface, app).unwrap();
        Self {
            broker,
            input,
            rx,
            _registration: registration,
            focus,
            window,
            surface,
            client,
        }
    }

    fn submit(&self, kind: InputEventKind) -> std::result::Result<XWindowTicket, XWindowRefusal> {
        self.submit_by(kind, later())
    }

    fn submit_by(
        &self,
        kind: InputEventKind,
        deadline: Instant,
    ) -> std::result::Result<XWindowTicket, XWindowRefusal> {
        let local = match kind {
            PointerButton { pressed: true, .. } => (12., 34.),
            Key { .. } => (0., 0.),
            _ => (-1., 0.),
        };
        self.input.submit(
            AuthorityRoutedInput {
                request: window_event_request(kind, (0., 0.), local),
                origin: AuthorityRoutedInputOrigin::Synthetic,
                mode: AuthorityRoutedInputMode::Deliver,
                delivery: None,
                route_lease: None,
            },
            deadline,
        )
    }

    fn ticket(&mut self, kind: InputEventKind) -> XWindowTicket {
        let mut ticket = self.submit(kind).unwrap();
        assert!(!ticket.ready());
        self.broker.route_pending().unwrap();
        assert!(ticket.ready());
        assert!(self.rx.input.try_recv().is_err());
        ticket
    }
}

const DOWN: InputEventKind = Key {
    keycode: 30,
    pressed: true,
};

const UP: InputEventKind = Key {
    keycode: 30,
    pressed: false,
};

#[test]
fn approved_events_reach_the_original_x_socket_with_its_sequence() {
    let mut t = Trial::new(5);
    for (kind, x, y) in [
        (DOWN, 0., 0.),
        (UP, 0., 0.),
        (
            PointerButton {
                button: 272,
                pressed: true,
            },
            112.,
            34.,
        ),
        (PointerMotion, 99., 0.),
        (
            PointerButton {
                button: 272,
                pressed: false,
            },
            99.,
            0.,
        ),
    ] {
        let mut ticket = t.ticket(kind);
        t.input.commit(&mut ticket, Point { x, y }).unwrap();
    }
    let (stream, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let writer = spawn_x11_protocol_event_writer(
        X11ClientOutput::shared(stream, 0),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(X11WirePermission::open()),
        XByteOrder::LittleEndian,
        Arc::new(AtomicU16::new(513)),
        t.client,
        t.rx.protocol,
    )
    .unwrap();
    for kind in [2, 3, 4, 6, 5] {
        let mut record = [0u8; 32];
        peer.read_exact(&mut record).unwrap();
        assert_eq!(record[0], kind);
        assert_eq!(record[2..4], 513u16.to_le_bytes());
        assert_eq!(record[12..16], (t.window.local.raw() as u32).to_le_bytes());
    }
    writer.stop.store(true, Ordering::Release);
    writer.wake.unwrap().notify();
    writer.thread.join().unwrap().unwrap();
}
fn later() -> Instant {
    Instant::now() + Duration::from_secs(1)
}

#[test]
fn routed_window_spends_a_reserved_release_under_pressure_after_stop() {
    let mut t = Trial::new(2);
    let mut ticket = t.ticket(DOWN);
    t.input.commit(&mut ticket, Point::default()).unwrap();
    let protocol = t.broker.registry.client_senders(t.client).unwrap().protocol;
    let other = XClientEvent::KeymapNotify { keys: [0; 31] };
    assert!(matches!(
        protocol.try_send(other),
        Err(TrySendError::Full(_))
    ));
    t.broker.routed_input_sender().set_synthetic_admitted(false);
    t.input.release(UP, 20).unwrap();
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::Key { event, pressed:true, keycode:38, .. }) if event == t.window)
    );
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::Key { event, pressed:false, keycode:38, .. }) if event == t.window)
    );
    assert_eq!(t.input.release(UP, 20), Err(Protected));
    protocol.try_send(other).unwrap();
    protocol.try_send(other).unwrap();
    assert!(matches!(
        protocol.try_send(other),
        Err(TrySendError::Full(_))
    ));
}

#[test]
fn routed_window_refuses_late_stale_and_redirected_input() {
    let mut t = Trial::new(2);
    let abandoned = t.submit(DOWN).unwrap();
    let mut queued = t.submit(DOWN).unwrap();
    assert!(matches!(t.submit(DOWN), Err(Busy)));
    drop(abandoned);
    let gate = t.broker.routed_input_sender();
    gate.set_synthetic_admitted(false);
    t.broker.route_pending().unwrap();
    assert!(matches!(t.submit(DOWN), Err(Closed)));
    gate.set_synthetic_admitted(true);
    assert_eq!(t.input.commit(&mut queued, Point::default()), Err(Closed));
    let mut ticket = t.submit_by(DOWN, Instant::now()).unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Expired));
    let mut ticket = t.ticket(DOWN);
    t.focus.store(0x20_0001, Ordering::Release);
    assert_eq!(
        t.input.commit(&mut ticket, Point::default()),
        Err(Unfocused)
    );
    t.focus.store(t.window.local.raw(), Ordering::Release);
    let mut ticket = t.ticket(DOWN);
    let mut rebound = t
        .broker
        .window_ingress()
        .bind(t.surface, admitted(t.client))
        .unwrap();
    assert_eq!(rebound.commit(&mut ticket, Point::default()), Err(Gone));
    let mut ticket = t.ticket(DOWN);
    t.broker.registry.remove_surface(t.surface).unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Gone));
    assert!(t.rx.protocol.try_recv().is_err());
}

#[test]
fn routed_window_rechecks_epoch_and_grabs_at_commit() {
    let mut t = Trial::new(2);
    let mut ticket = t.ticket(DOWN);
    let sender = t.broker.routed_input_sender();
    assert!(sender.advance_control_epoch(2));
    t.broker.route_pending().unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Closed));
    let mut ticket = t.ticket(DOWN);
    let ns = admitted(t.client).namespace.id;
    let mut authority = t.broker.registry.input_authority.lock().unwrap();
    authority
        .grab_key(
            ns,
            crate::XPassiveInputGrab {
                owner: t.client.raw(),
                window: t.window,
                detail: 38,
                modifiers: 0,
                owner_events: false,
                pointer_mode: 1,
                keyboard_mode: 1,
                event_mask: 0,
                xi_event_mask: [0; 8],
                xi_event_mask_words: 0,
            },
        )
        .unwrap();
    drop(authority);
    assert_eq!(
        t.input.commit(&mut ticket, Point::default()),
        Err(Unfocused)
    );
    assert!(t.rx.protocol.try_recv().is_err());
    assert!(
        t.broker
            .registry
            .input_authority
            .lock()
            .unwrap()
            .keyboard_grab(ns)
            .is_none()
    );
}

#[test]
fn routed_window_wakes_the_owner_and_retries_only_before_commit() {
    let mut t = Trial::new(2);
    let wake = sophia_wake::Wake::new().unwrap();
    t.broker.set_owner_wake(wake.notifier());
    let mut ticket = t.submit(DOWN).unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Busy));
    assert_eq!(t.broker.route_pending().unwrap(), 1);
    assert!(wake.wait(Some(later())).unwrap());
    let client = t.broker.registry.client_senders(t.client).unwrap();
    let selections = &client.connection_state.get().unwrap().selections;
    let guard = selections.lock().unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Busy));
    drop(guard);
    t.input.commit(&mut ticket, Point::default()).unwrap();
    assert_eq!(t.input.commit(&mut ticket, Point::default()), Err(Gone));
    selections.lock().unwrap().update(t.window, Some(0), None);
    t.input.release(UP, 20).unwrap();
    assert_eq!(t.input.release(UP, 21), Err(Protected));
    assert!(matches!(
        t.rx.protocol.try_recv(),
        Ok(XClientEvent::Key { pressed: true, .. })
    ));
    assert!(t.rx.protocol.try_recv().is_err());
}

#[test]
fn routed_window_drag_keeps_coordinates_and_state_local() {
    let mut t = Trial::new(4);
    for (kind, x, y) in [
        (
            PointerButton {
                button: 272,
                pressed: true,
            },
            112.,
            34.,
        ),
        (PointerMotion, 99., 0.),
        (
            PointerButton {
                button: 272,
                pressed: false,
            },
            99.,
            0.,
        ),
    ] {
        let mut ticket = t.ticket(kind);
        t.input.commit(&mut ticket, Point { x, y }).unwrap();
    }
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::PointerButton { event, pressed:true, button:1, event_x:12,event_y:34, state:0, .. }) if event == t.window)
    );
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::PointerMotion { event, event_x:-1, root_x:99, state:256, .. }) if event == t.window)
    );
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::PointerButton { event, pressed:false, event_x:-1, state:256, .. }) if event == t.window)
    );
    assert!(t.rx.protocol.try_recv().is_err());
}

fn window_event_request(
    kind: sophia_protocol::InputEventKind,
    global: (f64, f64),
    local: (f64, f64),
) -> sophia_protocol::RoutedInputRequest {
    sophia_protocol::RoutedInputRequest {
        serial: 1,
        seat: sophia_protocol::SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(99),
        time_msec: 7,
        target_surface: sophia_protocol::SurfaceId::new(101, 1),
        global_position: sophia_protocol::Point {
            x: global.0,
            y: global.1,
        },
        local_position: sophia_protocol::Point {
            x: local.0,
            y: local.1,
        },
        kind,
    }
}
