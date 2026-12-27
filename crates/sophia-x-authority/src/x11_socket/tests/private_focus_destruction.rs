// These controls enter the real runtime destruction methods and the existing
// connection teardown function; setup uses the same bind_runtime producer.
fn destruction_fixture() -> Fixture {
    let fixture = fixture();
    fixture
        .private
        .broker
        .registry
        .bind_runtime(&fixture.state.runtime)
        .unwrap();
    fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .prepare_input_focus_namespace(namespace());
    fixture
}

fn create_focus_test_window(fixture: &Fixture, target: XResourceId, parent: XResourceId) {
    let mut runtime = fixture.state.runtime.lock().unwrap();
    let response = runtime.apply(crate::XAuthorityRequestPacket {
        transaction: TransactionId::from_raw(811),
        namespace: namespace(),
        kind: crate::XAuthorityRequestKind::CreateWindow {
            window: target,
            surface: SurfaceId::new(u32::try_from(target.local.raw()).unwrap(), 1),
            geometry: Rect {
                x: 0,
                y: 0,
                width: 20,
                height: 20,
            },
            constraints: sophia_protocol::SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            generation: 1,
        },
    });
    assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
    runtime
        .set_window_parent(namespace(), target, parent)
        .unwrap();
    drop(runtime);
    // Parented first, then mapped: a window whose parent is not yet viewable
    // maps to Unviewable, which is a state no focus fixture wants to be in
    // by accident.
    map_focus_test_window(&fixture.state.runtime, target);
}

fn assert_destroyed_focus(fixture: &Fixture, old: &PrivateFocusClaim) {
    // Destroying the focus window reverts the focus, and these fixtures took
    // it through an Engine surface focus, whose revert_to is PointerRoot. The
    // protocol says a PointerRoot revert_to reverts to PointerRoot and keeps
    // itself, so the focus is the PointerRoot sentinel rather than the root
    // window. It read the root while destroy reset unconditionally and
    // ignored revert_to.
    let pointer_root = XResourceId::new(u64::from(crate::X_FOCUS_POINTER_ROOT), 1);
    assert_eq!(
        fixture
            .state
            .runtime
            .lock()
            .unwrap()
            .input_focus(namespace()),
        (pointer_root, crate::X_REVERT_TO_POINTER_ROOT)
    );
    assert_eq!(
        fixture.projection.load(Ordering::Acquire),
        pointer_root.local.raw()
    );
    let publication = fixture
        .private
        .broker
        .registry
        .private_applied
        .get()
        .unwrap()
        .publication
        .lock()
        .unwrap();
    assert!(publication.published);
    assert!(
        publication.focus.is_none(),
        "destroying focus publishes no key recipient"
    );
    assert!(publication.focus_generation > old.issued.generation);
    drop(publication);
    assert_eq!(fixture.focus_out(old), X11DependentFocusEffect::Superseded);
}

#[test]
fn real_destroyed_focused_window_retires_exact_publication_and_projection() {
    let fixture = destruction_fixture();
    let old = fixture.reserve(window());
    fixture
        .apply(&old, X11FocusChange::Surface { window: window() })
        .unwrap();
    fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .destroy_window(namespace(), window())
        .unwrap();
    assert_destroyed_focus(&fixture, &old);
    // A later private focus succeeds without a second preparation. Its
    // prepared-only setter cannot allocate a missing namespace map entry.
    let next = XResourceId::new(0x200253, 1);
    create_focus_test_window(&fixture, next, root());
    fixture
        .apply(
            &fixture.reserve(next),
            X11FocusChange::Surface { window: next },
        )
        .unwrap();
}

#[test]
fn real_destroyed_focus_suppresses_pending_core_focusin_and_republication() {
    let fixture = destruction_fixture();
    let (stream, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_millis(60)))
        .unwrap();
    let stream = X11ClientOutput::shared(stream, 0);
    let (output, mut pending) =
        core_change(&fixture, window(), &stream, &Arc::new(AtomicUsize::new(0)));
    assert!(!fixture.published());
    fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .destroy_window(namespace(), window())
        .unwrap();
    pending.records = Some(output.encoded_outputs(XByteOrder::LittleEndian));
    pending.write_output(&AtomicU16::new(1), 3).unwrap();
    assert_eq!(pending.emission, X11CoreFocusEmission::Superseded);
    let mut byte = [0];
    assert!(std::io::Read::read(&mut peer, &mut byte).is_err());
    assert!(fixture.published());
    assert!(
        fixture
            .private
            .broker
            .registry
            .private_applied
            .get()
            .unwrap()
            .publication
            .lock()
            .unwrap()
            .focus
            .is_none()
    );
}

#[test]
fn unrelated_window_destruction_preserves_applied_focus_generation() {
    let fixture = destruction_fixture();
    let other = XResourceId::new(0x200253, 1);
    create_focus_test_window(&fixture, other, root());
    let old = fixture.reserve(window());
    fixture
        .apply(&old, X11FocusChange::Surface { window: window() })
        .unwrap();
    let revision = fixture
        .private
        .broker
        .registry
        .private_applied
        .get()
        .unwrap()
        .publication
        .lock()
        .unwrap()
        .revision;
    fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .destroy_window(namespace(), other)
        .unwrap();
    let publication = fixture
        .private
        .broker
        .registry
        .private_applied
        .get()
        .unwrap()
        .publication
        .lock()
        .unwrap();
    assert!(publication.published);
    assert_eq!(publication.focus_generation, old.issued.generation);
    assert_eq!(publication.revision, revision);
    assert_eq!(publication.focus.unwrap().window, window());
    assert_eq!(
        fixture.projection.load(Ordering::Acquire),
        window().local.raw()
    );
}

#[test]
fn focused_descendant_destruction_enters_the_same_runtime_source() {
    let fixture = destruction_fixture();
    let child = XResourceId::new(0x200253, 1);
    create_focus_test_window(&fixture, child, window());
    let old = fixture.reserve(child);
    fixture
        .apply(&old, X11FocusChange::Surface { window: child })
        .unwrap();
    let destroyed = fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .destroy_window_subtree(namespace(), window())
        .unwrap();
    assert_eq!(destroyed.len(), 2);
    assert_destroyed_focus(&fixture, &old);
}

#[test]
fn real_client_resource_teardown_retires_focused_window_publication() {
    let fixture = destruction_fixture();
    let old = fixture.reserve(window());
    fixture
        .apply(&old, X11FocusChange::Surface { window: window() })
        .unwrap();
    let registered = XServerFrontendClientLease {
        client: client(),
        resource_id_range: crate::XWireClientResourceRange {
            base: 0x200000,
            mask: 0xffff,
        },
        close_down_mode: crate::XCloseDownMode::Destroy,
    };
    fixture.state.register_client(registered, namespace()).unwrap();
    let release = release_x11_client_lease_with_control(
        &fixture.state,
        namespace(),
        XServerFrontendClientLease {
            client: client(),
            resource_id_range: crate::XWireClientResourceRange {
                base: 0x200000,
                mask: 0xffff,
            },
            close_down_mode: crate::XCloseDownMode::Destroy,
        },
        &[],
        None,
    )
    .unwrap();
    assert_eq!(release.destroyed_windows, [window()]);
    assert_destroyed_focus(&fixture, &old);
}

/// A namespace's root cursor lasts as long as the namespace has a
/// connection or a retained range, and no longer. Another namespace on the
/// same listener neither keeps it nor loses its own.
#[test]
fn a_root_cursor_ends_with_its_namespaces_last_range_and_not_with_anothers() {
    let fixture = destruction_fixture();
    let root = XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
    let (ours, theirs) = (namespace(), NamespaceId::from_raw(0x7711));
    let lease = |client: u64, base: u32| XServerFrontendClientLease {
        client: AuthorityClientId::from_raw(client),
        resource_id_range: crate::XWireClientResourceRange { base, mask: 0xffff },
        close_down_mode: crate::XCloseDownMode::Destroy,
    };
    // Two of ours, one of which will leave a retained range, and one of theirs.
    fixture.state.register_client(lease(901, 0x200000), ours).unwrap();
    fixture.state.register_client(lease(902, 0x300000), ours).unwrap();
    fixture.state.register_client(lease(903, 0x400000), theirs).unwrap();
    {
        let mut runtime = fixture.state.runtime.lock().unwrap();
        runtime.create_cursor(ours, XResourceId::new(0x200260, 1), 1).unwrap();
        runtime.set_window_cursor(ours, root, 0x200260).unwrap();
        runtime.create_cursor(theirs, XResourceId::new(0x400260, 1), 1).unwrap();
        runtime.set_window_cursor(theirs, root, 0x400260).unwrap();
    }
    let shown = |namespace| {
        let runtime = fixture.state.runtime.lock().unwrap();
        (
            runtime.window_effective_cursor(namespace, root).is_some(),
            runtime.cursor_usage(namespace),
            runtime.cursor_namespace_accounts(),
        )
    };
    let release = |client: u64, namespace| {
        let lease = fixture.state.release_client(AuthorityClientId::from_raw(client)).unwrap();
        release_x11_client_lease_with_control(&fixture.state, namespace, lease, &[], None).unwrap();
    };

    // The client that made the cursor goes. Its FreeCursor-at-close ends
    // the identifier; the root keeps the cursor because 902 is still here.
    release(901, ours);
    assert_eq!(shown(ours), (true, (1, 0), 2));

    // 902 leaves a retained range, by the function its connection's end
    // uses: its connection is gone and its hold is not.
    let departed = fixture.state.release_client(AuthorityClientId::from_raw(902)).unwrap();
    retain_x11_client_range(&fixture.state, ours, &departed, &[], false, |_| Ok(())).unwrap();
    assert_eq!(shown(ours), (true, (1, 0), 2), "a retained range still owns the lifetime");

    // KillClient names a resource in the range: found, taken and freed by
    // the functions KillClient uses. Ours ends: the root lets go of the last
    // holder and the account goes with it.
    let retained = fixture
        .state
        .take_retained_range_for_resource(ours, XResourceId::new(0x300001, 1))
        .unwrap()
        .expect("the retained range is found by a resource in it");
    let mut output = XDispatchResult { response: None, outputs: Vec::new(), metadata_candidates: Vec::new() };
    free_x11_retained_range(&fixture.state, None, retained, TransactionId::from_raw(77), &mut output, &mut Vec::new(), &mut Vec::new()).unwrap();
    assert_eq!(shown(ours), (false, (0, 0), 1));
    assert_eq!(shown(theirs), (true, (1, 0), 1), "theirs is untouched while it is active");

    // A connection admitted now begins a new lifetime with no root cursor.
    fixture.state.register_client(lease(904, 0x500000), ours).unwrap();
    assert_eq!(shown(ours), (false, (0, 0), 1));

    release(903, theirs);
    assert_eq!(shown(theirs), (false, (0, 0), 0));
}

/// A receipt that cannot be written does not leave a hold behind it, and a
/// range that could not be recorded as retained is still there to be found.
#[test]
fn a_failed_receipt_neither_orphans_a_hold_nor_loses_a_retained_range() {
    let fixture = destruction_fixture();
    let root = XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
    let ours = namespace();
    let lease = |client: u64, base: u32| XServerFrontendClientLease {
        client: AuthorityClientId::from_raw(client),
        resource_id_range: crate::XWireClientResourceRange { base, mask: 0xffff },
        close_down_mode: crate::XCloseDownMode::Destroy,
    };
    let refused = || Err(X11SetupSocketError::new("receipt refused"));
    let holds = || fixture.state.clients.lock().unwrap().namespace_lifetimes.get(&ours).copied();
    let set_root = |cursor: u32| {
        let mut runtime = fixture.state.runtime.lock().unwrap();
        runtime.create_cursor(ours, XResourceId::new(u64::from(cursor), 1), 1).unwrap();
        runtime.set_window_cursor(ours, root, cursor).unwrap();
    };
    let root_shown = || fixture.state.runtime.lock().unwrap().window_effective_cursor(ours, root).is_some();

    // Destroyed, receipt refused: the error is reported and the hold is gone.
    fixture.state.register_client(lease(911, 0x200000), ours).unwrap();
    assert!(fixture.state.register_client(lease(911, 0x900000), ours).is_err(), "a duplicate is refused");
    assert_eq!(holds(), Some(1), "and it neither replaced the lease nor took a hold");
    set_root(0x200261);
    let departed = fixture.state.release_client(AuthorityClientId::from_raw(911)).unwrap();
    assert_eq!(departed.resource_id_range.base, 0x200000);
    // The fixture's window is in this range, and has a property.
    let property_count = || fixture.state.properties.lock().unwrap().properties_for_window(ours, window()).len();
    fixture
        .state
        .properties
        .lock()
        .unwrap()
        .apply_change(
            ours,
            crate::XPropertyChange {
                mode: crate::XPropertyMode::Replace,
                window: window(),
                property: 7,
                property_type: 8,
                format: 8,
                bytes: b"kept until the window goes".to_vec(),
            },
        )
        .unwrap();
    assert_eq!(property_count(), 1);
    let error = release_x11_client_range(&fixture.state, ours, departed, &[], |_, release| {
        assert_eq!(release.destroyed_windows, [window()]);
        refused()
    })
    .unwrap_err();
    assert!(error.to_string().contains("receipt refused"), "{error}");
    assert_eq!((holds(), root_shown()), (None, false));
    assert_eq!(property_count(), 0, "the destroyed window's properties went despite the refusal");

    // Retained, receipt refused: the error is reported, the hold stays and
    // the range it belongs to can be found and freed.
    fixture.state.register_client(lease(912, 0x300000), ours).unwrap();
    set_root(0x300261);
    let departed = fixture.state.release_client(AuthorityClientId::from_raw(912)).unwrap();
    assert!(retain_x11_client_range(&fixture.state, ours, &departed, &[], false, |_| refused()).is_err());
    assert_eq!((holds(), root_shown()), (Some(1), true));
    let retained = fixture
        .state
        .take_retained_range_for_resource(ours, XResourceId::new(0x300261, 1))
        .unwrap()
        .expect("the range is discoverable after the failed receipt");
    let again = lease(912, retained.range.base);
    release_x11_client_range(&fixture.state, retained.namespace, again, &[], |_, _| Ok(())).unwrap();
    assert_eq!((holds(), root_shown()), (None, false));

    // AllTemporary: the first range fails, the second is not attempted and
    // is not lost, and neither is attempted twice.
    let range = |client: u64, base: u32| XRetainedClientRange {
        client: AuthorityClientId::from_raw(client),
        namespace: ours,
        range: crate::XWireClientResourceRange { base, mask: 0xffff },
        temporary: true,
    };
    fixture.state.retain_client_range(range(921, 0x600000)).unwrap();
    fixture.state.retain_client_range(range(922, 0x700000)).unwrap();
    let taken = fixture.state.take_retained_temporary_ranges(ours).unwrap();
    let mut attempted = Vec::new();
    let failed = free_x11_retained_ranges(&fixture.state, taken, |retained| {
        attempted.push(retained.range.base);
        Err(X11SetupSocketError::new("first range failed"))
    });
    assert!(failed.unwrap_err().to_string().contains("first range failed"));
    assert_eq!(attempted, [0x600000]);
    let left = fixture.state.take_retained_temporary_ranges(ours).unwrap();
    assert_eq!(left.iter().map(|retained| (retained.range.base, retained.temporary)).collect::<Vec<_>>(), [(0x700000, true)]);

    // A range whose hold is missing is reported and resets nothing.
    fixture.state.register_client(lease(913, 0x400000), ours).unwrap();
    set_root(0x400261);
    fixture.state.clients.lock().unwrap().namespace_lifetimes.remove(&ours);
    let departed = fixture.state.release_client(AuthorityClientId::from_raw(913)).unwrap();
    let missing = release_x11_client_range(&fixture.state, ours, departed, &[], |_, _| Ok(()));
    assert!(missing.unwrap_err().to_string().contains("without a namespace hold"));
    assert!(root_shown(), "and the root was not reset on a count that was not there");
}

#[test]
fn interrupted_real_destruction_keeps_the_applied_publication_unavailable() {
    let fixture = destruction_fixture();
    let old = fixture.reserve(window());
    fixture
        .apply(&old, X11FocusChange::Surface { window: window() })
        .unwrap();
    let mut runtime = fixture.state.runtime.lock().unwrap();
    let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _authority = runtime.input_authority_mut();
        panic!("make the real destruction's query cleanup unavailable");
    }));
    assert!(poisoned.is_err());
    let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.destroy_window(namespace(), window()).unwrap();
    }));
    assert!(interrupted.is_err());
    assert!(
        !fixture.published(),
        "native unwind must not leave the old focus readable"
    );
}

#[test]
fn unreadable_focus_authority_refuses_real_destruction_with_typed_error() {
    let fixture = destruction_fixture();
    let old = fixture.reserve(window());
    fixture
        .apply(&old, X11FocusChange::Surface { window: window() })
        .unwrap();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _common = fixture.private.controller.common.lock().unwrap();
        panic!("authority unavailable before destruction");
    }));
    let error = fixture
        .state
        .runtime
        .lock()
        .unwrap()
        .destroy_window(namespace(), window())
        .unwrap_err();
    assert_eq!(
        error,
        crate::XAuthorityRuntimeError::FocusAuthorityUnavailable
    );
    assert!(
        fixture
            .state
            .runtime
            .lock()
            .unwrap()
            .window_geometry(namespace(), window())
            .is_ok()
    );
    assert_eq!(
        crate::x_error_from_runtime(error, 1, 4, 0, window().local.raw() as u32).code,
        crate::XErrorCode::BadImplementation
    );
    let response = crate::XAuthorityResponsePacket::rejected(TransactionId::from_raw(915), error);
    let frame = crate::encode_x_authority_response_frame(&response).unwrap();
    assert_eq!(
        crate::decode_x_authority_response_frame(&frame)
            .unwrap()
            .outcome,
        response.outcome
    );
}

#[test]
fn unprepared_private_focus_refuses_before_any_runtime_or_projection_mutation() {
    let fixture = fixture_with_focus_preparation(false);
    let error = fixture
        .apply(
            &fixture.reserve(window()),
            X11FocusChange::Surface { window: window() },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        X11FocusApplyError::Runtime(crate::XAuthorityRuntimeError::FocusAuthorityUnavailable)
    ));
    assert_eq!(
        fixture
            .state
            .runtime
            .lock()
            .unwrap()
            .input_focus(namespace()),
        (root(), 1)
    );
    assert_eq!(
        fixture.projection.load(Ordering::Acquire),
        root().local.raw()
    );
    assert!(!fixture.published());
}

/// What the pointer shows is answered once per change, for the Session's
/// context: a new context is always answered, an unchanged cursor is not
/// answered twice, and a grab whose cursor this authority did not keep
/// cannot leave an application's cursor showing.
#[test]
fn the_pointer_cursor_is_answered_once_per_change_and_never_stale_under_a_grab() {
    let fixture = destruction_fixture();
    let registry = &fixture.private.broker.registry;
    let runtime = &fixture.state.runtime;
    let ns = namespace();
    let root = XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
    let (top, child) = (XResourceId::new(0x200270, 1), XResourceId::new(0x200271, 1));
    let surface = SurfaceId::new(0x270, 1);
    for (window, parent, x, width) in [(top, root, 0, 100), (child, top, 50, 50)] {
        let mut runtime = runtime.lock().unwrap();
        let response = runtime.apply(crate::XAuthorityRequestPacket {
            transaction: TransactionId::from_raw(812),
            namespace: ns,
            kind: crate::XAuthorityRequestKind::CreateWindow {
                window,
                surface: SurfaceId::new(u32::try_from(window.local.raw()).unwrap(), 1),
                geometry: Rect { x, y: 0, width, height: 100 },
                constraints: sophia_protocol::SurfaceConstraints { min_size: None, max_size: None },
                generation: 1,
            },
        });
        assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
        runtime.set_window_parent(ns, window, parent).unwrap();
        drop(runtime);
        map_focus_test_window(runtime_of(&fixture), window);
    }
    registry.register_surface(client(), ns, surface, top).unwrap();
    {
        let mut runtime = runtime.lock().unwrap();
        let font = XResourceId::new(0x200272, 1);
        runtime.open_named_font(ns, font, "cursor", 1).unwrap();
        runtime.create_glyph_cursor(ns, XResourceId::new(0x200273, 1), (font, Some(font)), (60, 61), 1).unwrap();
        runtime.create_cursor(ns, XResourceId::new(0x200274, 1), 1).unwrap();
    }
    let at = |target: SurfaceId, x: f64, kind| sophia_protocol::RoutedInputRequest {
        serial: 1,
        seat: sophia_protocol::SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(1),
        time_msec: 0,
        target_surface: target,
        global_position: sophia_protocol::Point { x, y: 10.0 },
        local_position: sophia_protocol::Point { x, y: 10.0 },
        kind,
    };
    let motion = sophia_protocol::InputEventKind::PointerMotion;
    let answer = || registry.resolve_pointer_cursor(runtime).unwrap();
    let identity = |raw: u64| runtime.lock().unwrap().cursor_object(ns, XResourceId::new(raw, 1)).unwrap().identity().raw();
    let (hand, plain) = (identity(0x200273), identity(0x200274));
    use sophia_protocol::AuthorityCursorAppearance::{Named, Unresolved};

    assert!(answer().is_none(), "nothing is answered before the Session gives a context");
    registry.mark_pointer_cursor_dirty();
    assert!(answer().is_none(), "and a change with no context is not one");

    // A context over a tree with no cursor: answered, as the Session's own.
    registry.set_pointer_cursor_context(&at(surface, 10.0, motion), 1).unwrap();
    let first = answer().expect("a new context is answered");
    assert_eq!((first.context.generation, first.identity, first.appearance), (1, 0, Unresolved));
    assert!(answer().is_none(), "once");

    // The top-level takes the hand while the pointer is still.
    runtime.lock().unwrap().set_window_cursor(ns, top, 0x200273).unwrap();
    assert!(answer().is_none(), "nothing is resolved until something says it may have changed");
    registry.mark_pointer_cursor_dirty();
    let shown = answer().expect("the attribute changed under a still pointer");
    assert_eq!((shown.identity, shown.appearance), (hand, Named("hand2")));
    registry.mark_pointer_cursor_dirty();
    assert!(answer().is_none(), "a change that changed nothing is not answered");

    // A change made while an answer is being read is not lost to that
    // reading: the flag was taken first, so the change sets it again.
    registry.mark_pointer_cursor_dirty();
    let wanted = registry.take_pointer_cursor_demand().unwrap().unwrap();
    let sampled = registry.sample_pointer_cursor(wanted, runtime).unwrap();
    runtime.lock().unwrap().set_window_cursor(ns, top, 0x200274).unwrap();
    registry.mark_pointer_cursor_dirty();
    assert!(registry.settle_pointer_cursor(wanted, sampled).unwrap().is_none(), "the hand was already answered");
    assert_eq!(answer().map(|cursor| cursor.identity), Some(plain), "the change made during the reading");
    runtime.lock().unwrap().set_window_cursor(ns, top, 0x200273).unwrap();
    registry.mark_pointer_cursor_dirty();
    assert_eq!(answer().map(|cursor| cursor.identity), Some(hand));

    // Motion into the child, which inherits: the same cursor, no answer.
    registry.observe_pointer_cursor_route(&at(surface, 60.0, motion), crate::AuthorityRoutedInputOrigin::Physical).unwrap();
    assert!(answer().is_none());
    // The child takes its own while the pointer is still inside it.
    runtime.lock().unwrap().set_window_cursor(ns, child, 0x200274).unwrap();
    registry.mark_pointer_cursor_dirty();
    assert_eq!(answer().map(|cursor| (cursor.identity, cursor.appearance)), Some((plain, Unresolved)));
    // Motion for another surface moves nothing; motion back out does.
    registry.observe_pointer_cursor_route(&at(SurfaceId::new(0x999, 1), 10.0, motion), crate::AuthorityRoutedInputOrigin::Physical).unwrap();
    assert!(answer().is_none());
    registry.observe_pointer_cursor_route(&at(surface, 10.0, motion), crate::AuthorityRoutedInputOrigin::Physical).unwrap();
    assert_eq!(answer().map(|cursor| cursor.identity), Some(hand));

    // Motion on another seat, and synthetic motion, which did not move the
    // presented pointer, leave the point where it is.
    let mut other_seat = at(surface, 60.0, motion);
    other_seat.seat = sophia_protocol::SeatId::from_raw(2);
    registry.observe_pointer_cursor_route(&other_seat, crate::AuthorityRoutedInputOrigin::Physical).unwrap();
    registry.observe_pointer_cursor_route(&at(surface, 60.0, motion), crate::AuthorityRoutedInputOrigin::Synthetic).unwrap();
    registry.mark_pointer_cursor_dirty();
    assert!(answer().is_none(), "still over the top-level, not the child");

    // A new generation over the same cursor is still answered.
    registry.set_pointer_cursor_context(&at(surface, 10.0, motion), 2).unwrap();
    assert_eq!(answer().map(|cursor| (cursor.context.generation, cursor.identity)), Some((2, hand)));

    // From here no grab change is marked by hand: installing or ending the
    // grab is itself what says the answer may have changed.
    // The runtime shares the registry's input authority, as every service
    // start arranges.
    runtime.lock().unwrap().set_input_authority(registry.input_authority.clone());
    // A grab on the child that asked for no cursor: outside the child, the
    // pointer shows the child's.
    let grab = crate::XActiveInputGrab {
        owner: client().raw(),
        window: child,
        owner_events: false,
        pointer_mode: 1,
        keyboard_mode: 1,
        event_mask: 0,
        xi_event_mask: [0; 8],
        xi_event_mask_words: 0,
        route_lease: None,
    };
    let regrab = |choice| {
        let runtime = runtime.lock().unwrap();
        let mut authority = runtime.input_authority_mut();
        authority.ungrab_pointer(ns, client().raw());
        authority.grab_pointer_showing(ns, grab, choice).unwrap();
        drop(authority);
        drop(runtime);
        };
    regrab(crate::XGrabCursorChoice::None);
    assert_eq!(answer().map(|cursor| cursor.identity), Some(plain));
    // A grab with a cursor of its own, and one whose request was not kept:
    // the Session's cursor, not the hand that was showing.
    regrab(crate::XGrabCursorChoice::Supplied);
    assert_eq!(answer().map(|cursor| (cursor.identity, cursor.appearance)), Some((0, Unresolved)));
    regrab(crate::XGrabCursorChoice::None);
    assert_eq!(answer().map(|cursor| cursor.identity), Some(plain));
    {
        let runtime = runtime.lock().unwrap();
        let mut authority = runtime.input_authority_mut();
        authority.ungrab_pointer(ns, client().raw());
        authority.grab_pointer(ns, grab).unwrap();
    }
    assert_eq!(answer().map(|cursor| cursor.identity), Some(0), "an unrecorded grab is not assumed to have said None");
    runtime.lock().unwrap().input_authority_mut().ungrab_pointer(ns, client().raw());
    assert_eq!(answer().map(|cursor| cursor.identity), Some(hand));

    // The surface stops being routed: the Session's cursor.
    registry.remove_surface(surface).unwrap();
    registry.mark_pointer_cursor_dirty();
    assert_eq!(answer().map(|cursor| (cursor.identity, cursor.appearance)), Some((0, Unresolved)));
}

fn runtime_of(fixture: &Fixture) -> &XRuntimeMutex {
    &fixture.state.runtime
}

/// XFIXES CursorNotify follows the cursor the Session is told to show
/// (t353): once per change of cursor, to the watchers of the namespace whose
/// window shows it, carrying the serial GetCursorImage reports and the name
/// SetCursorName gave. A retired client hears nothing more.
#[test]
fn cursor_watchers_hear_each_change_of_the_shown_cursor_in_their_namespace() {
    let fixture = destruction_fixture();
    let registry = &fixture.private.broker.registry;
    let runtime = &fixture.state.runtime;
    let ns = namespace();
    let root = XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
    let top = XResourceId::new(0x200280, 1);
    let surface = SurfaceId::new(0x280, 1);
    {
        let mut runtime = runtime.lock().unwrap();
        let response = runtime.apply(crate::XAuthorityRequestPacket {
            transaction: TransactionId::from_raw(813),
            namespace: ns,
            kind: crate::XAuthorityRequestKind::CreateWindow {
                window: top,
                surface,
                geometry: Rect { x: 0, y: 0, width: 100, height: 100 },
                constraints: sophia_protocol::SurfaceConstraints { min_size: None, max_size: None },
                generation: 1,
            },
        });
        assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
        runtime.set_window_parent(ns, top, root).unwrap();
    }
    map_focus_test_window(runtime_of(&fixture), top);
    registry.register_surface(client(), ns, surface, top).unwrap();
    let (hand, plain) = (XResourceId::new(0x200283, 1), XResourceId::new(0x200284, 1));
    {
        let mut runtime = runtime.lock().unwrap();
        let font = XResourceId::new(0x200282, 1);
        runtime.open_named_font(ns, font, "cursor", 1).unwrap();
        runtime.create_glyph_cursor(ns, hand, (font, Some(font)), (60, 61), 1).unwrap();
        runtime.create_cursor(ns, plain, 1).unwrap();
        runtime.cursor_object(ns, hand).unwrap().set_name(77, "hand2".to_owned());
    }
    let watcher = AuthorityClientId::from_raw(91);
    let stranger = AuthorityClientId::from_raw(92);
    let (_watch, watch_channels) = registry.register_client(watcher).unwrap();
    let (_stranger, stranger_channels) = registry.register_client(stranger).unwrap();
    registry.select_xfixes_cursor_input(watcher, ns, root, 1).unwrap();
    registry.select_xfixes_cursor_input(stranger, NamespaceId::from_raw(4242), root, 1).unwrap();

    let at = sophia_protocol::RoutedInputRequest {
        serial: 1,
        seat: sophia_protocol::SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(1),
        time_msec: 0,
        target_surface: surface,
        global_position: sophia_protocol::Point { x: 10.0, y: 10.0 },
        local_position: sophia_protocol::Point { x: 10.0, y: 10.0 },
        kind: sophia_protocol::InputEventKind::PointerMotion,
    };
    let show = |cursor: XResourceId| {
        runtime.lock().unwrap().set_window_cursor(ns, top, u32::try_from(cursor.local.raw()).unwrap()).unwrap();
        registry.mark_pointer_cursor_dirty();
        registry.resolve_pointer_cursor(runtime).unwrap()
    };
    let serial = |cursor: XResourceId| runtime.lock().unwrap().cursor_object(ns, cursor).unwrap().identity().raw() as u32;

    // A context with no cursor anywhere shows the Session's own: no notify.
    registry.set_pointer_cursor_context(&at, 1).unwrap();
    assert!(registry.resolve_pointer_cursor(runtime).unwrap().is_some());
    assert!(watch_channels.protocol.try_recv().is_err());

    assert!(show(hand).is_some());
    assert!(matches!(
        watch_channels.protocol.try_recv().unwrap(),
        crate::XClientEvent::XfixesCursorNotify { window, serial: s, name: 77, .. }
            if window == root && s == serial(hand)
    ));
    registry.mark_pointer_cursor_dirty();
    assert!(registry.resolve_pointer_cursor(runtime).unwrap().is_none());
    assert!(watch_channels.protocol.try_recv().is_err(), "the same cursor is not a change");

    assert!(show(plain).is_some());
    assert!(matches!(
        watch_channels.protocol.try_recv().unwrap(),
        crate::XClientEvent::XfixesCursorNotify { serial: s, name: 0, .. } if s == serial(plain)
    ));
    assert!(stranger_channels.protocol.try_recv().is_err(), "another namespace's watcher is never told");

    registry.remove_xfixes_selection_client(watcher).unwrap();
    assert!(show(hand).is_some());
    assert!(watch_channels.protocol.try_recv().is_err(), "a retired client hears nothing more");
}
