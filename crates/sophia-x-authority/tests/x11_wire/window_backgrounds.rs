
/// Maps a window and returns what the client was sent.
fn map_outputs(
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
    properties: &mut XPropertyTable,
    namespace: NamespaceId,
    sequence: u16,
    window: u32,
) -> Vec<Vec<u8>> {
    let mut request = vec![8u8, 0, 2, 0];
    request.extend_from_slice(&window.to_le_bytes());
    let decoded = decode_x11_core_request(
        context(namespace, u64::from(sequence), XByteOrder::LittleEndian),
        &request,
    )
    .unwrap();
    dispatch_x11_wire_request(
        dispatch_context(namespace, sequence, XByteOrder::LittleEndian, 8),
        decoded,
        runtime,
        atoms,
        properties,
    )
    .encoded_outputs(XByteOrder::LittleEndian)
}

/// CreateWindow naming a background pixel, or none at all.
fn create_with_background(
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
    properties: &mut XPropertyTable,
    namespace: NamespaceId,
    sequence: u16,
    window: u32,
    parent: u32,
    background_pixel: Option<u32>,
) {
    let mut request = vec![1u8, 24, 0, 0];
    let length = 8 + usize::from(background_pixel.is_some());
    request[2] = u8::try_from(length).unwrap();
    request.extend_from_slice(&window.to_le_bytes());
    request.extend_from_slice(&parent.to_le_bytes());
    for value in [0i16, 0, 30, 30] {
        request.extend_from_slice(&value.to_le_bytes());
    }
    request.extend_from_slice(&0u16.to_le_bytes()); // border width
    request.extend_from_slice(&1u16.to_le_bytes()); // InputOutput
    request.extend_from_slice(&0u32.to_le_bytes()); // CopyFromParent visual
    // CWBackPixel is bit 1.
    request.extend_from_slice(&background_pixel.map_or(0u32, |_| 2).to_le_bytes());
    if let Some(pixel) = background_pixel {
        request.extend_from_slice(&pixel.to_le_bytes());
    }
    let decoded = decode_x11_core_request(
        context(namespace, u64::from(sequence), XByteOrder::LittleEndian),
        &request,
    )
    .unwrap();
    dispatch_x11_wire_request(
        dispatch_context(namespace, sequence, XByteOrder::LittleEndian, 1),
        decoded,
        runtime,
        atoms,
        properties,
    );
}

/// Reads a window back and returns its first pixel.
fn first_pixel(
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
    properties: &mut XPropertyTable,
    namespace: NamespaceId,
    window: u32,
) -> Option<u32> {
    // GetImage is five words: the header, the drawable, four coordinates
    // packed as two words, and the plane mask.
    let mut request = vec![73u8, 2, 5, 0];
    request.extend_from_slice(&window.to_le_bytes());
    for value in [0i16, 0] {
        request.extend_from_slice(&value.to_le_bytes());
    }
    for value in [4u16, 4] {
        request.extend_from_slice(&value.to_le_bytes());
    }
    request.extend_from_slice(&u32::MAX.to_le_bytes());
    let decoded = decode_x11_core_request(
        context(namespace, 900, XByteOrder::LittleEndian),
        &request,
    )
    .unwrap();
    let outputs = dispatch_x11_wire_request(
        dispatch_context(namespace, 900, XByteOrder::LittleEndian, 73),
        decoded,
        runtime,
        atoms,
        properties,
    )
    .encoded_outputs(XByteOrder::LittleEndian);
    let reply = outputs.iter().find(|output| output[0] == 1)?;
    Some(read_u32(XByteOrder::LittleEndian, &reply[32..36]))
}

#[test]
fn x11_mapping_a_window_paints_it_with_its_background_pixel() {
    let (mut runtime, mut atoms, mut properties, namespace) = focus_fixture();
    create_with_background(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        1,
        0x0e00_0001,
        X_SETUP_DEFAULT_ROOT,
        Some(0x00ff_8040),
    );
    map_outputs(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        2,
        0x0e00_0001,
    );
    assert_eq!(
        Some(0x00ff_8040),
        first_pixel(
            &mut runtime,
            &mut atoms,
            &mut properties,
            namespace,
            0x0e00_0001
        ),
        "a window that named a background pixel is that colour once it is viewable"
    );
}

#[test]
fn x11_a_window_with_no_background_is_not_painted_at_all() {
    // An undefined background is not black. The protocol says the existing
    // screen contents are not altered, so the window contributes nothing and
    // whatever is underneath shows through.
    let (mut runtime, mut atoms, mut properties, namespace) = focus_fixture();
    create_with_background(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        1,
        0x0e00_0002,
        X_SETUP_DEFAULT_ROOT,
        None,
    );
    let parent = 0x0e00_0003;
    create_with_background(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        2,
        parent,
        X_SETUP_DEFAULT_ROOT,
        Some(0x0011_2233),
    );
    map_outputs(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        3,
        parent,
    );
    runtime
        .set_window_parent(
            namespace,
            XResourceId::new(0x0e00_0002, 1),
            XResourceId::new(u64::from(parent), 1),
        )
        .unwrap();
    map_outputs(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        4,
        0x0e00_0002,
    );
    assert_eq!(
        Some(0x0011_2233),
        first_pixel(&mut runtime, &mut atoms, &mut properties, namespace, parent),
        "the child has no background of its own, so the parent still shows through it"
    );
}

#[test]
fn x11_mapping_an_already_mapped_window_says_nothing() {
    let (mut runtime, mut atoms, mut properties, namespace) = focus_fixture();
    create_with_background(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        1,
        0x0e00_0004,
        X_SETUP_DEFAULT_ROOT,
        Some(7),
    );
    let first = map_outputs(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        2,
        0x0e00_0004,
    );
    assert!(
        first.iter().any(|output| output[0] == 19),
        "the first map announces itself: {first:?}"
    );
    let again = map_outputs(
        &mut runtime,
        &mut atoms,
        &mut properties,
        namespace,
        3,
        0x0e00_0004,
    );
    assert!(
        again.is_empty(),
        "mapping an already-mapped window has no effect, events included: {again:?}"
    );
}

#[test]
fn deferred_map_paints_the_admitted_size_and_newly_viewable_children() {
    let ns = NamespaceId::from_raw(0x5803);
    let top = 0x700020;
    let child = top + 1;
    let id = XResourceId::new(u64::from(top), 1);
    for (first, through) in [(top, false), (child, false), (child, true)] {
        let mut f = InferiorsFixture::new();
        f.runtime.set_policy_map_deferred(true);
        let order = f.order;
        for (window, parent, color) in [
            (top, X_SETUP_DEFAULT_ROOT, 0x123456),
            (child, top, 0xabcdef),
        ] {
            f.send(
                ns,
                1,
                create_window_request_with_parent(order, window, parent, 0, 0, 10, 10),
            );
            f.runtime
                .set_window_background(
                    ns,
                    XResourceId::new(u64::from(window), 1),
                    XWindowBackground::Pixel(color),
                )
                .unwrap();
        }
        if through {
            let inner = child + 1;
            f.send(
                ns,
                1,
                create_window_request_with_parent(order, inner, child, 4, 4, 4, 4),
            );
            f.send(ns, 8, map_window_request(order, inner));
        }
        f.send(ns, 8, map_window_request(order, child));
        f.send(ns, 8, map_window_request(order, top));
        assert_eq!(f.runtime.window_map_state(ns, id), Ok(XMapState::Unmapped));
        let rect = Rect {
            x: 0,
            y: 0,
            width: 40,
            height: 30,
        };
        f.runtime.admit_window_from_engine(ns, id, rect).unwrap();
        assert_eq!(f.read(ns, top, 39, 29), 0x123456);
        assert_eq!(f.read(ns, child, 0, 0), 0xabcdef);
        assert!(f.updates.is_empty());
        let gc = top + 3;
        f.gc(ns, gc, top, 0xff00, through);
        let x = if first == top { 15 } else { 5 };
        f.fill(ns, first, gc, (x, 5, 2, 2));
        assert_eq!(f.on_screen(top, i32::from(x), 5), 0xff00);
        assert_eq!(f.on_screen(top, 39, 29), 0x123456);
        assert_eq!(f.on_screen(top, 0, 0), 0xabcdef);
    }
}

#[cfg(unix)]
#[test]
fn early_map_draw_first_presents_the_admitted_background() {
    use std::io::Write;
    use std::time::Duration;

    for background in [Some(0x123456), None] {
        let mut f = pointer_queries::Fixture::configured(true, None, true);
        let order = XByteOrder::LittleEndian;
        let mut c = f.connect(order);
        let window = c.window(X_SETUP_DEFAULT_ROOT, (0, 0, 12, 10));
        let id = XResourceId::new(u64::from(window), 1);
        let gc = c.next;
        if let Some(pixel) = background {
            c.stream.write_all(&cwa_request(order, window, 1 << 1, pixel)).unwrap();
        }
        c.stream.write_all(&create_gc_values_request(order, gc, window, 3, u32::MAX, 0xff00, 0, 0, 0)).unwrap();
        let draw = poly_fill_rectangle_request(order, window, gc, &[(3, 2, 2, 2)]);
        c.stream.write_all(&draw).unwrap();
        c.barrier();

        let mut batches = std::iter::from_fn(|| f.transactions.recv_timeout(Duration::from_secs(2)).ok());
        let map = batches.find(|b| !b.presentation_intents.is_empty()).unwrap();
        let surface = map.presentation_intents[0].surface;
        let geometry = Rect { x: 7, y: 1, width: 40, height: 30 };
        f.controls.send(AuthorityClientControlCommand {
            client: map.client.unwrap(),
            command: AuthorityControlCommand::AdmitSurface {
                transaction: TransactionId::from_raw(93), surface, geometry,
            },
        }).unwrap();
        let ack = f.acks.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(ack.acknowledgement.outcome, AuthorityControlOutcome::Delivered);

        let mut frames = batches.filter(|b| !b.transactions.is_empty());
        let first = frames.next().unwrap();
        assert_eq!(first.client, map.client);
        assert_eq!(first.admission, map.admission);
        assert!(first.admission.is_some());
        assert_eq!(first.surface_routes.len(), 1);
        assert_eq!(first.surface_routes[0].surface, surface);
        assert_eq!(first.transactions[0].surface, surface);
        assert_eq!(first.transactions[0].target_geometry, geometry);
        assert_eq!(first.cpu_buffer_updates[0].size(), Size { width: 40, height: 30 });
        let mut screen = std::collections::BTreeMap::new();
        assert_eq!(presented_pixel(&mut screen, first.cpu_buffer_updates, id, 3, 2), background.unwrap_or(0xff00));
        if let Some(pixel) = background {
            assert_eq!(presented_pixel(&mut screen, vec![], id, 39, 29), pixel);
        }
        c.stream.write_all(&draw).unwrap();
        assert_eq!(presented_pixel(&mut screen, frames.next().unwrap().cpu_buffer_updates, id, 3, 2), 0xff00);
        if let Some(pixel) = background {
            assert_eq!(presented_pixel(&mut screen, vec![], id, 39, 29), pixel);
        }
    }
}

#[test]
fn late_map_overlays_only_visible_pixels_on_the_latest_cpu_frame() {
    let ns = NamespaceId::from_raw(0x5804);
    let (top, child, above, inner, gc, pixmap) =
        (0x700030, 0x700031, 0x700032, 0x700033, 0x700034, 0x700035);
    let id = |raw: u32| XResourceId::new(u64::from(raw), 1);
    for (all, dma) in [(false, false), (true, false), (false, true)] {
        let mut f = InferiorsFixture::new();
        let order = f.order;
        f.send(ns, 1, create_window_request(order, top, 0, 0, 40, 30));
        f.send(ns, 8, map_window_request(order, top));
        f.gc(ns, gc, top, 0x123456, false);
        f.fill(ns, top, gc, (0, 0, 40, 30));
        assert_eq!(f.on_screen(top, 1, 1), 0x123456);
        if dma {
            f.runtime
                .create_dri3_pixmap(ns, id(pixmap), 2, 40 * 30 * 4, 40, 30, 160, 24, 32)
                .unwrap();
        } else {
            f.send(
                ns,
                53,
                create_pixmap_request(order, 24, pixmap, top, 40, 30),
            );
            f.gc(ns, gc + 2, top, 0x654321, false);
            f.fill(ns, pixmap, gc + 2, (0, 0, 40, 30));
        }
        let result = f.send(
            ns,
            X_PRESENT_MAJOR_OPCODE,
            present_pixmap_request(order, id(top), id(pixmap), 77),
        );
        assert_eq!(result.response.unwrap().transactions.len(), 1);
        if !dma {
            assert_eq!(f.on_screen(top, 1, 1), 0x654321);
        }
        for (window, parent, x, color) in [
            (child, top, 5, 0xabcdef),
            (inner, child, 8, 0xff00),
            (above, top, 2, 0xff0000),
        ] {
            f.send(
                ns,
                1,
                create_window_request_with_parent(order, window, parent, x, 0, 10, 10),
            );
            f.runtime
                .set_window_background(ns, id(window), XWindowBackground::Pixel(color))
                .unwrap();
        }
        f.send(ns, 8, map_window_request(order, inner));
        assert!(f.updates.is_empty());
        if !all {
            f.send(ns, 8, map_window_request(order, above));
        }
        let mut request = map_window_request(order, if all { top } else { child });
        if all {
            request[0] = 9;
        }
        let reply = f.send(ns, request[0], request).response.unwrap();
        if dma {
            assert!(reply.transactions.is_empty() && f.updates.is_empty());
            continue;
        }
        assert_eq!(reply.transactions.len(), 1);
        assert_eq!(f.on_screen(top, 6, 1), 0xff0000, "higher sibling");
        assert_eq!(f.on_screen(top, 12, 1), 0xabcdef);
        assert_eq!(f.on_screen(top, 13, 1), 0xff00);
        assert_eq!(
            f.on_screen(top, 15, 1),
            0x654321,
            "grandchild clipped at its parent"
        );
        assert_eq!(f.on_screen(top, 1, 1), 0x654321, "newer Present survives");
    }
}
