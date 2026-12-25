// Tickets are allocated before the runtime lock, so a draw can run before a
// raster requirement whose ticket is lower and reach Session after it. That
// draw names no variant, so Session may drop the variant's buffer (t018).

/// A window with one line drawn under ticket 3, then a 0.75 variant
/// created under `requirement_ticket`. Returns the variant's handle.
fn line_then_variant(
    namespace: NamespaceId,
    window: u32,
    requirement_ticket: u64,
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
    properties: &mut XPropertyTable,
) -> u64 {
    let order = XByteOrder::LittleEndian;
    let gc = window + 1;
    put_image_dispatch(
        namespace,
        1,
        1,
        &create_window_request(order, window, 0, 0, 80, 40),
        runtime,
        atoms,
        properties,
    );
    put_image_dispatch(
        namespace,
        2,
        55,
        &create_gc_values_request(
            order,
            gc,
            window,
            u32::from(X_GX_COPY),
            u32::MAX,
            0x00ff_ffff,
            0,
            0,
            0,
        ),
        runtime,
        atoms,
        properties,
    );
    draw_line(namespace, window, 3, 10, runtime, atoms, properties);
    let response = expect_satisfied_raster(
        runtime
            .apply_surface_raster_requirements(
                TransactionId::from_raw(requirement_ticket),
                &density_requirement(SurfaceId::new(window, 1), 2, &[750]),
            )
            .unwrap(),
        "the 0.75 class must replay from the journal",
    );
    let variants = response.transaction.content.variants();
    let BufferSource::CpuBuffer { handle } = variants[1].source else {
        panic!("a density variant is a CPU buffer");
    };
    assert!(
        whole(&response.cpu_buffer_updates, handle),
        "a new variant must be published whole"
    );
    handle
}

/// Draws one line under ticket `sequence` and returns its updates.
fn draw_line(
    namespace: NamespaceId,
    window: u32,
    sequence: u16,
    y: i16,
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
    properties: &mut XPropertyTable,
) -> Vec<AuthorityCpuBufferUpdate> {
    put_image_dispatch(
        namespace,
        sequence,
        65,
        &poly_line_request(
            XByteOrder::LittleEndian,
            window,
            window + 1,
            &[(2, y), (70, y)],
        ),
        runtime,
        atoms,
        properties,
    );
    runtime.take_cpu_buffer_updates()
}

fn whole(updates: &[AuthorityCpuBufferUpdate], handle: u64) -> bool {
    updates
        .iter()
        .any(|update| matches!(update, AuthorityCpuBufferUpdate::Replace(buffer) if buffer.handle == handle))
}

#[test]
fn a_variant_overtaken_by_an_earlier_draw_is_sent_whole_by_the_next_draw() {
    let (mut runtime, mut atoms, mut properties) = (
        XAuthorityRuntime::new(),
        XAtomTable::new(),
        XPropertyTable::new(),
    );
    let (namespace, window) = (NamespaceId::from_raw(170), 0x231001);
    // The requirement's ticket is below the draw that already ran (3).
    let variant = line_then_variant(
        namespace,
        window,
        2,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );

    let next = draw_line(
        namespace,
        window,
        4,
        20,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    assert!(
        whole(&next, variant),
        "the next draw must carry the whole variant: {next:?}"
    );

    let later = draw_line(
        namespace,
        window,
        5,
        30,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    assert!(
        !whole(&later, variant),
        "once resent, later draws patch again"
    );
    assert!(
        later.iter().any(|update| update.handle() == variant),
        "the variant still follows draws"
    );
}

#[test]
fn a_variant_created_in_ticket_order_is_only_patched() {
    let (mut runtime, mut atoms, mut properties) = (
        XAuthorityRuntime::new(),
        XAtomTable::new(),
        XPropertyTable::new(),
    );
    let (namespace, window) = (NamespaceId::from_raw(171), 0x232001);
    let variant = line_then_variant(
        namespace,
        window,
        5,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );

    let next = draw_line(
        namespace,
        window,
        9,
        20,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    assert!(
        !whole(&next, variant),
        "no resend is owed in ticket order: {next:?}"
    );
    assert!(next.iter().any(|update| update.handle() == variant));
}

#[test]
fn a_repeated_requirement_resends_an_overtaken_variant_once() {
    let (mut runtime, mut atoms, mut properties) = (
        XAuthorityRuntime::new(),
        XAtomTable::new(),
        XPropertyTable::new(),
    );
    let (namespace, window) = (NamespaceId::from_raw(172), 0x233001);
    let variant = line_then_variant(
        namespace,
        window,
        2,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );

    let again = |runtime: &mut XAuthorityRuntime, ticket: u64| {
        expect_satisfied_raster(
            runtime
                .apply_surface_raster_requirements(
                    TransactionId::from_raw(ticket),
                    &density_requirement(SurfaceId::new(window, 1), 3, &[750]),
                )
                .unwrap(),
            "the retained class is still satisfied",
        )
        .cpu_buffer_updates
    };
    assert!(
        whole(&again(&mut runtime, 9_980), variant),
        "Session may have dropped it"
    );
    assert!(again(&mut runtime, 9_981).is_empty(), "and it is sent once");
}

#[test]
fn a_draw_still_holding_an_earlier_ticket_carries_the_variant_whole() {
    let (mut runtime, mut atoms, mut properties) = (
        XAuthorityRuntime::new(),
        XAtomTable::new(),
        XPropertyTable::new(),
    );
    let (namespace, window) = (NamespaceId::from_raw(173), 0x234001);
    // In order so far: the draw ran under 3, the variant is born under 50.
    let variant = line_then_variant(
        namespace,
        window,
        50,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );

    // This draw took ticket 4 before the requirement took 50 and ran after
    // it, so Session sees it first and has not been sent the variant yet.
    let early = draw_line(
        namespace,
        window,
        4,
        20,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    assert!(whole(&early, variant), "{early:?}");
    assert_eq!(
        early
            .iter()
            .filter(|update| update.handle() == variant)
            .count(),
        1,
        "and no patch Session could not apply"
    );

    let later = draw_line(
        namespace,
        window,
        60,
        30,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    assert!(!whole(&later, variant), "from then on, draws patch");
    assert!(later.iter().any(|update| update.handle() == variant));
}

#[test]
fn a_draw_after_an_unseen_pixmap_present_carries_the_variant_whole() {
    let (mut runtime, mut atoms, mut properties) = (
        XAuthorityRuntime::new(),
        XAtomTable::new(),
        XPropertyTable::new(),
    );
    let order = XByteOrder::LittleEndian;
    let (namespace, window) = (NamespaceId::from_raw(174), 0x235001);
    line_then_variant(
        namespace,
        window,
        5,
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    let pixmap = XResourceId::new(u64::from(window + 2), 1);
    runtime
        .create_dri3_pixmap(namespace, pixmap, 1, 80 * 40 * 4, 80, 40, 320, 24, 32)
        .unwrap();

    // Run order 10, 8, 12, 9, 11; Session applies them in ticket order. The
    // Present names no variant, so Session may drop one that draw 9 sent.
    let present = runtime.present_standard_pixmap(
        TransactionId::from_raw(10),
        namespace,
        XResourceId::new(u64::from(window), 1),
        pixmap,
        0,
        0,
        None,
        None,
    );
    assert!(matches!(
        present.transactions[0].target_buffer(),
        BufferSource::DmaBuf { .. }
    ));
    put_image_dispatch(
        namespace,
        8,
        70,
        &poly_fill_rectangle_request(order, window, window + 1, &[(0, 0, 80, 40)]),
        &mut runtime,
        &mut atoms,
        &mut properties,
    );
    runtime.take_cpu_buffer_updates();
    let response = expect_satisfied_raster(
        runtime
            .apply_surface_raster_requirements(
                TransactionId::from_raw(12),
                &density_requirement(SurfaceId::new(window, 1), 4, &[750]),
            )
            .unwrap(),
        "the full fill makes the window replayable again",
    );
    let variant = response.cpu_buffer_updates[0].handle();

    for ticket in [9, 11] {
        let updates = draw_line(
            namespace,
            window,
            ticket,
            20,
            &mut runtime,
            &mut atoms,
            &mut properties,
        );
        assert!(
            whole(&updates, variant),
            "draw {ticket} must carry the whole variant: {updates:?}"
        );
    }
}
