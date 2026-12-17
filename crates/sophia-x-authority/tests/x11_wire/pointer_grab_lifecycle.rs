fn grab_control(
    owner: &XAuthorityExplicitPointerGrabOwner,
) -> AuthorityExplicitPointerGrabRequest {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(request) = owner.try_recv() {
            return request;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "missing explicit-grab request"
        );
        std::thread::yield_now();
    }
}

#[test]
fn explicit_grab_replaces_the_wire_clients_click_and_survives_later_buttons() {
    use sophia_protocol::{ApplicationRouteLeaseId, ApplicationRouteLeaseIdentity};
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let (grabs, engine) =
            x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
        let mut f = Fixture::with_grabs(true, Some(grabs));
        let mut owner = f.connect(order);
        let top = owner.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
        let surface = f.surface(&mut owner, top);
        let click = ApplicationRouteLeaseIdentity {
            id: ApplicationRouteLeaseId::from_raw(8),
            seat: SeatId::from_raw(1),
            frontend_sequence: 1,
            control_epoch: 1,
        };
        f.lease = Some(click);
        f.route(
            surface,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
        );
        let confirmation = f
            .lease_updates
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        assert_eq!(confirmation.identity, click);
        assert_eq!(confirmation.kind, AuthorityRouteLeaseUpdateKind::Confirmed);

        owner.start_grab(top, false);
        let request = grab_control(&engine);
        assert_eq!(request.admission, confirmation.admission);
        assert_eq!(
            request.kind,
            AuthorityExplicitPointerGrabRequestKind::Prepare {
                anchor: AuthorityExplicitPointerGrabAnchor::Surface(surface),
                replaces: Some(click),
                after_observation: match request.kind {
                    AuthorityExplicitPointerGrabRequestKind::Prepare {
                        after_observation, ..
                    } => {
                        assert!(after_observation.is_some());
                        after_observation
                    }
                    _ => unreachable!(),
                },
                control_epoch: 1,
            }
        );
        let explicit = ApplicationRouteLeaseIdentity {
            id: ApplicationRouteLeaseId::from_raw(9),
            frontend_sequence: 2,
            ..click
        };
        engine
            .respond(
                request.id,
                AuthorityExplicitPointerGrabResponse::Prepared(explicit),
            )
            .unwrap();
        let activation = grab_control(&engine);
        assert_eq!(
            activation.kind,
            AuthorityExplicitPointerGrabRequestKind::Activate { identity: explicit }
        );
        engine
            .respond(
                activation.id,
                AuthorityExplicitPointerGrabResponse::Activated,
            )
            .unwrap();
        assert_eq!(&owner.reply()[..2], &[1, 0]);
        f.lease = Some(explicit);

        // Releasing the initiating button, then clicking again, must not
        // produce automatic lease releases or lose the explicit identity.
        for pressed in [false, true, false, true, false] {
            f.route(
                surface,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed,
                },
            );
        }
        f.route_barrier(surface);
        assert!(f.lease_updates.try_recv().is_err());
        owner.start_grab(top, false);
        let regrab = grab_control(&engine);
        assert_eq!(
            regrab.kind,
            AuthorityExplicitPointerGrabRequestKind::Prepare {
                anchor: AuthorityExplicitPointerGrabAnchor::Surface(surface),
                replaces: Some(explicit),
                after_observation: match regrab.kind {
                    AuthorityExplicitPointerGrabRequestKind::Prepare {
                        after_observation, ..
                    } => {
                        assert!(after_observation.is_some());
                        after_observation
                    }
                    _ => unreachable!(),
                },
                control_epoch: 1,
            }
        );
        engine
            .respond(
                regrab.id,
                AuthorityExplicitPointerGrabResponse::Rejected(
                    AuthorityExplicitPointerGrabRejection::AlreadyOwned,
                ),
            )
            .unwrap();
        assert_eq!(&owner.reply()[..2], &[1, 1]);

        let mut ungrab = vec![27, 0];
        push_u16(&mut ungrab, order, 2);
        push_u32(&mut ungrab, order, 0);
        owner.stream.write_all(&ungrab).unwrap();
        let release = grab_control(&engine);
        assert_eq!(
            release.kind,
            AuthorityExplicitPointerGrabRequestKind::BeginRelease { identity: explicit }
        );
        engine
            .respond(
                release.id,
                AuthorityExplicitPointerGrabResponse::ReleaseReady,
            )
            .unwrap();
        let finish = grab_control(&engine);
        assert_eq!(
            finish.kind,
            AuthorityExplicitPointerGrabRequestKind::FinishRelease { identity: explicit }
        );
        engine
            .respond(finish.id, AuthorityExplicitPointerGrabResponse::Released)
            .unwrap();
        owner.barrier();
    }
}

#[test]
fn explicit_grab_waits_without_authority_locks_and_names_only_published_observations() {
    let (grabs, engine) = x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
    let mut f = Fixture::with_grabs(true, Some(grabs));
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(&mut client, top);
    let _child = client.window(top, (10, 10, 40, 40));
    let last_published = f
        .transactions
        .try_iter()
        .last()
        .expect("child lifecycle publishes observations")
        .transaction;
    // GetInputFocus consumes transaction tickets without publishing a batch.
    for _ in 0..3 {
        client.barrier();
    }
    assert!(f.transactions.try_recv().is_err());
    client.start_grab(top, false);
    let prepare = grab_control(&engine);
    assert!(
        matches!(prepare.kind, AuthorityExplicitPointerGrabRequestKind::Prepare {
        after_observation: Some(receipt), ..
    } if receipt == last_published)
    );
    f.route_barrier(surface);
    assert!(
        !engine.is_cancelled(prepare.id).unwrap(),
        "control writer must acquire runtime while Prepare waits"
    );
    let identity = sophia_protocol::ApplicationRouteLeaseIdentity {
        id: sophia_protocol::ApplicationRouteLeaseId::from_raw(81),
        seat: SeatId::from_raw(1),
        frontend_sequence: 1,
        control_epoch: 1,
    };
    assert_eq!(
        engine
            .respond(
                prepare.id,
                AuthorityExplicitPointerGrabResponse::Prepared(identity)
            )
            .unwrap(),
        XAuthorityExplicitPointerGrabResponseDisposition::Delivered
    );
    let activation = grab_control(&engine);
    f.route_barrier(surface);
    assert!(
        !engine.is_cancelled(activation.id).unwrap(),
        "activation also releases runtime"
    );
    engine
        .respond(
            activation.id,
            AuthorityExplicitPointerGrabResponse::Activated,
        )
        .unwrap();
    assert_eq!(&client.reply()[..2], &[1, 0]);
    client.window_request(27, 0);
    let release = grab_control(&engine);
    f.route_barrier(surface);
    assert!(!engine.is_cancelled(release.id).unwrap());
    engine
        .respond(
            release.id,
            AuthorityExplicitPointerGrabResponse::ReleaseReady,
        )
        .unwrap();
    let finish = grab_control(&engine);
    f.route_barrier(surface);
    assert!(!engine.is_cancelled(finish.id).unwrap());
    engine
        .respond(finish.id, AuthorityExplicitPointerGrabResponse::Released)
        .unwrap();
    client.barrier();
}

#[test]
fn explicit_grab_timeout_refuses_the_grab_and_keeps_the_client_alive() {
    let (grabs, engine) = x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
    let mut f = Fixture::with_grabs(true, Some(grabs));
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    f.surface(&mut client, top);
    client.start_grab(top, false);
    let prepare = grab_control(&engine);
    assert_eq!(&client.reply()[..2], &[1, 1]);
    assert!(engine.is_cancelled(prepare.id).unwrap());
    assert_eq!(
        engine
            .respond(
                prepare.id,
                AuthorityExplicitPointerGrabResponse::Rejected(
                    AuthorityExplicitPointerGrabRejection::Stale
                )
            )
            .unwrap(),
        XAuthorityExplicitPointerGrabResponseDisposition::Cancelled
    );
    client.barrier();
}

#[test]
fn explicit_grab_activation_cannot_cross_a_security_epoch() {
    let (grabs, engine) = x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
    let mut f = Fixture::with_grabs(true, Some(grabs));
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(&mut client, top);
    client.start_grab(top, false);
    let prepare = grab_control(&engine);
    let identity = sophia_protocol::ApplicationRouteLeaseIdentity {
        id: sophia_protocol::ApplicationRouteLeaseId::from_raw(82),
        seat: SeatId::from_raw(1),
        frontend_sequence: 1,
        control_epoch: 1,
    };
    engine
        .respond(
            prepare.id,
            AuthorityExplicitPointerGrabResponse::Prepared(identity),
        )
        .unwrap();
    let activation = grab_control(&engine);
    assert!(f.input.advance_control_epoch(2));
    f.route_barrier(surface);
    engine
        .respond(
            activation.id,
            AuthorityExplicitPointerGrabResponse::Activated,
        )
        .unwrap();
    let abort = grab_control(&engine);
    assert_eq!(
        abort.kind,
        AuthorityExplicitPointerGrabRequestKind::Abort { identity }
    );
    engine
        .respond(abort.id, AuthorityExplicitPointerGrabResponse::Aborted)
        .unwrap();
    assert_eq!(&client.reply()[..2], &[1, 1]);
    client.barrier();
}

#[test]
fn failed_grab_release_resolves_its_ticket_before_cleanup_and_peer_requests() {
    for fail_after_dispatch in [false, true] {
        let (grabs, engine) =
            x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
        let mut f = Fixture::with_grabs(true, Some(grabs));
        let mut client = f.connect(XByteOrder::LittleEndian);
        let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
        let surface = f.surface(&mut client, top);
        let mut peer = f.connect(XByteOrder::LittleEndian);
        peer.barrier();
        client.start_grab(top, false);
        let prepare = grab_control(&engine);
        let identity = sophia_protocol::ApplicationRouteLeaseIdentity {
            id: sophia_protocol::ApplicationRouteLeaseId::from_raw(91),
            seat: SeatId::from_raw(1),
            frontend_sequence: 1,
            control_epoch: 1,
        };
        engine
            .respond(
                prepare.id,
                AuthorityExplicitPointerGrabResponse::Prepared(identity),
            )
            .unwrap();
        let activation = grab_control(&engine);
        engine
            .respond(
                activation.id,
                AuthorityExplicitPointerGrabResponse::Activated,
            )
            .unwrap();
        assert_eq!(&client.reply()[..2], &[1, 0]);
        client.window_request(27, 0);
        let mut release = grab_control(&engine);
        if fail_after_dispatch {
            engine
                .respond(
                    release.id,
                    AuthorityExplicitPointerGrabResponse::ReleaseReady,
                )
                .unwrap();
            release = grab_control(&engine);
            assert_eq!(
                release.kind,
                AuthorityExplicitPointerGrabRequestKind::FinishRelease { identity }
            );
        }
        engine
            .respond(
                release.id,
                AuthorityExplicitPointerGrabResponse::Rejected(
                    AuthorityExplicitPointerGrabRejection::Invalid,
                ),
            )
            .unwrap();
        // The failed request must account its ticket before the same worker's
        // cleanup allocates another. Otherwise cleanup and every later producer
        // wait forever behind the absent ticket.
        loop {
            let batch = f
                .transactions
                .recv_timeout(Duration::from_secs(2))
                .expect("failed client cleanup must publish without an egress hole");
            if batch.removed_surfaces.contains(&surface) {
                break;
            }
        }
        peer.barrier();
    }
}

/// With the Session's explicit-grab control in place, XIGrabDevice on the
/// master keyboard (GTK3 menus, t356) takes no pointer route: it is granted
/// with status 0 in byte 8, sends nothing to the Engine, and releases on
/// XIUngrabDevice. It used to be refused with status 1, written in byte 1
/// where libXi does not read it.
#[test]
fn xi_keyboard_grab_needs_no_pointer_route_and_answers_in_byte_8() {
    let (grabs, engine) = x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
    let mut f = Fixture::with_grabs(true, Some(grabs));
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut client = f.connect(order);
        let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
        f.surface(&mut client, top);
        let mut request = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_GRAB_DEVICE_MINOR_OPCODE];
        push_u16(&mut request, order, 8);
        push_u32(&mut request, order, top);
        push_u32(&mut request, order, 0);
        push_u32(&mut request, order, 0);
        push_u16(&mut request, order, 3);
        request.extend_from_slice(&[1, 1, 0, 0]);
        push_u16(&mut request, order, 2);
        request.extend_from_slice(&0x7fc_u32.to_le_bytes());
        request.extend_from_slice(&[0; 4]);
        client.stream.write_all(&request).unwrap();
        let reply = client.reply();
        assert_eq!((reply[0], reply[1], reply[8]), (1, X_INPUT_GRAB_DEVICE_MINOR_OPCODE, 0), "{order:?}");
        assert!(engine.try_recv().is_err(), "{order:?}: a keyboard grab asked for a pointer route");
        let mut ungrab = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_UNGRAB_DEVICE_MINOR_OPCODE];
        push_u16(&mut ungrab, order, 3);
        push_u32(&mut ungrab, order, 0);
        push_u16(&mut ungrab, order, 3);
        push_u16(&mut ungrab, order, 0);
        client.stream.write_all(&ungrab).unwrap();
        client.barrier();
    }
}
