// Button events that reach no client, and what Session hears of their lease
// (t520). Included into the socket tests beside `route_lease_outbox.rs`.

/// A broker with one client and one surface, whose input queue holds `room`
/// events. Nobody reads the queue.
struct ButtonLeaseFixture {
    broker: XServerFrontendRouteBroker,
    leases: std::sync::mpsc::Receiver<AuthorityRouteLeaseUpdate>,
    update: AuthorityRouteLeaseUpdate,
    _client: (
        XServerFrontendClientRouteRegistration,
        XServerFrontendClientRouteChannels,
    ),
    _answers: (
        std::sync::mpsc::Receiver<AuthorityClientControlAck>,
        std::sync::mpsc::Receiver<AuthorityClientInputDelivery>,
    ),
}

impl ButtonLeaseFixture {
    fn new(room: usize) -> Self {
        let mut update = route_lease_update_fixture(1);
        update.target_surface = SurfaceId::new(31, 2);
        let client = AuthorityClientId::from_raw(17);
        let (ack_sender, acks) = sync_channel(1);
        let (delivery_sender, deliveries) = std::sync::mpsc::channel();
        let (lease_sender, leases) = sync_channel(8);
        let mut broker = XServerFrontendRouteBroker::with_route_capacities_xkb_and_lease_updates(
            XServerFrontendRouteCapacities {
                input: NonZeroUsize::new(room).unwrap(),
                ..XServerFrontendRouteCapacities::uniform(NonZeroUsize::new(8).unwrap())
            },
            ack_sender,
            delivery_sender,
            lease_sender,
            crate::XkbRmlvoConfig::default(),
        )
        .unwrap();
        let registered = broker
            .registry
            .register_client_with_admission(client, Some(update.admission))
            .unwrap();
        broker
            .registry
            .register_surface(
                client,
                update.admission.namespace.id,
                update.target_surface,
                XResourceId::new(0x200001, 1),
            )
            .unwrap();
        assert!(
            broker
                .routed_input_sender()
                .advance_control_epoch(update.identity.control_epoch)
        );
        broker.route_pending().unwrap();
        Self {
            broker,
            leases,
            update,
            _client: registered,
            _answers: (acks, deliveries),
        }
    }

    fn left(&mut self, pressed: bool) {
        self.button(0x110, pressed);
    }

    fn button(&mut self, button: u32, pressed: bool) {
        self.button_on(self.update, button, pressed);
    }

    /// On the surface and under the lease that `to` names.
    fn button_on(&mut self, to: AuthorityRouteLeaseUpdate, button: u32, pressed: bool) {
        self.broker
            .routed_input_sender()
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial: 1,
                    seat: to.identity.seat,
                    device: DeviceId::from_raw(2),
                    time_msec: 1,
                    target_surface: to.target_surface,
                    global_position: Point::default(),
                    local_position: Point::default(),
                    kind: InputEventKind::PointerButton { button, pressed },
                },
                route_lease: Some(to.identity),
                delivery: None,
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            })
            .unwrap();
        self.broker.route_pending().unwrap();
    }

    fn heard(&self) -> Vec<AuthorityRouteLeaseUpdateKind> {
        self.leases.try_iter().map(|update| update.kind).collect()
    }
}

/// The client's mapping disables the button. The press takes no grab, so
/// Session must hear that its lease is refused, or it keeps the seat.
#[test]
fn the_press_of_a_disabled_button_refuses_its_lease() {
    let mut f = ButtonLeaseFixture::new(8);
    let mapping = crate::XPointerButtonMapping::from_request(&[0, 2, 3, 4, 5, 6, 7, 8, 9]).unwrap();
    f.broker
        .registry
        .input_authority
        .lock()
        .unwrap()
        .set_pointer_mapping(f.update.admission.namespace.id, mapping);
    f.left(true);
    assert_eq!(f.heard(), [AuthorityRouteLeaseUpdateKind::Rejected]);
    f.left(false);
}

/// X has no name for the extra buttons of some mice, so their press takes no
/// grab either.
#[test]
fn the_press_of_a_button_unknown_to_x_refuses_its_lease() {
    let mut f = ButtonLeaseFixture::new(8);
    f.button(0x115, true);
    assert_eq!(f.heard(), [AuthorityRouteLeaseUpdateKind::Rejected]);
    f.button(0x115, false);
}

/// The refused press leaves nothing behind in X: the next click on another
/// client reaches it under its own lease.
#[test]
fn the_click_after_a_refused_press_reaches_another_client() {
    let mut f = ButtonLeaseFixture::new(8);
    f.button(0x115, true);
    f.button(0x115, false);
    f.heard();

    let mut next = f.update;
    next.identity = route_lease_update_fixture(2).identity;
    next.target_surface = SurfaceId::new(32, 2);
    next.admission.client_id = sophia_protocol::ClientAdmissionId::from_raw(9);
    let other = AuthorityClientId::from_raw(18);
    let (_registration, channels) = f
        .broker
        .registry
        .register_client_with_admission(other, Some(next.admission))
        .unwrap();
    f.broker
        .registry
        .register_surface(
            other,
            next.admission.namespace.id,
            next.target_surface,
            XResourceId::new(0x400001, 1),
        )
        .unwrap();
    f.button_on(next, 0x110, true);
    f.button_on(next, 0x110, false);
    let updates: Vec<_> = f.leases.try_iter().collect();
    assert_eq!(
        updates.iter().map(|update| update.kind).collect::<Vec<_>>(),
        [
            AuthorityRouteLeaseUpdateKind::Confirmed,
            AuthorityRouteLeaseUpdateKind::Released
        ]
    );
    assert!(
        updates
            .iter()
            .all(|update| update.identity == next.identity)
    );
    let buttons = std::iter::from_fn(|| channels.input.try_recv().ok())
        .filter(|input| {
            matches!(
                input.event,
                XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                    kind: XAuthorityPointerEventKind::Button { button: 1, .. },
                    ..
                })
            )
        })
        .count();
    assert_eq!(buttons, 2);
}

/// A release that finds the client's queue full ends the client. Session drops
/// the lease with the client's admission, whatever the notice says.
#[test]
fn a_release_that_cannot_be_delivered_ends_the_client() {
    let mut f = ButtonLeaseFixture::new(1);
    f.left(true);
    assert_eq!(f.heard(), [AuthorityRouteLeaseUpdateKind::Confirmed]);
    assert_eq!(f.broker.registry.registered_client_count(), 1);
    f.left(false);
    assert_eq!(f.broker.registry.registered_client_count(), 0);
}
