use super::super::*;
use crate::session_control::{SESSION_CONTROL_CAPACITY, SessionControlQueue};
use sophia_protocol::RoutedInputRequest;

fn release_route(id: u64) -> AuthorityRoutedInput {
    AuthorityRoutedInput {
        request: RoutedInputRequest {
            serial: id,
            seat: SeatId::from_raw(1),
            device: sophia_protocol::DeviceId::from_raw(1),
            time_msec: 0,
            target_surface: SurfaceId::new(11, 3),
            global_position: sophia_protocol::Point::default(),
            local_position: sophia_protocol::Point::default(),
            kind: sophia_protocol::InputEventKind::Key {
                keycode: 30,
                pressed: false,
            },
        },
        route_lease: None,
        delivery: Some(AuthorityInputDeliveryId::from_raw(id)),
        mode: sophia_protocol::AuthorityRoutedInputMode::Deliver,
        origin: sophia_protocol::AuthorityRoutedInputOrigin::Physical,
        seat_layout: None,
    }
}

#[test]
fn input_recovery_deadline_releases_the_owner_control_barrier() {
    for close in [false, true] {
        let (ack_sender, acks) = sync_channel(SESSION_CONTROL_CAPACITY);
        let (delivery_sender, receipts) = std::sync::mpsc::channel();
        let broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
            NonZeroUsize::new(4).unwrap(),
            ack_sender,
            delivery_sender,
        );
        let input = FrontendInput::new(broker.routed_input_sender());
        let release = release_route(1);
        let id = release.delivery.unwrap();
        input.send(release).unwrap();
        let now = input.delivery_ticket(id).unwrap().admitted_at;
        let mut state = InputDeliveryState {
            fail_on_client_error: false,
            events_expected: 1,
            ..Default::default()
        };
        state.track(&input, [id], true).unwrap();
        let mut barrier = BTreeSet::from([id]);
        let mut proof = None;
        let mut deadline = None;
        let mut queue = SessionControlQueue::default();
        let (control_sender, commands) = sync_channel(4);
        let transaction = TransactionId::from_raw(11);
        let surface = SurfaceId::new(22, 5);
        let command = sophia_protocol::AuthorityClientControlCommand {
            client: sophia_protocol::AuthorityClientId::from_raw(2),
            command: if close {
                AuthorityControlCommand::CloseSurface {
                    transaction,
                    surface,
                }
            } else {
                AuthorityControlCommand::FocusSurface {
                    transaction,
                    surface,
                }
            },
        };
        queue.enqueue(command, now).unwrap();
        let mut completions = Vec::new();
        // The original missing watchdog leaves this exact queue indefinitely
        // held. Prove the specimen still exists before exercising the repair.
        queue
            .service_when(
                &control_sender,
                &acks,
                now + Duration::from_secs(120),
                &mut completions,
                barrier.is_empty(),
            )
            .unwrap();
        assert!(commands.try_recv().is_err());
        assert!(completions.is_empty());
        // Start a fresh queue for the repaired, monotonic-clock execution.
        let mut queue = SessionControlQueue::default();
        queue.enqueue(command, now).unwrap();
        for elapsed in [5999, 6000] {
            let at = now + Duration::from_millis(elapsed);
            InputDeliveryPhase {
                sender: Some(&input),
                receiver: &receipts,
                state: &mut state,
                client_key_release_barrier: &mut barrier,
                proof_started_at: &mut proof,
                post_input_deadline: &mut deadline,
            }
            .drain_at(at)
            .unwrap();
            queue
                .service_when(
                    &control_sender,
                    &acks,
                    at,
                    &mut completions,
                    barrier.is_empty(),
                )
                .unwrap();
            if elapsed == 5999 {
                assert!(commands.try_recv().is_err());
            }
        }
        assert!(barrier.is_empty());
        assert!(state.pending.is_empty());
        assert_eq!(state.events_flushed, 0);
        assert_eq!(commands.try_recv().unwrap(), command);
        assert!(completions.is_empty());
    }
}

#[test]
fn input_recovery_seat_revoke_cancels_unresolved_key_and_pointer_before_handoff() {
    let (acks, _ack_receiver) = sync_channel(4);
    let (delivery_sender, receipts) = std::sync::mpsc::channel();
    let mut broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
        NonZeroUsize::new(4).unwrap(),
        acks,
        delivery_sender,
    );
    let input = FrontendInput::new(broker.routed_input_sender());
    let key = release_route(1);
    let mut pointer = release_route(2);
    pointer.request.kind = sophia_protocol::InputEventKind::PointerMotion;
    input.send(key).unwrap();
    input.send(pointer).unwrap();
    let ids = [
        AuthorityInputDeliveryId::from_raw(1),
        AuthorityInputDeliveryId::from_raw(2),
    ];
    let now = input.delivery_ticket(ids[0]).unwrap().admitted_at;
    let mut state = InputDeliveryState {
        fail_on_client_error: false,
        events_expected: 2,
        ..Default::default()
    };
    state.track(&input, ids, false).unwrap();
    let mut barrier = BTreeSet::from([ids[0]]);
    assert_eq!(
        input
            .recover_input_deliveries(now + Duration::from_millis(500), true)
            .unwrap()
            .len(),
        2
    );
    let mut proof = None;
    let mut deadline = None;
    InputDeliveryPhase {
        sender: Some(&input),
        receiver: &receipts,
        state: &mut state,
        client_key_release_barrier: &mut barrier,
        proof_started_at: &mut proof,
        post_input_deadline: &mut deadline,
    }
    .drain_at(now + Duration::from_millis(500))
    .unwrap();
    assert!(state.pending.is_empty());
    assert!(barrier.is_empty());
    assert!(input.advance_control_epoch(2));
    broker.route_pending().unwrap();
    assert!(receipts.try_recv().is_err());
    assert!(ids.iter().all(|id| input.delivery_ticket(*id).is_none()));
    input.send(release_route(3)).unwrap();
    assert_eq!(
        input
            .delivery_ticket(AuthorityInputDeliveryId::from_raw(3))
            .unwrap()
            .control_epoch,
        2
    );
}

/// Notes each stop, with whether there was a desktop to go on with.
struct AgentHost(Arc<Mutex<Vec<bool>>>);

impl OperatorHost for AgentHost {
    fn validate(&self, _: &PersistentXtermSessionConfig) -> Result<(), Box<dyn std::error::Error>> {
        unreachable!()
    }

    fn connect(
        &mut self,
        _: &mut crate::launch_authentication::LaunchCoordinator,
        _: sophia_protocol::NamespaceId,
        _: &Arc<Mutex<NamespaceRegistry>>,
        _: sophia_wake::Notifier,
        _: &std::path::Path,
    ) -> Result<crate::operator::AuthenticatedSeat, Box<dyn std::error::Error>> {
        unreachable!()
    }

    fn demo_turn(
        &mut self,
        _: &mut crate::operator::AuthenticatedSeat,
        _: &crate::namespace_launch::native_windows::NativeWindows,
        desktop: Option<&demo_window::DemoDesktop<'_>>,
        _: &FrontendInput,
    ) {
        self.0.lock().unwrap().push(desktop.is_some());
    }

    fn service(
        &mut self,
        _: &mut crate::operator::AuthenticatedSeat,
        _: &crate::session_lock::SessionLockState,
        _: &sophia_protocol::ControlCatalog,
        _: &LivePublicPolicyState,
        _: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    ) {
        unreachable!()
    }
}

#[test]
fn the_seats_own_input_stops_an_agent_before_it_is_routed() {
    let (acks, _acks) = sync_channel(SESSION_CONTROL_CAPACITY);
    let (deliveries, _deliveries) = std::sync::mpsc::channel();
    let broker = XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
        NonZeroUsize::new(4).unwrap(),
        acks,
        deliveries,
    );
    let input = FrontendInput::new(broker.routed_input_sender());
    let mut config =
        super::session_config_tests::isolated_session_config(&["--no-config".into()]).unwrap();
    let mut control = LiveControlState::start(&mut config);
    let launches = super::lock_provider_factotum::Fixture::new();
    let desktop = crate::operator::Desktop::Personal;
    let seat = crate::operator::AuthenticatedSeat::new(desktop, &launches.coordinator);
    control.operator = Some(seat.unwrap());
    let stops = Arc::new(Mutex::new(Vec::new()));
    control.operator_host = Some(Box::new(AgentHost(stops.clone())));
    let mut stop = |mut events: Vec<_>| {
        let count = events.len();
        preempt_agent(
            &mut control,
            &Default::default(),
            &input,
            None,
            false,
            &mut events,
        );
        assert_eq!(events.len(), count, "all of it is still to be routed");
        std::mem::take(&mut *stops.lock().unwrap())
    };
    assert!(stop(Vec::new()).is_empty());
    let event = |kind| sophia_protocol::InputEventPacket {
        seat: SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(1),
        serial: 1,
        kind,
        time_msec: 1,
        global_position: None,
        target_surface: None,
        local_position: None,
    };
    for kind in [
        sophia_protocol::InputEventKind::Key {
            keycode: 57,
            pressed: true,
        },
        sophia_protocol::InputEventKind::PointerMotion,
    ] {
        assert_eq!(stop(vec![event(kind)]), [false], "{kind:?}");
    }
}
