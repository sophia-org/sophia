// A cursor outlives its identifier for as long as a window shows it, a
// reused identifier is a different cursor, and only the standard cursor
// font's own glyph and mask pairing is recognised by name.

fn paired_glyph_cursor_request(
    order: XByteOrder,
    cursor: u32,
    fonts: (u32, u32),
    chars: (u16, u16),
) -> Vec<u8> {
    let mut out = vec![94, 0];
    push_u16(&mut out, order, 8);
    push_u32(&mut out, order, cursor);
    push_u32(&mut out, order, fonts.0);
    push_u32(&mut out, order, fonts.1);
    push_u16(&mut out, order, chars.0);
    push_u16(&mut out, order, chars.1);
    for _ in 0..6 {
        push_u16(&mut out, order, 0);
    }
    out
}

fn create_window_with_cursor_request(order: XByteOrder, window: u32, cursor: u32) -> Vec<u8> {
    let mut out = create_window_request(order, window, 0, 0, 20, 20);
    assert_eq!(out.len(), 32, "the helper builds a CreateWindow with no values");
    let mut length = Vec::new();
    push_u16(&mut length, order, 9);
    out[2..4].copy_from_slice(&length);
    let mut mask = Vec::new();
    push_u32(&mut mask, order, 1 << 14);
    out[28..32].copy_from_slice(&mask);
    push_u32(&mut out, order, cursor);
    out
}

fn cursor_xid(raw: u32) -> XResourceId {
    XResourceId::new(u64::from(raw), 1)
}

fn shown_name(fixture: &CursorFixture, window: u32) -> Option<&'static str> {
    fixture
        .runtime
        .window_effective_cursor(CursorFixture::NS, cursor_xid(window))
        .and_then(|cursor| cursor.standard_name())
}

#[test]
fn a_freed_cursor_stays_on_the_window_and_its_reused_number_is_another_cursor() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let (window, font, cursor) = (0x7a0001, 0x7a0005, 0x7a0030);
    let hand = paired_glyph_cursor_request(order, cursor, (font, font), (60, 61));
    assert_eq!(fixture.error(94, hand), None);
    assert_eq!(fixture.error(2, change_window_cursor_request(order, window, cursor)), None);
    let shown = fixture
        .runtime
        .window_effective_cursor(CursorFixture::NS, cursor_xid(window))
        .map(|cursor| cursor.identity())
        .expect("the window shows the cursor it was given");

    assert_eq!(fixture.error(95, resource_request(order, 95, cursor)), None);
    assert!(
        fixture.runtime.cursor_object(CursorFixture::NS, cursor_xid(cursor)).is_none(),
        "FreeCursor ends the identifier"
    );
    assert_eq!(shown_name(&fixture, window), Some("hand2"), "and the window still shows the hand");

    // The same number, now an arrow. The window was never told about it.
    let arrow = paired_glyph_cursor_request(order, cursor, (font, font), (68, 69));
    assert_eq!(fixture.error(94, arrow), None);
    let reused = fixture
        .runtime
        .cursor_object(CursorFixture::NS, cursor_xid(cursor))
        .map(|cursor| cursor.identity())
        .expect("the number names a cursor again");
    assert_ne!(reused, shown, "a reused number is a new cursor");
    assert_eq!(shown_name(&fixture, window), Some("hand2"));
    assert_eq!(
        fixture.runtime.window_effective_cursor(CursorFixture::NS, cursor_xid(window)).map(|c| c.identity()),
        Some(shown),
    );

    // Setting the attribute again is what changes it.
    assert_eq!(fixture.error(2, change_window_cursor_request(order, window, cursor)), None);
    assert_eq!(shown_name(&fixture, window), Some("left_ptr"));
}

#[test]
fn only_the_standard_cursor_fonts_own_pairing_has_a_name() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let (window, standard, other) = (0x7a0001, 0x7a0005, 0x7a0006);
    assert_eq!(fixture.error(45, open_font_request(order, other, "fixed")), None);
    let mut next = 0x7a0040;
    let mut named = |fixture: &mut CursorFixture, fonts: (u32, u32), chars: (u16, u16)| {
        next += 1;
        assert_eq!(fixture.error(94, paired_glyph_cursor_request(order, next, fonts, chars)), None);
        assert_eq!(fixture.error(2, change_window_cursor_request(order, window, next)), None);
        shown_name(fixture, window)
    };
    assert_eq!(named(&mut fixture, (standard, standard), (60, 61)), Some("hand2"));
    assert_eq!(named(&mut fixture, (standard, standard), (68, 69)), Some("left_ptr"));
    assert_eq!(named(&mut fixture, (other, other), (60, 61)), None, "the same numbers in another font");
    assert_eq!(named(&mut fixture, (standard, other), (60, 61)), None, "a mask from another font");
    assert_eq!(named(&mut fixture, (standard, 0), (60, 61)), None, "no mask font");
    assert_eq!(named(&mut fixture, (standard, standard), (60, 60)), None, "a mask that is not the next glyph");
    assert_eq!(named(&mut fixture, (standard, standard), (61, 62)), None, "an odd glyph is a mask");
    assert_eq!(named(&mut fixture, (standard, standard), (64, 65)), None, "a pairing this authority has no name for");
}

#[test]
fn a_window_created_with_a_cursor_shows_it_and_a_bad_cursor_creates_nothing() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let (font, cursor) = (0x7a0005, 0x7a0050);
    assert_eq!(fixture.error(94, paired_glyph_cursor_request(order, cursor, (font, font), (60, 61))), None);
    assert_eq!(fixture.error(1, create_window_with_cursor_request(order, 0x7a0051, cursor)), None);
    assert_eq!(shown_name(&fixture, 0x7a0051), Some("hand2"));

    assert_eq!(
        fixture.error(1, create_window_with_cursor_request(order, 0x7a0052, 0x7a00ff)),
        Some(XErrorCode::BadCursor),
    );
    assert!(
        fixture.runtime.validate_window_access(CursorFixture::NS, cursor_xid(0x7a0052)).is_err(),
        "a refused CreateWindow leaves no window behind"
    );
    // The number is still free for a window that is well formed.
    assert_eq!(fixture.error(1, create_window_with_cursor_request(order, 0x7a0052, 0)), None);
    assert_eq!(shown_name(&fixture, 0x7a0052), None, "zero is None");
}

#[test]
fn a_destroyed_window_lets_go_of_a_freed_cursor() {
    let mut fixture = RenderFixture::with_argb_pixmap(2, 2);
    let namespace = RenderFixture::NS;
    let root = cursor_xid(sophia_x_authority::X_SETUP_DEFAULT_ROOT);
    let cursor = 0x0020_0150;
    let create = render_create_cursor_request(RenderFixture::ORDER, cursor, RenderFixture::PICTURE, 0, 0);
    assert_eq!(RenderFixture::error_of(&fixture.send(&create)), None);
    assert_eq!(fixture.runtime.cursor_image_bytes(), 16);
    fixture.runtime.set_window_cursor(namespace, root, cursor).unwrap();

    let free = fixture.send(&free_cursor_request(RenderFixture::ORDER, cursor));
    assert_eq!(RenderFixture::error_of(&free), None);
    assert_eq!(fixture.runtime.cursor_image_bytes(), 16, "the root still shows it, so it is still held");
    let shown = fixture.runtime.window_effective_cursor(namespace, root).expect("still shown");
    assert!(matches!(shown.form(), sophia_x_authority::XCursorForm::Argb(image) if image.width == 2));

    fixture.runtime.set_window_cursor(namespace, root, 0).unwrap();
    assert_eq!(fixture.runtime.cursor_image_bytes(), 0, "the last holder let go");
}

#[test]
fn one_namespace_holds_only_its_share_of_cursor_images() {
    let mut fixture = RenderFixture::with_argb_pixmap(128, 128);
    let each = 128 * 128 * 4;
    let admitted = sophia_x_authority::X_CURSOR_IMAGE_MAX_NAMESPACE_BYTES / each;
    assert!(admitted * each < sophia_x_authority::X_CURSOR_IMAGE_MAX_TOTAL_BYTES);
    let create = |cursor: u32| {
        render_create_cursor_request(RenderFixture::ORDER, cursor, RenderFixture::PICTURE, 0, 0)
    };
    for index in 0..admitted {
        let cursor = 0x0020_1000 + u32::try_from(index).unwrap();
        assert_eq!(
            RenderFixture::error_of(&fixture.send(&create(cursor))),
            None,
            "cursor {index}"
        );
    }
    assert_eq!(
        fixture.runtime.cursor_usage(RenderFixture::NS),
        (admitted, admitted * each)
    );
    assert_eq!(
        RenderFixture::error_of(&fixture.send(&create(0x0020_2000))),
        Some(XErrorCode::BadAlloc),
        "one more would pass the namespace's share"
    );
    assert!(
        fixture
            .runtime
            .cursor_object(RenderFixture::NS, cursor_xid(0x0020_2000))
            .is_none(),
        "and a refused cursor names nothing"
    );
    assert_eq!(fixture.runtime.cursor_image_bytes(), admitted * each);
    // Freeing one makes room for exactly one.
    let free = fixture.send(&free_cursor_request(RenderFixture::ORDER, 0x0020_1000));
    assert_eq!(RenderFixture::error_of(&free), None);
    assert_eq!(
        RenderFixture::error_of(&fixture.send(&create(0x0020_2000))),
        None
    );
}

#[test]
fn cursors_of_every_form_are_counted_while_anything_holds_them() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let ns = CursorFixture::NS;
    let root = cursor_xid(sophia_x_authority::X_SETUP_DEFAULT_ROOT);
    let share = sophia_x_authority::X_CURSOR_MAX_NAMESPACE_OBJECTS;
    let id = |index: usize| cursor_xid(0x0100_0000 + u32::try_from(index).unwrap());
    for index in 0..share {
        fixture.runtime.create_cursor(ns, id(index), 1).unwrap();
    }
    assert_eq!(fixture.runtime.cursor_usage(ns), (share, 0));
    // A glyph cursor on the wire is refused as an allocation, and names nothing.
    let glyph = paired_glyph_cursor_request(order, 0x7a0060, (0x7a0005, 0x7a0005), (60, 61));
    assert_eq!(fixture.error(94, glyph.clone()), Some(XErrorCode::BadAlloc));
    assert!(fixture.runtime.cursor_object(ns, cursor_xid(0x7a0060)).is_none());

    // A freed cursor the root still shows is still one of the share.
    fixture.runtime.set_window_cursor(ns, root, 0x0100_0000).unwrap();
    fixture.runtime.free_cursor(ns, id(0)).unwrap();
    assert_eq!(fixture.runtime.cursor_usage(ns), (share, 0));
    assert_eq!(fixture.error(94, glyph.clone()), Some(XErrorCode::BadAlloc));
    fixture.runtime.set_window_cursor(ns, root, 0).unwrap();
    assert_eq!(fixture.runtime.cursor_usage(ns), (share - 1, 0));
    assert_eq!(fixture.error(94, glyph), None);

    // Other namespaces have their own share until the authority's total.
    let total = sophia_x_authority::X_CURSOR_MAX_OBJECTS;
    let mut held = share;
    let mut other = 0x5400;
    let mut next = 0x0200_0000u32;
    let refused = loop {
        other += 1;
        let namespace = NamespaceId::from_raw(other);
        let mut made = 0;
        let refusal = loop {
            next += 1;
            match fixture.runtime.create_cursor(namespace, cursor_xid(next), 1) {
                Ok(()) => made += 1,
                Err(error) => break error,
            }
        };
        held += made;
        assert_eq!(refusal, sophia_x_authority::XCursorCreateError::OverBudget);
        if made < share {
            break held;
        }
    };
    assert_eq!(refused, total, "the last namespace stopped at the authority's total");
}

#[test]
fn each_namespace_has_its_own_root_cursor_and_sees_no_other_windows() {
    let mut fixture = CursorFixture::new();
    let (ours, theirs) = (CursorFixture::NS, NamespaceId::from_raw(0x5302));
    let root = cursor_xid(sophia_x_authority::X_SETUP_DEFAULT_ROOT);
    let window = cursor_xid(0x7a0001);
    fixture.runtime.create_cursor(ours, cursor_xid(0x7a0070), 1).unwrap();
    fixture.runtime.create_cursor(theirs, cursor_xid(0x7b0070), 1).unwrap();
    let identity = |fixture: &CursorFixture, namespace, window| {
        fixture
            .runtime
            .window_effective_cursor(namespace, window)
            .map(|cursor| cursor.identity())
    };

    fixture.runtime.set_window_cursor(ours, root, 0x7a0070).unwrap();
    let our_root = identity(&fixture, ours, root).expect("our root shows our cursor");
    assert_eq!(identity(&fixture, ours, window), Some(our_root), "inherited from our root");
    assert_eq!(identity(&fixture, theirs, root), None, "their root was never given one");
    assert_eq!(identity(&fixture, theirs, window), None, "our window answers them nothing");

    assert!(fixture.runtime.set_window_cursor(theirs, root, 0x7a0070).is_err(), "our cursor is not theirs to name");
    assert!(fixture.runtime.set_window_cursor(theirs, window, 0x7b0070).is_err(), "nor our window theirs to change");
    fixture.runtime.set_window_cursor(theirs, root, 0x7b0070).unwrap();
    assert_ne!(identity(&fixture, theirs, root), Some(our_root));
    assert_eq!(identity(&fixture, ours, root), Some(our_root), "and ours is unchanged");

    // Our window's own cursor is still nothing to them.
    fixture.runtime.set_window_cursor(ours, window, 0x7a0070).unwrap();
    assert_eq!(identity(&fixture, theirs, window), None);
    // Clearing their root leaves ours.
    fixture.runtime.set_window_cursor(theirs, root, 0).unwrap();
    assert_eq!(identity(&fixture, ours, root), Some(our_root));
}

#[test]
fn every_named_role_is_reached_on_the_wire() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let (window, font) = (0x7a0001, 0x7a0005);
    for (index, (glyph, name)) in [
        (34, "crosshair"),
        (52, "fleur"),
        (60, "hand2"),
        (68, "left_ptr"),
        (108, "sb_h_double_arrow"),
        (116, "sb_v_double_arrow"),
        (150, "watch"),
        (152, "xterm"),
    ]
    .into_iter()
    .enumerate()
    {
        let cursor = 0x7a0080 + u32::try_from(index).unwrap();
        let request = paired_glyph_cursor_request(order, cursor, (font, font), (glyph, glyph + 1));
        assert_eq!(fixture.error(94, request), None, "{name}");
        assert_eq!(fixture.error(2, change_window_cursor_request(order, window, cursor)), None);
        assert_eq!(shown_name(&fixture, window), Some(name));
    }
}

#[test]
fn a_declined_window_keeps_nothing_and_the_older_refusals_come_first() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let ns = CursorFixture::NS;
    // VisibilityChange selected and a cursor that does not exist.
    let declined = |window: u32, width: u16, cursor: u32| {
        let mut out = create_window_request(order, window, 0, 0, width, 20);
        let mut word = Vec::new();
        push_u16(&mut word, order, 10);
        out[2..4].copy_from_slice(&word);
        word.clear();
        push_u32(&mut word, order, (1 << 11) | (1 << 14));
        out[28..32].copy_from_slice(&word);
        push_u32(&mut out, order, 1 << 16);
        push_u32(&mut out, order, cursor);
        out
    };
    let before = fixture.runtime.cursor_usage(ns);
    assert_eq!(fixture.error(1, declined(0x7a0090, 20, 0x7a00ff)), Some(XErrorCode::BadCursor));
    assert!(fixture.runtime.validate_window_access(ns, cursor_xid(0x7a0090)).is_err());
    assert!(fixture.runtime.window_effective_cursor(ns, cursor_xid(0x7a0090)).is_none());
    assert_eq!(fixture.runtime.cursor_usage(ns), before);
    // A zero width and a bad cursor together: the size is what was checked
    // first before the cursor was honoured, and still is.
    assert_eq!(fixture.error(1, declined(0x7a0090, 0, 0x7a00ff)), Some(XErrorCode::BadValue));
    // The same request, well formed, is a window with the cursor installed.
    fixture.runtime.create_cursor(ns, cursor_xid(0x7a0091), 1).unwrap();
    let shown = fixture.runtime.cursor_object(ns, cursor_xid(0x7a0091)).map(|cursor| cursor.identity());
    assert_eq!(fixture.error(1, declined(0x7a0090, 20, 0x7a0091)), None);
    assert_eq!(
        fixture.runtime.window_effective_cursor(ns, cursor_xid(0x7a0090)).map(|cursor| cursor.identity()),
        shown,
    );
}

#[test]
fn the_authoritys_image_total_holds_across_namespaces() {
    let mut fixture = RenderFixture::with_argb_pixmap(128, 128);
    let order = RenderFixture::ORDER;
    let each = 128 * 128 * 4;
    let share = sophia_x_authority::X_CURSOR_IMAGE_MAX_NAMESPACE_BYTES / each;
    assert_eq!(2 * share * each, sophia_x_authority::X_CURSOR_IMAGE_MAX_TOTAL_BYTES);
    let mut sequence = 0u16;
    let mut send = |fixture: &mut RenderFixture, namespace: NamespaceId, bytes: Vec<u8>| {
        sequence += 1;
        let request = decode_x11_core_request(context(namespace, u64::from(sequence) + 5000, order), &bytes).unwrap();
        let result = dispatch_x11_wire_request(
            dispatch_context(namespace, sequence, order, bytes[0]),
            request,
            &mut fixture.runtime,
            &mut fixture.atoms,
            &mut fixture.properties,
        );
        RenderFixture::error_of(&result)
    };
    let second = NamespaceId::from_raw(89);
    let third = NamespaceId::from_raw(90);
    for (namespace, base) in [(second, 0x0030_0000u32), (third, 0x0040_0000)] {
        let pixmap = create_pixmap_request(order, 32, base, X_SETUP_DEFAULT_ROOT, 128, 128);
        assert_eq!(send(&mut fixture, namespace, pixmap), None);
        let picture = render_create_picture_request(order, base + 1, base, X_RENDER_FORMAT_ARGB32, &[]);
        assert_eq!(send(&mut fixture, namespace, picture), None);
    }
    let mut fill = |fixture: &mut RenderFixture, namespace, picture: u32, first: u32| {
        (0..share)
            .map(|index| {
                let cursor = first + u32::try_from(index).unwrap();
                send(fixture, namespace, render_create_cursor_request(order, cursor, picture, 0, 0))
            })
            .filter(Option::is_none)
            .count()
    };
    assert_eq!(fill(&mut fixture, RenderFixture::NS, RenderFixture::PICTURE, 0x0020_1000), share);
    assert_eq!(fill(&mut fixture, second, 0x0030_0001, 0x0030_1000), share);
    assert_eq!(fixture.runtime.cursor_image_bytes(), sophia_x_authority::X_CURSOR_IMAGE_MAX_TOTAL_BYTES);
    // The third namespace has spent none of its share, and the authority has none left.
    assert_eq!(fixture.runtime.cursor_usage(third), (0, 0));
    let over = render_create_cursor_request(order, 0x0040_1000, 0x0040_0001, 0, 0);
    assert_eq!(send(&mut fixture, third, over.clone()), Some(XErrorCode::BadAlloc));
    assert_eq!(fixture.runtime.cursor_namespace_accounts(), 2, "a refusal opens no account");
    // One freed anywhere is room for one anywhere.
    assert_eq!(send(&mut fixture, second, free_cursor_request(order, 0x0030_1000)), None);
    assert_eq!(send(&mut fixture, third, over), None);
}

#[test]
fn an_account_goes_when_the_last_holder_does_whichever_holder_that_is() {
    let mut fixture = CursorFixture::new();
    let ns = CursorFixture::NS;
    let root = cursor_xid(sophia_x_authority::X_SETUP_DEFAULT_ROOT);
    let window = cursor_xid(0x7a0001);
    assert_eq!(fixture.runtime.cursor_namespace_accounts(), 0);
    // The identifier goes first and the root holds last.
    fixture.runtime.create_cursor(ns, cursor_xid(0x7a00a0), 1).unwrap();
    fixture.runtime.set_window_cursor(ns, root, 0x7a00a0).unwrap();
    fixture.runtime.free_cursor(ns, cursor_xid(0x7a00a0)).unwrap();
    assert_eq!(fixture.runtime.cursor_namespace_accounts(), 1);
    fixture.runtime.set_window_cursor(ns, root, 0).unwrap();
    assert_eq!(fixture.runtime.cursor_namespace_accounts(), 0);
    // The identifier goes first and a window's destruction lets go last.
    fixture.runtime.create_cursor(ns, cursor_xid(0x7a00a1), 1).unwrap();
    fixture.runtime.set_window_cursor(ns, window, 0x7a00a1).unwrap();
    fixture.runtime.free_cursor(ns, cursor_xid(0x7a00a1)).unwrap();
    assert_eq!(fixture.runtime.cursor_usage(ns), (1, 0));
    fixture.runtime.destroy_window(ns, window).unwrap();
    assert_eq!((fixture.runtime.cursor_usage(ns), fixture.runtime.cursor_namespace_accounts()), ((0, 0), 0));
}

#[test]
fn a_pointer_grab_records_whether_it_named_a_cursor() {
    let mut fixture = CursorFixture::new();
    let order = CursorFixture::ORDER;
    let ns = CursorFixture::NS;
    let grab = |cursor: u32| {
        let mut out = vec![26, 0];
        push_u16(&mut out, order, 6);
        push_u32(&mut out, order, 0x7a0001);
        push_u16(&mut out, order, 0);
        out.extend_from_slice(&[1, 1]);
        push_u32(&mut out, order, 0);
        push_u32(&mut out, order, cursor);
        push_u32(&mut out, order, 0);
        out
    };
    let choice = |fixture: &CursorFixture| {
        fixture
            .runtime
            .input_authority_mut()
            .pointer_grab_cursor(ns)
            .map(|(_, choice)| choice)
    };
    fixture.runtime.create_cursor(ns, cursor_xid(0x7a00b0), 1).unwrap();
    assert_eq!(choice(&fixture), None);
    assert_eq!(fixture.error(26, grab(0)), None);
    assert_eq!(choice(&fixture), Some(sophia_x_authority::XGrabCursorChoice::None));
    assert_eq!(fixture.error(27, resource_request(order, 27, 0)), None);
    assert_eq!(choice(&fixture), None);
    assert_eq!(fixture.error(26, grab(0x7a00b0)), None);
    assert_eq!(choice(&fixture), Some(sophia_x_authority::XGrabCursorChoice::Supplied));
    // ChangeActivePointerGrab back to None, and to a cursor again.
    let change = |cursor: u32| {
        let mut out = vec![30, 0];
        push_u16(&mut out, order, 4);
        push_u32(&mut out, order, cursor);
        push_u32(&mut out, order, 0);
        push_u16(&mut out, order, 0);
        push_u16(&mut out, order, 0);
        out
    };
    assert_eq!(fixture.error(30, change(0)), None);
    assert_eq!(choice(&fixture), Some(sophia_x_authority::XGrabCursorChoice::None));
    assert_eq!(fixture.error(30, change(0x7a00b0)), None);
    assert_eq!(choice(&fixture), Some(sophia_x_authority::XGrabCursorChoice::Supplied));
}
