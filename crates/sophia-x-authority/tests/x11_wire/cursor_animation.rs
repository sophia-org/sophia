// RENDER animated cursors and XFIXES cursor names.
//
// GTK3 sets its busy cursor through libXcursor, which builds every frame with
// RENDER CreateCursor, joins them with CreateAnimCursor and names the result
// with XFIXES SetCursorName. Before these were served a GTK client ended on
// the first refusal (`sophia x-authority-busy-cursor-smoke`, t353).

fn render_create_anim_cursor_request(order: XByteOrder, cursor: u32, frames: &[(u32, u32)]) -> Vec<u8> {
    let mut out = vec![X_RENDER_MAJOR_OPCODE, X_RENDER_CREATE_ANIM_CURSOR_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(2 + frames.len() * 2).unwrap());
    push_u32(&mut out, order, cursor);
    for &(frame, delay) in frames {
        push_u32(&mut out, order, frame);
        push_u32(&mut out, order, delay);
    }
    out
}

fn xfixes_set_cursor_name_request(order: XByteOrder, cursor: u32, name: &str) -> Vec<u8> {
    let mut out = vec![X_XFIXES_MAJOR_OPCODE, X_XFIXES_SET_CURSOR_NAME_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(3 + name.len().div_ceil(4)).unwrap());
    push_u32(&mut out, order, cursor);
    push_u16(&mut out, order, u16::try_from(name.len()).unwrap());
    push_u16(&mut out, order, 0);
    out.extend_from_slice(name.as_bytes());
    out.resize(12 + name.len().div_ceil(4) * 4, 0);
    out
}

fn xfixes_get_cursor_name_request(order: XByteOrder, cursor: u32) -> Vec<u8> {
    let mut out = vec![X_XFIXES_MAJOR_OPCODE, X_XFIXES_GET_CURSOR_NAME_MINOR_OPCODE];
    push_u16(&mut out, order, 2);
    push_u32(&mut out, order, cursor);
    out
}

/// Two RENDER cursors made from the fixture's picture, ready to animate.
fn anim_cursor_fixture(frames: [u32; 2]) -> RenderFixture {
    let mut fixture = RenderFixture::with_argb_pixmap(2, 2);
    for frame in frames {
        let made = fixture.send(&render_create_cursor_request(
            RenderFixture::ORDER,
            frame,
            RenderFixture::PICTURE,
            0,
            0,
        ));
        assert_eq!(RenderFixture::error_of(&made), None, "frame {frame:#x}");
    }
    fixture
}

fn error_resource(result: &XDispatchResult) -> Option<(XErrorCode, u32, u16)> {
    result.outputs.iter().find_map(|output| match output {
        XClientOutput::Error(error) => Some((error.code, error.resource_id, error.minor_code)),
        _ => None,
    })
}

/// An animated cursor shows its first frame and keeps every frame alive after
/// the frame's own identifier is freed, as Xorg's animated cursors do.
#[test]
fn an_animated_cursor_shows_its_first_frame_and_holds_its_frames() {
    let (first, second, animated) = (0x0020_0150, 0x0020_0151, 0x0020_0152);
    let mut fixture = anim_cursor_fixture([first, second]);
    let made = fixture.send(&render_create_anim_cursor_request(
        RenderFixture::ORDER,
        animated,
        &[(first, 50), (second, 70)],
    ));
    assert!(made.outputs.is_empty(), "{:?}", made.outputs);

    for frame in [first, second] {
        let freed = fixture.send(&free_cursor_request(RenderFixture::ORDER, frame));
        assert_eq!(RenderFixture::error_of(&freed), None);
    }
    let object = fixture
        .runtime
        .cursor_object(RenderFixture::NS, XResourceId::new(u64::from(animated), 1))
        .expect("the animated cursor is a cursor");
    let XCursorForm::Animated(frames) = object.form() else {
        panic!("expected an animated cursor, got {:?}", object.form());
    };
    assert_eq!(
        frames.iter().map(|frame| frame.delay_ms).collect::<Vec<_>>(),
        [50, 70]
    );
    assert!(
        matches!(object.displayed().form(), XCursorForm::Argb(image) if image.width == 2),
        "the first frame's image is what shows"
    );
    assert!(
        fixture
            .runtime
            .render_cursor_image(XResourceId::new(u64::from(animated), 1))
            .is_some(),
        "the image outlives the freed frame identifiers"
    );
}

/// The refusals, in the order and with the values Xorg gives them.
#[test]
fn animated_cursor_refusals_name_what_was_wrong() {
    let (first, second, animated) = (0x0020_0160, 0x0020_0161, 0x0020_0162);
    let unknown = 0x0020_01ff;
    let minor = u16::from(X_RENDER_CREATE_ANIM_CURSOR_MINOR_OPCODE);
    let mut fixture = anim_cursor_fixture([first, second]);

    // A frame naming nothing is BadCursor carrying that frame.
    let result = fixture.send(&render_create_anim_cursor_request(
        RenderFixture::ORDER,
        animated,
        &[(first, 10), (unknown, 10)],
    ));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadCursor, unknown, minor)));
    // No frames at all is BadValue.
    let result = fixture.send(&render_create_anim_cursor_request(RenderFixture::ORDER, animated, &[]));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadValue, 0, minor)));
    // An identifier already in use is BadIDChoice carrying it.
    let result = fixture.send(&render_create_anim_cursor_request(
        RenderFixture::ORDER,
        first,
        &[(second, 10)],
    ));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadIdChoice, first, minor)));
    // An animated frame is BadMatch.
    let made = fixture.send(&render_create_anim_cursor_request(
        RenderFixture::ORDER,
        animated,
        &[(first, 10)],
    ));
    assert!(made.outputs.is_empty());
    let result = fixture.send(&render_create_anim_cursor_request(
        RenderFixture::ORDER,
        animated + 1,
        &[(animated, 10)],
    ));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadMatch, 0, minor)));

    // A body that ends inside a frame is the odd length Xorg calls BadLength.
    let mut odd = render_create_anim_cursor_request(RenderFixture::ORDER, animated + 2, &[(first, 10)]);
    odd.truncate(12);
    odd[2..4].copy_from_slice(&3u16.to_le_bytes());
    let error = decode_x11_core_request(context(RenderFixture::NS, 990, RenderFixture::ORDER), &odd)
        .expect_err("a partial frame must not decode");
    assert_eq!(
        x_error_from_wire_parse(&error, 1, X_RENDER_MAJOR_OPCODE, minor).code,
        XErrorCode::BadLength
    );
}

/// The request decodes the same in either byte order.
#[test]
fn animated_cursor_requests_decode_in_both_byte_orders() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = render_create_anim_cursor_request(order, 0x0020_0170, &[(0x0020_0171, 33), (0x0020_0172, 66)]);
        let Ok(XWireRequest::Render(XRenderRequest::RenderCreateAnimCursor { cursor, frames })) =
            decode_x11_core_request(context(NamespaceId::from_raw(88), 991, order), &bytes)
        else {
            panic!("{order:?}: expected CreateAnimCursor");
        };
        assert_eq!(cursor, XResourceId::new(0x0020_0170, 1), "{order:?}");
        assert_eq!(
            frames,
            [(XResourceId::new(0x0020_0171, 1), 33), (XResourceId::new(0x0020_0172, 1), 66)],
            "{order:?}"
        );
    }
}

/// A cursor's name is the atom made from the string, and reads back as both.
#[test]
fn cursor_names_read_back_as_the_atom_and_the_string() {
    let (first, second) = (0x0020_0180, 0x0020_0181);
    let mut fixture = anim_cursor_fixture([first, second]);

    // A cursor never named answers atom 0 and no name.
    let unnamed = fixture.send(&xfixes_get_cursor_name_request(RenderFixture::ORDER, second));
    assert!(matches!(
        unnamed.outputs.as_slice(),
        [XClientOutput::Reply(XClientReply::XfixesGetCursorName { atom: 0, name, .. })] if name.is_empty()
    ));

    let named = fixture.send(&xfixes_set_cursor_name_request(RenderFixture::ORDER, first, "watch"));
    assert!(named.outputs.is_empty(), "{:?}", named.outputs);
    let atom = fixture.atoms.atom("watch").expect("the name is interned");
    let read = fixture.send(&xfixes_get_cursor_name_request(RenderFixture::ORDER, first));
    let [XClientOutput::Reply(reply)] = read.outputs.as_slice() else {
        panic!("expected one reply, got {:?}", read.outputs);
    };
    assert_eq!(
        reply,
        &XClientReply::XfixesGetCursorName {
            sequence: fixture.sequence,
            atom,
            name: "watch".to_owned(),
        }
    );

    // The wire form: atom at 8, length at 12, the name padded after the
    // 32-byte header, and a length field counting that padding.
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = encode_x_client_reply(order, reply.clone());
        assert_eq!(bytes.len(), 40, "{order:?}");
        let u32_at = |at: usize| match order {
            XByteOrder::LittleEndian => u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
            XByteOrder::BigEndian => u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()),
        };
        assert_eq!((bytes[0], u32_at(4), u32_at(8)), (1, 2, atom), "{order:?}");
        assert_eq!(&bytes[12..14], &match order {
            XByteOrder::LittleEndian => 5u16.to_le_bytes(),
            XByteOrder::BigEndian => 5u16.to_be_bytes(),
        });
        assert_eq!(&bytes[32..37], b"watch");
    }

    // Naming or reading a cursor that does not exist is BadCursor.
    let missing = 0x0020_01fe;
    for result in [
        fixture.send(&xfixes_set_cursor_name_request(RenderFixture::ORDER, missing, "watch")),
        fixture.send(&xfixes_get_cursor_name_request(RenderFixture::ORDER, missing)),
    ] {
        assert_eq!(error_resource(&result).map(|(code, id, _)| (code, id)), Some((XErrorCode::BadCursor, missing)));
    }
}

fn xfixes_get_cursor_image_request(order: XByteOrder) -> Vec<u8> {
    let mut out = vec![X_XFIXES_MAJOR_OPCODE, X_XFIXES_GET_CURSOR_IMAGE_MINOR_OPCODE];
    push_u16(&mut out, order, 1);
    out
}

/// ffmpeg's x11grab asks for the cursor image on every frame it grabs
/// (`sophia x-authority-cursor-capture-smoke`). The answer is the cursor
/// under the pointer as premultiplied ARGB words, with the shown cursor's
/// identity as its serial.
#[test]
fn cursor_image_is_the_cursor_under_the_pointer_as_argb_words() {
    let cursor = 0x0020_0190;
    let mut fixture = RenderFixture::with_argb_pixmap(2, 2);

    // No cursor anywhere: a 0x0 image with serial 0.
    let empty = fixture.send(&xfixes_get_cursor_image_request(RenderFixture::ORDER));
    assert!(matches!(
        empty.outputs.as_slice(),
        [XClientOutput::Reply(XClientReply::XfixesGetCursorImage { serial: 0, image: None, .. })]
    ));

    fixture.fill_destination(
        [0x8080, 0, 0, 0x8080],
        Rect {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        },
    );
    let made = fixture.send(&render_create_cursor_request(
        RenderFixture::ORDER,
        cursor,
        RenderFixture::PICTURE,
        1,
        0,
    ));
    assert_eq!(RenderFixture::error_of(&made), None);
    let set = fixture.send(&change_window_cursor_request(RenderFixture::ORDER, X_SETUP_DEFAULT_ROOT, cursor));
    assert_eq!(RenderFixture::error_of(&set), None);

    let read = fixture.send(&xfixes_get_cursor_image_request(RenderFixture::ORDER));
    let [XClientOutput::Reply(reply @ XClientReply::XfixesGetCursorImage { serial, .. })] = read.outputs.as_slice()
    else {
        panic!("expected one cursor image, got {:?}", read.outputs);
    };
    let serial = *serial;
    assert_ne!(serial, 0);
    let again = fixture.send(&xfixes_get_cursor_image_request(RenderFixture::ORDER));
    assert!(
        matches!(again.outputs.as_slice(), [XClientOutput::Reply(XClientReply::XfixesGetCursorImage { serial: s, .. })] if *s == serial),
        "the serial changes only with the cursor"
    );

    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = encode_x_client_reply(order, reply.clone());
        let u16_at = |at: usize| match order {
            XByteOrder::LittleEndian => u16::from_le_bytes([bytes[at], bytes[at + 1]]),
            XByteOrder::BigEndian => u16::from_be_bytes([bytes[at], bytes[at + 1]]),
        };
        let u32_at = |at: usize| match order {
            XByteOrder::LittleEndian => u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
            XByteOrder::BigEndian => u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()),
        };
        assert_eq!(bytes.len(), 32 + 4 * 4, "{order:?}");
        assert_eq!(u32_at(4), 4, "{order:?}: length counts the pixel words");
        // width, height, then the hotspot.
        assert_eq!([u16_at(12), u16_at(14), u16_at(16), u16_at(18)], [2, 2, 1, 0], "{order:?}");
        assert_eq!(u32_at(20), serial, "{order:?}");
        // Half-alpha red, premultiplied, as one ARGB word per pixel.
        for pixel in 0..4 {
            assert_eq!(u32_at(32 + pixel * 4), 0x8080_0000, "{order:?} pixel {pixel}");
        }
    }
}

fn xfixes_select_cursor_input_request(order: XByteOrder, window: u32, mask: u32) -> Vec<u8> {
    let mut out = vec![X_XFIXES_MAJOR_OPCODE, X_XFIXES_SELECT_CURSOR_INPUT_MINOR_OPCODE];
    push_u16(&mut out, order, 3);
    push_u32(&mut out, order, window);
    push_u32(&mut out, order, mask);
    out
}

/// x0vncserver selects cursor input on the root (t353). The request's own
/// refusals are here; who is told, and when, is the connection's.
#[test]
fn select_cursor_input_refuses_unknown_bits_and_windows() {
    let minor = u16::from(X_XFIXES_SELECT_CURSOR_INPUT_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = xfixes_select_cursor_input_request(order, X_SETUP_DEFAULT_ROOT, 1);
        assert!(
            matches!(
                decode_x11_core_request(context(RenderFixture::NS, 992, order), &bytes),
                Ok(XWireRequest::Xfixes(XFixesRequest::XfixesSelectCursorInput { window, event_mask: 1 }))
                    if window == XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1)
            ),
            "{order:?}"
        );
    }
    let accepted = fixture.send(&xfixes_select_cursor_input_request(RenderFixture::ORDER, X_SETUP_DEFAULT_ROOT, 1));
    assert!(accepted.outputs.is_empty(), "{:?}", accepted.outputs);
    let stopped = fixture.send(&xfixes_select_cursor_input_request(RenderFixture::ORDER, X_SETUP_DEFAULT_ROOT, 0));
    assert!(stopped.outputs.is_empty(), "a zero mask stops watching");
    let result = fixture.send(&xfixes_select_cursor_input_request(RenderFixture::ORDER, X_SETUP_DEFAULT_ROOT, 2));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadValue, 2, minor)));
    let result = fixture.send(&xfixes_select_cursor_input_request(RenderFixture::ORDER, 0x0020_01fd, 1));
    assert_eq!(error_resource(&result), Some((XErrorCode::BadWindow, 0x0020_01fd, minor)));
}

/// CursorNotify on the wire: XFIXES first event + 1, subtype DisplayCursor.
#[test]
fn cursor_notify_encodes_window_serial_time_and_name() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = encode_x_client_event(
            order,
            XClientEvent::XfixesCursorNotify {
                sequence: 9,
                window: XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1),
                serial: 0x0102_0304,
                time: 0x0506_0708,
                name: 0x0909,
            },
        );
        let u32_at = |at: usize| match order {
            XByteOrder::LittleEndian => u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
            XByteOrder::BigEndian => u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()),
        };
        assert_eq!(bytes.len(), 32, "{order:?}");
        assert_eq!((bytes[0], bytes[1]), (X_XFIXES_FIRST_EVENT + 1, 0), "{order:?}");
        assert_eq!(
            [u32_at(4), u32_at(8), u32_at(12), u32_at(16)],
            [X_SETUP_DEFAULT_ROOT, 0x0102_0304, 0x0506_0708, 0x0909],
            "{order:?}"
        );
    }
}
