//! The service while a worker makes the pixels of a large Present (t437). The
//! test holds the worker, so nothing here depends on how long a copy takes.
use super::*;

const OTHER: AuthorityClientId = AuthorityClientId::from_raw(2);
const OTHER_WINDOW: XResourceId = XResourceId::new(0x600001, 1);
const OTHER_PIXMAP: XResourceId = XResourceId::new(0x600002, 1);
const OTHER_SURFACE: SurfaceId = SurfaceId::new(299, 1);
const NOW: u64 = 10_000_000;

fn small() -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: 4,
        height: 4,
    }
}

/// A Present of 4x4 pixels whose time has come.
fn present(
    f: &Fixture,
    client: AuthorityClientId,
    window: XResourceId,
    pixmap: XResourceId,
) -> TransactionId {
    let id = f.state.allocate_transaction().unwrap();
    f.state
        .runtime
        .lock()
        .unwrap()
        .prepare_standard_pixmap(
            client.raw(),
            id,
            NS,
            window,
            pixmap,
            (0, 0),
            None,
            None,
            Default::default(),
        )
        .unwrap();
    f.broker
        .registry
        .queue_present(id, NS, client, window, pixmap, id.raw() as u32, None, true)
        .unwrap();
    schedule(f, id);
    id
}

fn schedule(f: &Fixture, id: TransactionId) {
    let timing = crate::XPresentMscTiming::new(0, 0, 0, true).unwrap();
    let sample = crate::AuthorityPresentClockSample::background(NOW);
    f.state
        .runtime
        .lock()
        .unwrap()
        .schedule_prepared_present(id, timing, sample, None)
        .unwrap();
}

fn another_client(
    f: &Fixture,
) -> (
    XServerFrontendClientRouteRegistration,
    XServerFrontendClientRouteChannels,
) {
    let other = f.broker.registry.register_client(OTHER).unwrap();
    f.broker
        .registry
        .register_surface(OTHER, NS, OTHER_SURFACE, OTHER_WINDOW)
        .unwrap();
    let transaction = f.state.allocate_transaction().unwrap();
    let mut runtime = f.state.runtime.lock().unwrap();
    let response = runtime.apply(XAuthorityRequestPacket {
        transaction,
        namespace: NS,
        kind: XAuthorityRequestKind::CreateWindow {
            window: OTHER_WINDOW,
            surface: OTHER_SURFACE,
            geometry: small(),
            constraints: SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            generation: 1,
        },
    });
    assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
    runtime
        .create_pixmap(
            NS,
            OTHER_PIXMAP,
            Size {
                width: 4,
                height: 4,
            },
            24,
            1,
        )
        .unwrap();
    let response = runtime.apply_put_image(
        transaction,
        NS,
        OTHER_PIXMAP,
        Region::single(small()),
        Some(&[0x55; 64]),
        None,
    );
    assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
    other
}

fn visit(
    f: &Fixture,
) -> (
    bool,
    Option<sophia_protocol::AuthorityObservedTransactionBatch>,
) {
    let mut generated = XGeneratedEgress::default();
    let settled =
        service_timed_presents(&f.state, &f.broker.registry, &mut generated, || NOW).unwrap();
    let executed = generated.take().next().and_then(|envelope| envelope.batch);
    (settled, executed)
}

fn due(f: &Fixture) -> Option<u64> {
    f.state
        .runtime
        .lock()
        .unwrap()
        .prepared_present_service_deadline_usec(NOW, true)
}

#[test]
fn a_present_that_waits_for_the_worker_holds_up_nobody_else() {
    let mut f = Fixture::new(true);
    let (_registration, others) = another_client(&f);
    schedule(&f, f.preparation);
    let held = f
        .state
        .runtime
        .lock()
        .unwrap()
        .hold_present_copy_for_test(f.preparation);

    let (settled, executed) = visit(&f);
    assert!(!settled && executed.is_none());
    assert_eq!(
        due(&f),
        None,
        "the worker rings; the service does not ask again and again"
    );

    // Input reaches both, the client that waits included.
    for (surface, received) in [(SURFACE, &f._channels), (OTHER_SURFACE, &others)] {
        f.broker
            .routed_input_sender()
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial: 1,
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: 0,
                    target_surface: surface,
                    global_position: Point::default(),
                    local_position: Point::default(),
                    kind: InputEventKind::PointerMotion,
                },
                route_lease: None,
                delivery: None,
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            })
            .unwrap();
        assert_eq!(f.broker.route_pending(), Ok(1));
        assert!(received.input.try_recv().is_ok(), "{surface:?}");
    }

    // So does a frame of another client.
    present(&f, OTHER, OTHER_WINDOW, OTHER_PIXMAP);
    assert_eq!(due(&f), Some(NOW));
    let (settled, executed) = visit(&f);
    assert!(settled);
    assert_eq!(executed.unwrap().client, Some(OTHER));
    drop(held);
}

#[test]
fn a_later_present_to_the_window_waits_for_the_one_the_worker_has() {
    let f = Fixture::new(true);
    schedule(&f, f.preparation);
    let held = f
        .state
        .runtime
        .lock()
        .unwrap()
        .hold_present_copy_for_test(f.preparation);
    assert!(!visit(&f).0);
    // Small enough to go at once, were it alone.
    let later = present(&f, CLIENT, WINDOW, PIXMAP);
    assert!(!visit(&f).0);
    assert_eq!(due(&f), None);
    drop(held);
    // The first ends first, though here without a frame.
    assert_eq!(visit(&f), (true, None));
    let left = |id| {
        f.state
            .runtime
            .lock()
            .unwrap()
            .prepared_present_is_ready(id)
    };
    assert!(!left(f.preparation) && left(later));
}

#[test]
fn a_present_given_up_ends_as_a_skip_for_its_client_alone() {
    let f = Fixture::new(true);
    let (_registration, others) = another_client(&f);
    for (client, window) in [(CLIENT, WINDOW), (OTHER, OTHER_WINDOW)] {
        let event = XResourceId::new(window.local.raw() + 9, 1);
        f.broker
            .registry
            .select_present_input(NS, client, event, window, 6)
            .unwrap();
    }
    schedule(&f, f.preparation);
    drop(
        f.state
            .runtime
            .lock()
            .unwrap()
            .hold_present_copy_for_test(f.preparation),
    );
    let mut visits = 0;
    while f.state.runtime.lock().unwrap().prepared_present_count() > 0 {
        assert_eq!(
            visit(&f),
            (true, None),
            "no pixels, and every visit gets on"
        );
        visits += 1;
    }
    assert!(visits <= 3, "{visits}");
    assert!(matches!(
        f._channels.protocol.try_recv().unwrap(),
        XClientEvent::PresentIdleNotify { serial: 41, .. }
    ));
    assert!(matches!(
        f._channels.protocol.try_recv().unwrap(),
        XClientEvent::PresentCompleteNotify { serial: 41, mode, .. }
            if mode == AuthorityPresentCompletionMode::Skip as u8
    ));
    assert!(f._channels.protocol.try_recv().is_err());
    assert!(others.protocol.try_recv().is_err());
    assert_eq!(
        f.state
            .runtime
            .lock()
            .unwrap()
            .present_timing_statistics()
            .copies_given_up,
        1
    );
}

/// A client may reset a fence that was already signalled. That may cost it its
/// turn, but neither the turn nor the worker of anybody else.
#[test]
fn a_fence_reset_after_it_was_signalled_does_not_keep_the_worker() {
    for started in [true, false] {
        let f = Fixture::new(true);
        let xid = XResourceId::new(0x400003, 1);
        {
            let mut runtime = f.state.runtime.lock().unwrap();
            runtime.cancel_prepared_standard_pixmap(f.preparation);
            runtime.create_dri3_fence(NS, xid, 1).unwrap();
            let fence = runtime.dri3_fence_handle(NS, xid).unwrap();
            let unsignalled = Arc::new(sophia_xshmfence::allocate().unwrap());
            runtime
                .retain_present_fence_descriptor(fence, unsignalled)
                .unwrap();
            let fences = crate::XPresentFenceResources {
                wait: Some(xid),
                idle: None,
            };
            runtime
                .prepare_standard_pixmap(
                    CLIENT.raw(),
                    f.preparation,
                    NS,
                    WINDOW,
                    PIXMAP,
                    (0, 0),
                    None,
                    None,
                    fences,
                )
                .unwrap();
        }
        schedule(&f, f.preparation);
        if started {
            drop(
                f.state
                    .runtime
                    .lock()
                    .unwrap()
                    .hold_present_copy_for_test(f.preparation),
            );
            assert_eq!(visit(&f), (true, None), "the worker's answer is taken");
        } else {
            f.state
                .runtime
                .lock()
                .unwrap()
                .queue_present_copy_for_test(f.preparation);
            assert_eq!(visit(&f), (false, None));
            let another = TransactionId::from_raw(u64::MAX);
            assert!(
                !f.state
                    .runtime
                    .lock()
                    .unwrap()
                    .present_waits_behind_a_copy(another, WINDOW)
            );
        }
    }
}
