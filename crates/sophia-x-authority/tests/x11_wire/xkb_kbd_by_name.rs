// XKB GetKbdByName (t355). x0vncserver calls XkbGetKeyboard(dpy,
// XkbAllComponentsMask, XkbUseCoreKbd), which libX11 sends as want = need =
// 0x7f, load False, no names, and reads names->keycodes from the result.

fn xkb_get_kbd_by_name_request(order: XByteOrder, device: u16, need: u16, want: u16, load: bool, names: [&str; 6]) -> Vec<u8> {
    let mut out = vec![X_KEYBOARD_MAJOR_OPCODE, X_KEYBOARD_GET_KBD_BY_NAME_MINOR_OPCODE, 0, 0];
    push_u16(&mut out, order, device);
    push_u16(&mut out, order, need);
    push_u16(&mut out, order, want);
    out.extend_from_slice(&[u8::from(load), 0]);
    for name in names {
        out.push(u8::try_from(name.len()).unwrap());
        out.extend_from_slice(name.as_bytes());
    }
    out.resize(out.len().div_ceil(4) * 4, 0);
    let units = u16::try_from(out.len() / 4).unwrap();
    out[2..4].copy_from_slice(&match order {
        XByteOrder::LittleEndian => units.to_le_bytes(),
        XByteOrder::BigEndian => units.to_be_bytes(),
    });
    out
}

fn kbd_by_name_reply(fixture: &mut RenderFixture, order: XByteOrder, bytes: &[u8]) -> Vec<u8> {
    let request = decode_x11_core_request(context(RenderFixture::NS, 996, order), bytes).expect("decodes");
    let result = dispatch_x11_wire_request(
        dispatch_context(RenderFixture::NS, 5, order, X_KEYBOARD_MAJOR_OPCODE),
        request,
        &mut fixture.runtime,
        &mut fixture.atoms,
        &mut fixture.properties,
    );
    let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
        panic!("{order:?}: expected one reply, got {:?}", result.outputs);
    };
    encode_x_client_reply(order, reply.clone())
}

/// x0vncserver's request is answered with the blocks libX11 reads, in its
/// order, each with a body its parser accepts, the lengths adding up
/// exactly, and a keycodes name x0vncserver can look up.
#[test]
fn the_current_keymap_answers_x0vncservers_request_as_libx11_reads_it() {
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = xkb_get_kbd_by_name_request(order, 0x0100, 0x7f, 0x7f, false, [""; 6]);
        assert_eq!(bytes.len(), 20, "the size x0vncserver sends");
        let out = kbd_by_name_reply(&mut fixture, order, &bytes);
        let u16_at = |at: usize| read_u16(order, &out[at..at + 2]);
        let u32_at = |at: usize| read_u32(order, &out[at..at + 4]);
        // Everything asked for but geometry, which this keymap lacks, plus
        // OtherNames, which Xorg always adds.
        let reported = u16_at(14);
        assert_eq!(reported, 0xbf, "{order:?}");
        assert_eq!(out[10], 0, "{order:?}: nothing loaded");
        assert!(out[8] >= 8 && out[9] >= out[8], "{order:?}: keycode range");

        // Walk the blocks as XkbGetKeyboardByName does (XKBGetByName.c).
        let mut at = 32;
        let mut block = |header: usize, min_units: u32| {
            let units = u32_at(at + 4);
            assert!(units == 0 || units >= min_units, "{order:?}: block at {at} has {units} units");
            let start = at;
            at += header + usize::try_from(units).unwrap() * 4 - if header == 40 { 8 } else { 0 };
            (start, units)
        };
        let (map, _) = block(40, 3); // GetMap: length 0 or >= 3
        let (compat, compat_units) = block(32, 1); // GetCompatMap: never empty
        let _ = block(32, 0); // GetIndicatorMap
        let (names, _) = block(32, 0); // GetNames
        assert_eq!(at, 32 + usize::try_from(u32_at(4)).unwrap() * 4, "{order:?}: lengths add up exactly");
        assert_eq!(u16_at(map + 12) & 0x07, 0x07, "{order:?}: types, syms, modmap");
        assert_eq!((compat_units, out[compat + 8]), (4, 0x0f), "{order:?}: four empty groups");
        let which = u32_at(names + 8);
        assert_ne!(which & 0x01, 0, "{order:?}: the keycodes name is sent");
        let keycodes = u32_at(names + 32);
        assert!(
            fixture.atoms.name(keycodes).is_some_and(|name| !name.is_empty()),
            "{order:?}: x0vncserver looks the keycodes name up; None would end it"
        );
    }
}

/// Refusals in Xorg's order, and a request for a keymap this server does
/// not compile answered as Xorg answers one it cannot build.
#[test]
fn named_or_loaded_keymaps_are_not_found_and_bad_requests_are_refused() {
    let order = RenderFixture::ORDER;
    let minor = u16::from(X_KEYBOARD_GET_KBD_BY_NAME_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for bytes in [
        xkb_get_kbd_by_name_request(order, 0x0100, 0, 0x04, false, ["", "", "", "", "us+ru", ""]),
        xkb_get_kbd_by_name_request(order, 0x0100, 0x7f, 0x7f, true, [""; 6]),
    ] {
        let out = kbd_by_name_reply(&mut fixture, order, &bytes);
        assert_eq!(out.len(), 32, "reported 0 must come with length 0");
        assert_eq!(read_u32(order, &out[4..8]), 0);
        assert_eq!([read_u16(order, &out[12..14]), read_u16(order, &out[14..16])], [0, 0]);
        assert_eq!(out[10], 0, "never loaded");
    }
    let cases = [
        (xkb_get_kbd_by_name_request(order, 0x0100, 0, 0x100, false, [""; 6]), (XErrorCode::BadValue, 0x100)),
        (xkb_get_kbd_by_name_request(order, 0x0100, 0x200, 0, false, [""; 6]), (XErrorCode::BadValue, 0x200)),
        (xkb_get_kbd_by_name_request(order, 9, 0, 0, false, [""; 6]), (XErrorCode::BadValue, 9)),
        (xkb_get_kbd_by_name_request(order, 0x0100, 0, 0, false, ["pc+us", "", "", "", "", ""]), (XErrorCode::BadMatch, 0)),
    ];
    for (bytes, (code, value)) in cases {
        assert_eq!(error_resource(&fixture.send(&bytes)), Some((code, value, minor)));
    }
    // A name running past the request is a length error.
    let mut short = xkb_get_kbd_by_name_request(order, 0x0100, 0, 0, false, [""; 6]);
    short[12] = 9;
    let error = decode_x11_core_request(context(RenderFixture::NS, 997, order), &short).expect_err("overruns");
    assert_eq!(x_error_from_wire_parse(&error, 1, X_KEYBOARD_MAJOR_OPCODE, minor).code, XErrorCode::BadLength);
}
