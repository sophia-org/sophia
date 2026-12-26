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
                seat_layout: None,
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
fn offscreen_window_owner_never_opens_ordinary_synthetic_input() {
    let mut t = Trial::new(5);
    let sender = t.broker.routed_input_sender();
    let xtest = RoutedXTestInjector::new(
        sender.clone(),
        SeatId::from_raw(1),
        sophia_protocol::DeviceId::from_raw(2),
    );
    assert!(xtest.active());
    assert!(matches!(
        t.broker.offscreen_windows().take(sender.control_epoch()),
        Err(Closed)
    ));
    sender.set_synthetic_admitted(false);
    assert!(sender.advance_control_epoch(2));
    assert!(matches!(t.broker.offscreen_windows().take(2), Err(Closed)));
    t.broker.route_pending().unwrap();
    assert!(matches!(t.broker.offscreen_windows().take(1), Err(Closed)));
    let mut owner = t.broker.offscreen_windows();
    let ingress = owner.take(2).unwrap();
    assert!(matches!(owner.take(2), Err(Closed)));
    assert!(!xtest.active());
    assert!(matches!(t.submit(DOWN), Err(Closed)));
    t.input = ingress.bind(t.surface, admitted(t.client)).unwrap();
    let mut down = t.ticket(DOWN);
    t.input.commit(&mut down, Point::default()).unwrap();
    let mut answered = t.ticket(UP);
    let mut queued = t.submit(UP).unwrap();
    drop(owner);
    t.broker.route_pending().unwrap();
    for ticket in [&mut queued, &mut answered] {
        assert_eq!(t.input.commit(ticket, Point::default()), Err(Closed));
    }
    assert!(matches!(t.submit(UP), Err(Closed)));
    t.input.release(UP, 1).unwrap();
    for expected in [true, false] {
        assert!(
            matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::Key { pressed, .. }) if pressed == expected)
        );
    }
    assert!(t.rx.protocol.try_recv().is_err());
    assert!(!xtest.active());
}

#[test]
fn offscreen_window_ticket_requires_the_same_closed_epoch_through_commit() {
    for unlock in [false, true] {
        let mut t = Trial::new(3);
        let gate = t.broker.routed_input_sender();
        gate.set_synthetic_admitted(false);
        let mut owner = t.broker.offscreen_windows();
        let ingress = owner.take(gate.control_epoch()).unwrap();
        t.input = ingress.bind(t.surface, admitted(t.client)).unwrap();
        let mut pending = t.ticket(DOWN);
        if unlock {
            gate.set_synthetic_admitted(true);
        } else {
            assert!(gate.advance_control_epoch(2));
            t.broker.route_pending().unwrap();
        }
        assert_eq!(t.input.commit(&mut pending, Point::default()), Err(Closed));
        assert!(matches!(t.submit(DOWN), Err(Closed)));
        assert!(t.rx.protocol.try_recv().is_err());
    }
}

#[test]
fn offscreen_window_retries_one_contended_release_after_its_owner_and_epoch_end() {
    let mut t = Trial::new(3);
    let gate = t.broker.routed_input_sender();
    gate.set_synthetic_admitted(false);
    let mut owner = t.broker.offscreen_windows();
    let ingress = owner.take(gate.control_epoch()).unwrap();
    t.input = ingress.bind(t.surface, admitted(t.client)).unwrap();
    let mut ticket = t.ticket(DOWN);
    t.input.commit(&mut ticket, Point::default()).unwrap();
    assert!(matches!(
        t.rx.protocol.try_recv(),
        Ok(XClientEvent::Key { event, pressed: true, keycode: 38, .. }) if event == t.window
    ));

    drop(owner);
    assert!(gate.advance_control_epoch(2));
    t.broker.route_pending().unwrap();
    assert_eq!(gate.applied_control_epoch(), 2);
    assert!(!gate.synthetic_admitted());
    let client = t.broker.registry.client_senders(t.client).unwrap();
    let selections = &client.connection_state.get().unwrap().selections;
    let guard = selections.lock().unwrap();
    for _ in 0..2 {
        assert_eq!(t.input.release(UP, 20), Err(Busy));
    }
    assert!(t.rx.protocol.try_recv().is_err());
    drop(guard);

    // The owed release needs no authority. Everything else still does.
    assert!(matches!(t.submit(DOWN), Err(Closed)));
    t.input.release(UP, 21).unwrap();
    assert!(matches!(
        t.rx.protocol.try_recv(),
        Ok(XClientEvent::Key { event, pressed: false, keycode: 38, .. }) if event == t.window
    ));
    assert_eq!(t.input.release(UP, 22), Err(Protected));
    assert!(matches!(t.submit(DOWN), Err(Closed)));
    t.broker.route_pending().unwrap();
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

const PRESS: InputEventKind = PointerButton {
    button: 272,
    pressed: true,
};

const RELEASE: InputEventKind = PointerButton {
    button: 272,
    pressed: false,
};

const BUTTONS: u32 = 4 | 8;

/// Presses land at (12, 34) in the top-level, inside each of these children.
impl Trial {
    fn tree<T>(&self, change: impl FnOnce(&mut XCoreEventSelectionState) -> T) -> T {
        let client = self.broker.registry.client_senders(self.client).unwrap();
        let state = client.connection_state.get().unwrap();
        change(&mut state.selections.lock().unwrap())
    }

    fn child(&self, raw: u64, parent: XResourceId, mask: u32) -> XResourceId {
        let window = XResourceId::new(raw, 1);
        self.tree(|s| {
            s.register(
                window,
                parent,
                Rect {
                    x: 3,
                    y: 5,
                    width: 80,
                    height: 60,
                },
            );
            s.set_border_width(window, 2);
            s.observe_mapped(window);
            s.update(window, Some(mask), None);
        });
        window
    }

    fn apply(&mut self, kind: InputEventKind) -> std::result::Result<(), XWindowRefusal> {
        let mut ticket = self.ticket(kind);
        self.input.commit(&mut ticket, Point { x: 112., y: 34. })
    }

    fn landed(&self) -> Option<(XResourceId, i16, i16)> {
        match self.rx.protocol.try_recv().ok()? {
            XClientEvent::PointerButton {
                event,
                event_x,
                event_y,
                ..
            }
            | XClientEvent::PointerMotion {
                event,
                event_x,
                event_y,
                ..
            } => Some((event, event_x, event_y)),
            other => panic!("not a pointer event: {other:?}"),
        }
    }
}

#[test]
fn routed_window_reaches_the_deepest_child_and_holds_it_for_the_drag() {
    let mut t = Trial::new(6);
    let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
    let outer = t.child(0x20_0003, t.window, 0);
    let inner = t.child(0x20_0004, outer, BUTTONS | 1 << 8);
    // Another top-level of this client covers the same point.
    t.child(0x20_0005, root, BUTTONS | 1 << 6);
    t.apply(PRESS).unwrap();
    t.apply(PointerMotion).unwrap();
    t.apply(RELEASE).unwrap();
    // Two borders and two offsets: the child's origin is (10, 14).
    assert_eq!(t.landed(), Some((inner, 2, 20)));
    assert_eq!(t.landed(), Some((inner, -11, -14)));
    assert_eq!(t.landed(), Some((inner, -11, -14)));
    // Keys still go to the bound top-level.
    t.apply(DOWN).unwrap();
    assert!(
        matches!(t.rx.protocol.try_recv(), Ok(XClientEvent::Key { event, .. }) if event == t.window)
    );
    assert_eq!(t.landed(), None);
}

#[test]
fn routed_window_propagates_no_further_than_the_top_level() {
    let mut t = Trial::new(6);
    let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
    let child = t.child(0x20_0003, t.window, 0);
    t.apply(PRESS).unwrap();
    assert_eq!(t.landed(), Some((t.window, 12, 34)));
    // The top-level holds the button, so a child that now selects gets nothing.
    t.tree(|s| s.update(child, Some(BUTTONS), None));
    t.apply(RELEASE).unwrap();
    assert_eq!(t.landed(), Some((t.window, -1, 0)));

    t.tree(|s| s.update(child, Some(0), Some(BUTTONS)));
    assert_eq!(t.apply(PRESS), Err(Unfocused));
    t.tree(|s| {
        s.update(child, None, Some(0));
        s.update(t.window, Some(0), None);
        s.update(root, Some(BUTTONS), None);
    });
    assert_eq!(t.apply(PRESS), Err(Unfocused));
    assert_eq!(t.landed(), None);
}

#[test]
fn routed_window_refuses_a_deeper_tree_than_it_can_walk() {
    for (depth, landed) in [(8, true), (70, false)] {
        let mut t = Trial::new(4);
        let mut parent = t.window;
        for raw in 0..depth {
            parent = t.child(0x20_0010 + raw, parent, 0);
            t.tree(|s| {
                s.configure_geometry(parent, Some(0), Some(0), Some(200), Some(100));
                s.set_border_width(parent, 0);
            });
        }
        assert_eq!(t.apply(PRESS).is_ok(), landed);
        assert_eq!(t.landed().is_some(), landed);
    }
}

#[test]
fn routed_window_resolves_the_child_at_commit() {
    let mut t = Trial::new(6);
    let child = t.child(0x20_0003, t.window, BUTTONS);
    t.tree(|s| s.update(t.window, Some(0), None));
    let mut ticket = t.ticket(PRESS);
    t.tree(|s| s.observe_unmapped(child));
    assert_eq!(
        t.input.commit(&mut ticket, Point::default()),
        Err(Unfocused)
    );
    let mut ticket = t.ticket(PRESS);
    t.tree(|s| s.observe_mapped(child));
    // An interrupted tree change identifies no child.
    let revision = t.tree(|s| s.applied_revision.take());
    assert_eq!(t.apply(PRESS), Err(Unfocused));
    t.tree(|s| s.applied_revision = revision);
    t.input.commit(&mut ticket, Point::default()).unwrap();
    assert_eq!(t.landed(), Some((child, 7, 27)));
}

#[test]
fn routed_window_never_redirects_a_drag_to_a_replacement_child() {
    for same_id in [true, false] {
        let mut t = Trial::new(6);
        let child = t.child(0x20_0003, t.window, BUTTONS | 1 << 8);
        t.apply(PRESS).unwrap();
        assert_eq!(t.landed(), Some((child, 7, 27)));
        // Even two changes that share one revision make a new window.
        let revision = t.tree(|s| {
            s.remove(child);
            s.applied_revision
        });
        let raw = if same_id { 0x20_0003 } else { 0x20_0004 };
        let next = t.child(raw, t.window, BUTTONS | 1 << 8);
        t.tree(|s| s.applied_revision = revision);
        assert_eq!(t.apply(PointerMotion), Err(Unfocused));
        assert_eq!(t.apply(RELEASE), Err(Unfocused));
        // Cleanup retires the hold in silence, once.
        t.input.release(RELEASE, 20).unwrap();
        assert_eq!(t.input.release(RELEASE, 21), Err(Protected));
        assert_eq!(t.landed(), None);
        t.apply(PRESS).unwrap();
        assert_eq!(t.landed(), Some((next, 7, 27)));
        t.input.release(RELEASE, 22).unwrap();
        assert_eq!(t.landed(), Some((next, 7, 27)));
    }
}

#[test]
fn routed_window_drag_survives_changes_that_keep_its_child() {
    let mut t = Trial::new(6);
    let child = t.child(0x20_0003, t.window, BUTTONS | 1 << 8);
    let sibling = t.child(0x20_0004, t.window, 0);
    t.tree(|s| s.observe_unmapped(sibling));
    t.apply(PRESS).unwrap();
    assert_eq!(t.landed(), Some((child, 7, 27)));
    t.tree(|s| {
        s.observe_mapped(sibling);
        s.update(sibling, Some(BUTTONS | 1 << 6), None);
        s.restack(sibling, None, Some(0));
        s.configure_geometry(sibling, Some(0), Some(0), Some(200), Some(100));
        s.update(child, Some(BUTTONS | 1 << 8 | 1 << 15), None);
    });
    t.apply(PointerMotion).unwrap();
    assert_eq!(t.landed(), Some((child, -6, -7)));
    t.tree(|s| {
        s.remove(sibling);
        s.configure_geometry(child, Some(20), Some(30), None, None);
    });
    // The child moved from (3, 5) to (20, 30), so its coordinates follow.
    t.apply(PointerMotion).unwrap();
    assert_eq!(t.landed(), Some((child, -23, -32)));
    let holder = t.child(0x20_0005, t.window, 0);
    t.tree(|s| s.reparent(child, holder, 1, 1));
    t.apply(RELEASE).unwrap();
    assert_eq!(t.landed(), Some((child, -9, -10)));
    assert_eq!(t.landed(), None);
}

#[test]
fn routed_window_ends_a_drag_when_its_child_leaves_the_top_level() {
    let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
    for other_top_level in [false, true] {
        let mut t = Trial::new(6);
        let child = t.child(0x20_0003, t.window, BUTTONS | 1 << 8);
        let other = t.child(0x20_0004, root, 0);
        t.apply(PRESS).unwrap();
        assert_eq!(t.landed(), Some((child, 7, 27)));
        let parent = if other_top_level { other } else { root };
        t.tree(|s| s.reparent(child, parent, 0, 0));
        assert_eq!(t.apply(PointerMotion), Err(Unfocused));
        assert_eq!(t.apply(RELEASE), Err(Unfocused));
        t.input.release(RELEASE, 20).unwrap();
        assert_eq!(t.input.release(RELEASE, 21), Err(Protected));
        assert_eq!(t.landed(), None);
        // The next press starts afresh.
        t.apply(PRESS).unwrap();
        assert_eq!(t.landed(), Some((t.window, 12, 34)));
    }
}

#[test]
fn routed_window_cleanup_releases_a_child_after_its_tree_changed() {
    let mut t = Trial::new(6);
    let child = t.child(0x20_0003, t.window, BUTTONS);
    t.apply(PRESS).unwrap();
    assert_eq!(t.landed(), Some((child, 7, 27)));
    t.child(0x20_0004, t.window, BUTTONS);
    t.tree(|s| s.configure_geometry(child, Some(4), Some(6), None, None));
    t.broker.routed_input_sender().set_synthetic_admitted(false);
    t.input.release(RELEASE, 20).unwrap();
    assert_eq!(t.landed(), Some((child, 6, 26)));
    assert_eq!(t.input.release(RELEASE, 21), Err(Protected));
    assert_eq!(t.landed(), None);
    // Records go with their windows; issued numbers never return.
    t.tree(|s| {
        let (records, issued) = (s.windows.len(), s.instances);
        for _ in 0..3 {
            s.remove(child);
            s.register(child, t.window, Rect::default());
        }
        assert_eq!((s.windows.len(), s.instances), (records, issued + 3));
        assert_eq!(s.windows[&child].instance, s.instances);
    });
}

#[test]
fn routed_window_refuses_a_child_under_a_grab_or_without_the_release() {
    let mut t = Trial::new(6);
    let child = t.child(0x20_0003, t.window, 4);
    t.apply(PRESS).unwrap();
    assert_eq!(t.landed(), Some((child, 7, 27)));
    assert_eq!(t.apply(RELEASE), Err(Unfocused));
    t.input.release(RELEASE, 20).unwrap();
    assert_eq!(t.landed(), None);
    let ns = admitted(t.client).namespace.id;
    t.broker
        .registry
        .input_authority
        .lock()
        .unwrap()
        .grab_button(
            ns,
            crate::XPassiveInputGrab {
                owner: t.client.raw(),
                window: child,
                detail: 3,
                modifiers: 4,
                owner_events: false,
                pointer_mode: 1,
                keyboard_mode: 1,
                event_mask: 4,
                xi_event_mask: [0; 8],
                xi_event_mask_words: 0,
            },
        )
        .unwrap();
    assert_eq!(t.apply(PRESS), Err(Unfocused));
    assert_eq!(t.landed(), None);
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
