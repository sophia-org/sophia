#[test]
fn review_private_deadline_unbound_queued_work_does_not_expire_by_age() {
    let client = AuthorityClientId::from_raw(6201);
    let surface = SurfaceId::new(6201, 1);
    let delivery = AuthorityInputDeliveryId::from_raw(6201);
    let f = ordered_ingress_fixture(client, surface);
    f.ingress.submit(&f._keeper.lease(), button_to(surface, delivery, 272, true)).unwrap();
    let recovery = &f.private.broker.registry.input_recovery;
    let ticket = recovery.ticket(delivery).unwrap();
    assert_eq!(ticket.client, None);
    assert!(recovery.recover(ticket.admitted_at + Duration::from_secs(7), false).unwrap().is_empty(),
        "private unbound queue residence produced a deadline");
    assert!(f.deliveries.try_recv().is_err());
    assert_eq!(recovery.ticket(delivery).unwrap().client, None);
}

#[test]
fn review_private_deadline_enqueued_unwritten_work_keeps_socket_and_ticket() {
    let client = AuthorityClientId::from_raw(6202);
    let surface = SurfaceId::new(6202, 1);
    let delivery = AuthorityInputDeliveryId::from_raw(6202);
        let mut f = prepared_ordered_fixture(client);
    let PreparedOrderedFixture { keeper, runner, ingress, channels, deliveries, .. } = &mut f;
    let PrivatePreparedRunner { frontend, keyboards, watch, .. } = runner;
    let private = frontend.as_mut().expect("a live runner");
    let watch = watch.as_ref().expect("a sealed watch");
    let (mut socket, mut peer) = UnixStream::pair().unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    private.broker.registry.input_recovery.attach(client, socket.try_clone().unwrap()).unwrap();
    let mut inbox = OrderedInbox::default();
    let (_held_cell, held_capsule) = held_button(
        private,
        ingress,
        &keeper.lease(),
        keyboards,
        watch,
        &mut inbox,
        &channels.ordered,
        surface,
        6202,
    );
    let recovery = &private.broker.registry.input_recovery;
    let ticket = recovery.ticket(delivery).unwrap();
    assert_eq!(ticket.client, Some(client));
    // The real input event reached the recipient's ordered queue; no writer
    // was constructed to take it off.
    assert!(recovery.recover(ticket.admitted_at + Duration::from_secs(7), false).unwrap().is_empty(),
        "private input queued for an absent writer produced a transport deadline");
    assert!(deliveries.try_recv().is_err());
    assert!(!recovery.state.lock().unwrap().connections.get(&client).unwrap().revoked);
    assert!(recovery.ticket(delivery).is_some());
    assert_eq!(
        held_capsule.delivery(),
        delivery,
        "queued event was retained"
    );
    assert!(inbox.taken.is_empty() && channels.ordered.try_recv().is_err());
    peer.write_all(b"p").unwrap();
    let mut byte = [0]; socket.read_exact(&mut byte).unwrap(); assert_eq!(byte, [b'p']);
}

#[test]
fn review_private_deadline_forced_unbound_revoke_still_ends_work() {
    let client = AuthorityClientId::from_raw(6203);
    let surface = SurfaceId::new(6203, 1);
    let delivery = AuthorityInputDeliveryId::from_raw(6203);
    let f = ordered_ingress_fixture(client, surface);
    f.ingress.submit(&f._keeper.lease(), button_to(surface, delivery, 272, true)).unwrap();
    let recovery = &f.private.broker.registry.input_recovery;
    assert_eq!(recovery.recover(Instant::now(), true).unwrap().len(), 1);
    let receipt = f.deliveries.try_recv().unwrap();
    assert_eq!(receipt.delivery, delivery);
    assert_eq!(receipt.outcome, XAuthorityInputDeliveryOutcome::EpochRevoked);
    assert_eq!(recovery.claim_execution(Some(delivery)), ExecutionClaim::Ended);
    assert!(f.deliveries.try_recv().is_err());
}

#[test]
fn review_private_deadline_forced_bound_revoke_respects_an_applied_claim() {
    let client = AuthorityClientId::from_raw(6204);
    let surface = SurfaceId::new(6204, 1);
    let delivery = AuthorityInputDeliveryId::from_raw(6204);
        let mut f = prepared_ordered_fixture(client);
    let PreparedOrderedFixture { keeper, runner, ingress, channels, deliveries, .. } = &mut f;
    let PrivatePreparedRunner { frontend, keyboards, watch, .. } = runner;
    let private = frontend.as_mut().expect("a live runner");
    let watch = watch.as_ref().expect("a sealed watch");
    let (mut socket, _peer) = UnixStream::pair().unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    private.broker.registry.input_recovery.attach(client, socket.try_clone().unwrap()).unwrap();
    let mut inbox = OrderedInbox::default();
    let (_held_cell, _held_capsule) = held_button(
        private,
        ingress,
        &keeper.lease(),
        keyboards,
        watch,
        &mut inbox,
        &channels.ordered,
        surface,
        6204,
    );
    let recovery = &private.broker.registry.input_recovery;
    assert_eq!(recovery.claim_execution(Some(delivery)), ExecutionClaim::Claimed);
    assert!(recovery.recover(Instant::now(), true).unwrap().is_empty());
    assert!(recovery.state.lock().unwrap().connections.get(&client).unwrap().revoked);
    let mut byte = [0]; assert_eq!(socket.read(&mut byte).unwrap(), 0);
    recovery.resolve_claim(Some(delivery), false);
    assert!(deliveries.try_recv().is_err(), "earlier application forbids pre-effect cancellation");
    assert!(recovery.ticket(delivery).is_some(), "delivery settlement remains owed");
}
