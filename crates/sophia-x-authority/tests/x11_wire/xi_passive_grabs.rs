// XI2 passive grabs (t356). GTK3 grabs Escape, the arrows and space on the
// root window with XIPassiveGrabDevice while a drag runs (Xvfb trace,
// ~/.local/state/sophia-x11-gaps/reference-traces/gtk3-drag-v4.xscope).

const ROOT: u32 = X_SETUP_DEFAULT_ROOT;

#[allow(clippy::too_many_arguments)]
fn passive_grab_request(
    order: XByteOrder,
    (window, detail, device, grab_type): (u32, u32, u16, u8),
    (grab_mode, paired_mode, owner_events): (u8, u8, u8),
    mask: &[u32],
    modifiers: &[u32],
) -> Vec<u8> {
    let mut out = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_PASSIVE_GRAB_DEVICE_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(8 + mask.len() + modifiers.len()).unwrap());
    push_u32(&mut out, order, 0); // time
    push_u32(&mut out, order, window);
    push_u32(&mut out, order, 0); // cursor
    push_u32(&mut out, order, detail);
    push_u16(&mut out, order, device);
    push_u16(&mut out, order, u16::try_from(modifiers.len()).unwrap());
    push_u16(&mut out, order, u16::try_from(mask.len()).unwrap());
    out.extend_from_slice(&[grab_type, grab_mode, paired_mode, owner_events, 0, 0]);
    for word in mask {
        // A byte array on the wire, never swapped.
        out.extend_from_slice(&word.to_le_bytes());
    }
    for modifier in modifiers {
        push_u32(&mut out, order, *modifier);
    }
    out
}

fn passive_ungrab_request(
    order: XByteOrder,
    (window, detail, device, grab_type): (u32, u32, u16, u8),
    modifiers: &[u32],
) -> Vec<u8> {
    let mut out = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_PASSIVE_UNGRAB_DEVICE_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(5 + modifiers.len()).unwrap());
    push_u32(&mut out, order, window);
    push_u32(&mut out, order, detail);
    push_u16(&mut out, order, device);
    push_u16(&mut out, order, u16::try_from(modifiers.len()).unwrap());
    out.extend_from_slice(&[grab_type, 0, 0, 0]);
    for modifier in modifiers {
        push_u32(&mut out, order, *modifier);
    }
    out
}

fn send_as(
    fixture: &mut RenderFixture,
    order: XByteOrder,
    client_id: u64,
    bytes: &[u8],
) -> XDispatchResult {
    let request = decode_x11_core_request(context(RenderFixture::NS, 999, order), bytes).unwrap();
    dispatch_x11_wire_request(
        XDispatchContext {
            client_id,
            ..dispatch_context(RenderFixture::NS, 9, order, X_INPUT_MAJOR_OPCODE)
        },
        request,
        &mut fixture.runtime,
        &mut fixture.atoms,
        &mut fixture.properties,
    )
}

/// The encoded reply's failed modifiers, checking its framing.
fn failed_modifiers(order: XByteOrder, result: &XDispatchResult) -> Vec<(u32, u8)> {
    let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
        panic!("{order:?}: {:?}", result.outputs);
    };
    let out = encode_x_client_reply(order, reply.clone());
    assert_eq!((out[0], out[1]), (1, X_INPUT_PASSIVE_GRAB_DEVICE_MINOR_OPCODE));
    let count = usize::from(read_u16(order, &out[8..10]));
    assert_eq!(read_u32(order, &out[4..8]) as usize, count * 2);
    assert_eq!(out.len(), 32 + count * 8);
    (0..count)
        .map(|i| {
            let at = 32 + i * 8;
            (read_u32(order, &out[at..at + 4]), out[at + 4])
        })
        .collect()
}

#[test]
fn gtk_drag_key_grab_is_granted_and_activates_with_its_xi2_mask() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut fixture = RenderFixture::new();
        // GTK's request as traced: keycode 9 (Escape) on the root, master
        // keyboard, async/async, KeyPress|KeyRelease in a two-word mask.
        let grab = passive_grab_request(order, (ROOT, 9, 3, 1), (1, 1, 0), &[0x0c, 0], &[0]);
        assert_eq!(grab.len(), 44);
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 1, &grab)), []);
        let mut authority = fixture.runtime.input_authority_mut();
        assert_eq!(authority.activate_key(RenderFixture::NS, 10, 0, &[XResourceId::new(u64::from(ROOT), 1)]), None);
        let active = authority.activate_key(RenderFixture::NS, 9, 0, &[XResourceId::new(u64::from(ROOT), 1)]).expect("grab fires");
        assert_eq!(active.owner, 1);
        assert_eq!(active.event_mask, 0);
        assert!(active.selects_xi_event(2) && active.selects_xi_event(3), "{order:?}");
        assert!(!active.selects_xi_event(4), "{order:?}");
        assert_eq!((active.keyboard_mode, active.pointer_mode), (1, 1));
    }
}

#[test]
fn failed_modifiers_carry_xorgs_statuses() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut fixture = RenderFixture::new();
        let any = 1 << 31;
        let key = |detail, device, modifiers: &[u32]| {
            passive_grab_request(order, (ROOT, detail, device, 1), (1, 1, 0), &[0x0c], modifiers)
        };
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 1, &key(65, 3, &[0, 8]))), []);
        // Another client's overlapping grab: Xorg's BadAccess as the status.
        // XIAnyModifier overlaps both of the first client's grabs.
        assert_eq!(
            failed_modifiers(order, &send_as(&mut fixture, order, 2, &key(65, 3, &[8, 1, any]))),
            [(8, 10), (any, 10)]
        );
        // Above 255 every modifier is "already grabbed" and nothing is stored.
        assert_eq!(
            failed_modifiers(order, &send_as(&mut fixture, order, 2, &key(300, 3, &[0, 1]))),
            [(0, 1), (1, 1)]
        );
        // A keycode grab on the master pointer: GrabKey's BadMatch.
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 2, &key(66, 2, &[0]))), [(0, 8)]);
        // Enter is not implemented and answers as already grabbed.
        let enter = passive_grab_request(order, (ROOT, 0, 2, 2), (1, 1, 0), &[], &[0]);
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 2, &enter)), [(0, 1)]);
        // After the first client ungrabs, the second client's grab succeeds.
        let ungrab = passive_ungrab_request(order, (ROOT, 65, 3, 1), &[0, 8]);
        assert!(send_as(&mut fixture, order, 1, &ungrab).outputs.is_empty());
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 2, &key(65, 3, &[any]))), []);
        // A button grab on the master pointer with XIAnyModifier.
        let button = passive_grab_request(order, (ROOT, 3, 2, 0), (1, 1, 1), &[0x04], &[any]);
        assert_eq!(failed_modifiers(order, &send_as(&mut fixture, order, 1, &button)), []);
    }
}

#[test]
fn passive_grab_refusals_follow_xorgs_order() {
    let minor = u16::from(X_INPUT_PASSIVE_GRAB_DEVICE_MINOR_OPCODE);
    let ungrab_minor = u16::from(X_INPUT_PASSIVE_UNGRAB_DEVICE_MINOR_OPCODE);
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut fixture = RenderFixture::new();
        let mut send = |bytes: Vec<u8>| error_resource(&send_as(&mut fixture, order, 1, &bytes));
        let grab = |window, detail, device, grab_type, modes, mask: &[u32], modifiers: &[u32]| {
            passive_grab_request(order, (window, detail, device, grab_type), modes, mask, modifiers)
        };
        let cases = [
            (grab(ROOT, 9, 77, 1, (1, 1, 0), &[], &[0]), (XErrorCode::XiBadDevice, 77, minor)),
            (grab(ROOT, 1, 128, 0, (1, 1, 0), &[], &[0]), (XErrorCode::BadAccess, 128, minor)),
            (grab(ROOT, 9, 3, 7, (1, 1, 0), &[], &[0]), (XErrorCode::BadValue, 7, minor)),
            (grab(ROOT, 5, 2, 2, (1, 1, 0), &[], &[0]), (XErrorCode::BadValue, 5, minor)),
            (grab(ROOT, 0, 2, 4, (1, 1, 0), &[], &[0]), (XErrorCode::BadValue, 1, minor)),
            (grab(ROOT, 9, 3, 1, (1, 1, 0), &[0, 1 << 8], &[0]), (XErrorCode::BadValue, 40, minor)),
            (grab(ROOT, 9, 3, 1, (3, 1, 0), &[], &[0]), (XErrorCode::BadValue, 3, minor)),
            (grab(ROOT, 9, 3, 1, (1, 1, 2), &[], &[0]), (XErrorCode::BadValue, 2, minor)),
            (grab(0x00de_ad00, 9, 3, 1, (1, 1, 0), &[], &[0]), (XErrorCode::BadWindow, 0x00de_ad00, minor)),
            (grab(ROOT, 9, 3, 1, (1, 1, 0), &[], &[0x100]), (XErrorCode::BadValue, 0x100, minor)),
            (
                passive_ungrab_request(order, (ROOT, 9, 77, 1), &[0]),
                (XErrorCode::XiBadDevice, 77, ungrab_minor),
            ),
            (
                passive_ungrab_request(order, (ROOT, 256, 3, 1), &[0]),
                (XErrorCode::BadValue, 256, ungrab_minor),
            ),
            (
                passive_ungrab_request(order, (ROOT, 9, 3, 1), &[0x8000]),
                (XErrorCode::BadValue, 0x8000, ungrab_minor),
            ),
            (
                passive_ungrab_request(order, (0x00de_ad00, 9, 3, 1), &[0]),
                (XErrorCode::BadWindow, 0x00de_ad00, ungrab_minor),
            ),
        ];
        for (bytes, expected) in cases {
            assert_eq!(send(bytes), Some(expected), "{order:?}");
        }
    }
}

#[test]
fn passive_grab_lengths_are_exact() {
    let order = RenderFixture::ORDER;
    let mut bytes = passive_grab_request(order, (ROOT, 9, 3, 1), (1, 1, 0), &[0x0c], &[0]);
    bytes.extend_from_slice(&[0; 4]);
    let len = u16::try_from(bytes.len() / 4).unwrap();
    bytes[2..4].copy_from_slice(&match order {
        XByteOrder::LittleEndian => len.to_le_bytes(),
        XByteOrder::BigEndian => len.to_be_bytes(),
    });
    assert!(decode_x11_core_request(context(RenderFixture::NS, 999, order), &bytes).is_err());
    let ungrab = passive_ungrab_request(order, (ROOT, 9, 3, 1), &[0]);
    assert!(decode_x11_core_request(context(RenderFixture::NS, 999, order), &ungrab[..20]).is_err());
}

/// Every XI2 event mask is a byte array that Xorg never swaps: event 2
/// (KeyPress) is bit 2 of the first byte whatever the client's byte order.
/// XISelectEvents and XIGrabDevice used to swap it as 32-bit words, turning a
/// big-endian client's KeyPress selection into event 26.
#[test]
fn xi2_event_masks_are_unswapped_byte_arrays_in_both_byte_orders() {
    let key_press = [0x04, 0, 0, 0];
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut select = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_SELECT_EVENTS_MINOR_OPCODE];
        push_u16(&mut select, order, 5);
        push_u32(&mut select, order, ROOT);
        push_u16(&mut select, order, 1);
        push_u16(&mut select, order, 0);
        push_u16(&mut select, order, 3);
        push_u16(&mut select, order, 1);
        select.extend_from_slice(&key_press);
        let decoded = decode_x11_core_request(context(RenderFixture::NS, 999, order), &select).unwrap();
        assert!(
            matches!(&decoded, XWireRequest::Xi(XInputRequest::XiSelectEvents { masks, .. })
                if masks.as_slice() == [(3, vec![0x04])]),
            "{order:?}: {decoded:?}"
        );

        let mut grab = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_GRAB_DEVICE_MINOR_OPCODE];
        push_u16(&mut grab, order, 7);
        push_u32(&mut grab, order, ROOT);
        push_u32(&mut grab, order, 0);
        push_u32(&mut grab, order, 0);
        push_u16(&mut grab, order, 2);
        grab.extend_from_slice(&[1, 1, 0, 0]);
        push_u16(&mut grab, order, 1);
        grab.extend_from_slice(&key_press);
        let decoded = decode_x11_core_request(context(RenderFixture::NS, 999, order), &grab).unwrap();
        assert!(
            matches!(&decoded, XWireRequest::Xi(XInputRequest::XiGrabDevice { event_mask, .. })
                if event_mask.as_slice() == [0x04]),
            "{order:?}: {decoded:?}"
        );

        let passive = passive_grab_request(order, (ROOT, 9, 3, 1), (1, 1, 0), &[0x04], &[0]);
        let decoded = decode_x11_core_request(context(RenderFixture::NS, 999, order), &passive).unwrap();
        assert!(
            matches!(&decoded, XWireRequest::Xi(XInputRequest::XiPassiveGrabDevice { event_mask, .. })
                if event_mask.as_slice() == [0x04]),
            "{order:?}: {decoded:?}"
        );
    }
}
